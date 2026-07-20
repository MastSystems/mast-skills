//! GraphQL golden-snapshot regression suite over the project's own `specs/`
//! corpus.
//!
//! This is a deterministic, in-process golden battery — NOT a record/replay
//! framework. A fixed set of representative queries is executed against the
//! real migrated corpus under the in-process schema (the same
//! `build_schema()` + `execute_sync()` path the CLI and the governance
//! resolver tests use — no HTTP, no `mast serve`). Each response is
//! serialized to pretty, deterministic JSON and compared byte-for-byte
//! against a committed golden file under
//! `schema/tests/graphql_goldens/<name>.json`.
//!
//! Purpose: pin the GraphQL projection ("the narrow waist") at the current
//! green mast/3 state so the upcoming cleanup + Phase-4 work (attached_to
//! retirement, component-bound rules) cannot silently regress what the
//! schema projects off the corpus. Any intended change to a golden is made
//! deliberately via the regeneration command below and reviewed in the diff.
//!
//! ── Regenerating the goldens ───────────────────────────────────────────
//!
//! After an INTENDED change to the corpus or resolvers, rewrite every
//! golden from the live response and commit the diff:
//!
//!     UPDATE_GRAPHQL_GOLDENS=1 cargo test -p mast-schema graphql_golden
//!
//! (The env var is only honored under `cargo test`, which runs against the
//! real source tree. Under bazel the goldens are mounted read-only as
//! runfiles and the suite is compare-only.)
//!
//! ── Determinism contract ───────────────────────────────────────────────
//!
//! Golden suites are worthless if flaky. Determinism is guaranteed in the
//! TEST, not by trusting resolver ordering:
//!
//!   1. Every JSON object's keys are emitted in sorted order
//!      (`serde_json::Value` uses a BTreeMap when the `preserve_order`
//!      feature is off, which is the default here), so key order is stable.
//!   2. Every JSON array is recursively sorted by the canonical string form
//!      of its elements via [`canonicalize`]. This makes the snapshot
//!      independent of whatever order a resolver happens to return rows in,
//!      so a future resolver re-ordering does not churn the goldens (only a
//!      change to the SET of rows or their field values does).
//!   3. Pretty-printing with a trailing newline yields a stable on-disk
//!      shape that diffs cleanly.
//!
//! The suite never touches volatile fields (timestamps, etc.). L7
//! `filePath` values are already workspace-relative; the L6
//! (`Domain`/`Component`/`Connection`/`EdgeType`) `filePath` values are
//! absolute and environment-dependent, so [`canonicalize`] rewrites them
//! to a stable `specs/<file>` relative form before snapshotting.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use mast_lang_testutil::workspace_root;
use mast_schema::{build_schema, execute_sync};
use mast_store::Corpus;

/// Build a `Corpus` over the project's own `specs/` directory — the real,
/// fully-migrated mast/3 corpus, NOT a `TempProject`. Mirrors the
/// corpus-load path used by `r_governance_resolvers`.
fn project_corpus() -> Arc<Corpus> {
    let project_root = workspace_root();
    let (corpus, _issues) =
        crate::load_corpus(project_root.to_str().expect("project root path is UTF-8"))
            .expect("load project corpus");
    Arc::new(corpus)
}

/// Directory holding the committed golden JSON files.
fn goldens_dir() -> PathBuf {
    workspace_root().join("schema/tests/graphql_goldens")
}

/// Rewrite an absolute path that points into the corpus to a stable
/// workspace-relative `specs/<file>` form.
///
/// L7 entities (specs, targets) already surface workspace-relative
/// `filePath` values, but the L6 layer (`Domain`/`Component`/`Connection`/
/// `EdgeType`) surfaces ABSOLUTE paths to the backing `.march` / `.mtypes`
/// files. The absolute prefix differs between a `cargo test` run (the real
/// source tree, e.g. `/home/user/mast-spec/specs/...`) and a `bazel test`
/// run (the runfiles sandbox, e.g. `.../execroot/_main/specs/...`), so the
/// raw value is environment-dependent and must be normalized before
/// snapshotting. We anchor on the `/specs/` segment and keep everything
/// from there as the relative form; non-corpus strings pass through
/// untouched.
fn normalize_path_str(s: &str) -> String {
    if s.starts_with('/') {
        if let Some(idx) = s.find("/specs/") {
            // Drop the leading slash so the result matches the L7
            // workspace-relative convention (`specs/<file>`).
            return s[idx + 1..].to_string();
        }
    }
    s.to_string()
}

/// Recursively canonicalize a JSON value so the serialized form is
/// independent of resolver row-ordering AND of the absolute filesystem
/// prefix of the corpus. Two normalizations are applied:
///
/// - every array is sorted by the canonical string form of its
///   (already-canonicalized) elements;
/// - every absolute corpus path string is rewritten to its stable
///   workspace-relative form via [`normalize_path_str`].
///
/// Object key order is already stable because `serde_json::Value::Object`
/// is a `BTreeMap` in this build.
fn canonicalize(value: serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::Array(items) => {
            let mut canon: Vec<serde_json::Value> = items.into_iter().map(canonicalize).collect();
            canon.sort_by_key(|v| serde_json::to_string(v).expect("canonical element is JSON"));
            serde_json::Value::Array(canon)
        }
        serde_json::Value::Object(map) => {
            // BTreeMap iteration is already key-sorted; canonicalize values.
            let canon = map.into_iter().map(|(k, v)| (k, canonicalize(v))).collect();
            serde_json::Value::Object(canon)
        }
        serde_json::Value::String(s) => serde_json::Value::String(normalize_path_str(&s)),
        other => other,
    }
}

/// Pretty deterministic JSON with a trailing newline.
fn render(value: &serde_json::Value) -> String {
    let mut s = serde_json::to_string_pretty(value).expect("pretty JSON");
    s.push('\n');
    s
}

/// Execute `query` against the project corpus, assert no resolver errors,
/// canonicalize the `data` payload, and compare against (or regenerate) the
/// golden file `<name>.json`.
fn assert_golden(name: &str, query: &str) {
    let schema = build_schema();
    let resp = execute_sync(&schema, project_corpus(), query);
    assert!(
        resp.errors.is_empty(),
        "golden `{name}` query produced resolver errors: {:?}",
        resp.errors
    );
    let data = resp.data.into_json().expect("response data is JSON");
    let canonical = canonicalize(data);
    let rendered = render(&canonical);

    let path = goldens_dir().join(format!("{name}.json"));

    if std::env::var("UPDATE_GRAPHQL_GOLDENS").as_deref() == Ok("1") {
        fs::create_dir_all(goldens_dir()).expect("create goldens dir");
        fs::write(&path, rendered.as_bytes())
            .unwrap_or_else(|e| panic!("write golden {}: {e}", path.display()));
        return;
    }

    let committed = fs::read_to_string(&path).unwrap_or_else(|e| {
        panic!(
            "read golden {} ({e}); regenerate with \
             `UPDATE_GRAPHQL_GOLDENS=1 cargo test -p mast-schema graphql_golden`",
            path.display()
        )
    });
    assert_eq!(
        committed, rendered,
        "golden `{name}` drifted from the committed snapshot; if intended, regenerate with \
         `UPDATE_GRAPHQL_GOLDENS=1 cargo test -p mast-schema graphql_golden` and commit"
    );
}

// ── The query battery ──────────────────────────────────────────────────
//
// Each test pins one representative query covering a facet of the GraphQL
// narrow waist. Field sets are chosen to be meaningful and stable; volatile
// fields are avoided. New facets get a new `assert_golden(...)` test + a new
// committed golden file.

#[test]
fn graphql_golden_specs() {
    assert_golden(
        "specs",
        r#"{ specs { id status version ruleCount refCount targetCount } }"#,
    );
}

#[test]
fn graphql_golden_rules() {
    assert_golden(
        "rules",
        r#"{ rules { specId ruleId status normativePrefix constraintCount } }"#,
    );
}

#[test]
fn graphql_golden_invariants() {
    assert_golden("invariants", r#"{ invariants { specId key value } }"#);
}

#[test]
fn graphql_golden_targets() {
    assert_golden(
        "targets",
        r#"{ targets { specId symbol method anchorKind filePath } }"#,
    );
}

#[test]
fn graphql_golden_connections() {
    // `Connection` surfaces `!<kind>[(status)]` edge-debt via the `debt`
    // list and the `reason:` flag via `hasReason` (mast/3 PR4d parity with
    // `mast list connections --with-debt`). The real `specs/` corpus carries
    // no debt-bearing edges yet, so every row snapshots `debt: []` /
    // `hasReason: false` — pinning the wire shape and proving the resolver
    // runs without errors. Snapshot the full stable field set.
    assert_golden(
        "connections",
        r#"{ connections { id domain fromComponent toComponent edgeType filePath debt { kind status } hasReason } }"#,
    );
}

#[test]
fn graphql_golden_components() {
    assert_golden(
        "components",
        r#"{ components { id domain name ports componentKind extends filePath } }"#,
    );
}

#[test]
fn graphql_golden_domains() {
    assert_golden(
        "domains",
        r#"{ domains { id title status version componentCount edgeCount filePath } }"#,
    );
}

#[test]
fn graphql_golden_edge_types() {
    assert_golden(
        "edge_types",
        r#"{ edgeTypes { name filePath attrs { key value } } }"#,
    );
}

#[test]
fn graphql_golden_defines() {
    assert_golden("defines", r#"{ defines { specId key value } }"#);
}

#[test]
fn graphql_golden_deps() {
    assert_golden("deps", r#"{ deps { importer imported minVersion } }"#);
}

#[test]
fn graphql_golden_cites() {
    assert_golden(
        "cites",
        r#"{ cites { citingSpec citingRule targetSpec targetRule } }"#,
    );
}

#[test]
fn graphql_golden_extends_edges() {
    assert_golden("extends_edges", r#"{ extendsEdges { child parent } }"#);
}

#[test]
fn graphql_golden_pending_rules() {
    assert_golden(
        "pending_rules",
        r#"{ pendingRules { specId ruleId status } }"#,
    );
}

#[test]
fn graphql_golden_constitutions() {
    assert_golden(
        "constitutions",
        r#"{ constitutions { id title version status certifiedCount pendingCount unclaimedCount governedCount tiers { name ruleCount } } }"#,
    );
}

#[test]
fn graphql_golden_constitution_compliance() {
    // Captures the post-migration governance state for the project's own
    // constitution. A non-zero `certifiedCount` proves the snapshot reflects
    // the certified specs after the mast/3 migration.
    assert_golden(
        "constitution_compliance",
        r#"{ constitutionCompliance(constitutionId: "mast-governance") { constitutionId certifiedCount pendingCount waivedCount } }"#,
    );
}

#[test]
fn graphql_golden_traverse() {
    // Depth-bounded dependency walk seeded by a stable spec.
    assert_golden(
        "traverse",
        r#"{ traverse(spec: "projection-schema", args: { edge: DEPENDS_ON, depth: 3, direction: OUT }) }"#,
    );
}

#[test]
fn graphql_golden_spec_lookup() {
    // Parameterized single-spec lookup (typed-Args `spec(args:)`).
    assert_golden(
        "spec_lookup",
        r#"{ spec(args: { id: "core" }) { id title status version ruleCount } }"#,
    );
}

#[test]
fn graphql_golden_domain_lookup() {
    // Parameterized single-domain lookup. `lang` is a stable domain ID in
    // the corpus (governs the language frontend).
    assert_golden(
        "domain_lookup",
        r#"{ domain(args: { id: "lang" }) { id title status version componentCount edgeCount } }"#,
    );
}

#[test]
fn graphql_golden_component_lookup() {
    // Parameterized single-component lookup (domain + name).
    assert_golden(
        "component_lookup",
        r#"{ component(args: { domain: "lang", name: "Parser" }) { id domain name componentKind ports } }"#,
    );
}

#[test]
fn graphql_golden_stats() {
    assert_golden(
        "stats",
        r#"{ stats { specCount ruleCount targetCount refCount } }"#,
    );
}
