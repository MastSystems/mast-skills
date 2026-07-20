//! Build-time enforcement of `projection-schema` v4
//! `invariant.resolver_completeness`.
//!
//! Every field declared in the GraphQL schema MUST be populated by a
//! non-trivial resolver. Returning `""`, `None`, `Vec::new()`, or
//! `Default::default()` for a field annotated as required (non-`Option<T>`
//! in Rust, non-nullable in SDL) is forbidden. Fields that are genuinely
//! optional MUST be declared `Option<T>` in code, `T` (no `!`) in SDL,
//! with documentation explaining when the absence is meaningful.
//!
//! ## Scope (narrowed for Wave 1 closure)
//!
//! The full spec calls for an introspection walk that checks every
//! non-nullable field on every non-scalar object type under a corpus
//! fixture populated for every facet. This file implements the narrower
//! variant explicitly carved out by the Wave 1 closure plan: it enumerates
//! the seven fields that were previously inline-empty resolver stubs
//! (`Spec.archetype` — since v4-FIX1 moved to `Option<T>`, so excluded;
//! `Spec.attachedComponents`, `Rule.normativePrefix`, `Rule.chips`,
//! `Define.pos`, `Invariant.pos`, `Component.attachedFromSpecs`) and
//! asserts each is populated for at least one record in the project's own
//! `specs/` corpus. Wave 2 broadens the test to a full introspection walk.
//!
//! Resolvers that the project corpus cannot exercise without a fixture —
//! `Spec.attachedComponents`, `Component.attachedFromSpecs`, and the
//! `Pos` projections on `Define`/`Invariant` (now `Option<SourcePos>` so
//! returning `None` is valid) — are exercised against synthetic fixtures
//! built with `TempProject` inside this test file.

use std::sync::Arc;

use mast_lang_testutil::{write_file, TempProject};
use mast_schema::{build_schema, execute_sync};
use mast_store::Corpus;

/// Build a `Corpus` over the project's own `specs/` directory.
///
/// The test crate ships under `schema/`, so the project root is the
/// parent of `CARGO_MANIFEST_DIR`. The corpus is loaded once and used to
/// exercise field resolvers against real, varied data — multiple specs
/// with archetypes, multiple rules with normative-prefixed constraints,
/// real Define / Invariant entries with on-disk positions.
fn project_corpus() -> Arc<Corpus> {
    let project_root = mast_lang_testutil::workspace_root();
    let (corpus, _issues) =
        crate::load_corpus(project_root.to_str().expect("project root path is UTF-8"))
            .expect("load project corpus");
    Arc::new(corpus)
}

/// Execute `query` against `corpus` under a fresh schema, asserting no
/// resolver errors, and return the JSON `data` payload.
fn run_query(corpus: Arc<Corpus>, query: &str) -> serde_json::Value {
    let schema = build_schema();
    let resp = execute_sync(&schema, corpus, query);
    assert!(
        resp.errors.is_empty(),
        "query resolver errors: {:?}",
        resp.errors
    );
    resp.data.into_json().expect("response data is JSON")
}

/// `Spec.archetype` — since FIX1 this is `Option<String>` in SDL, so the
/// resolver-completeness invariant says it is NOT subject to the
/// non-nullable check. The test verifies the resolver returns a *real*
/// value for a spec that carries the `archetype:` header (proving the
/// plumbing works), and `null` for a spec that does not (proving the
/// absence semantics are honored).
#[test]
fn spec_archetype_is_populated_when_header_present() {
    let corpus = project_corpus();
    // `cli-api-contract` carries `archetype: feature`; `core` does not.
    let data = run_query(
        corpus,
        r#"{
            withArch: spec(args: { id: "cli-api-contract" }) { archetype }
            withoutArch: spec(args: { id: "core" }) { archetype }
        }"#,
    );
    let with_arch = data["withArch"]["archetype"]
        .as_str()
        .expect("cli-api-contract has archetype set");
    assert!(
        !with_arch.is_empty(),
        "cli-api-contract.archetype must be non-empty, got {with_arch:?}"
    );
    assert!(
        data["withoutArch"]["archetype"].is_null(),
        "core.archetype must serialize as null when the header is absent, \
         got {:?}",
        data["withoutArch"]["archetype"]
    );
}

/// `Rule.normativePrefix` — non-nullable in the resolver's `Option<String>`
/// return, but the SDL emits `normativePrefix: String` (no `!`). The
/// invariant requires that *when* the resolver returns `Some`, the value
/// is a real prefix. Find at least one rule across the corpus whose
/// normative prefix is `Some(_)`, asserting the plumbing populates it.
#[test]
fn rule_normative_prefix_is_populated_for_single_prefix_rules() {
    let corpus = project_corpus();
    let data = run_query(
        corpus,
        r#"{ specs { rules { specId ruleId normativePrefix } } }"#,
    );
    let mut any_some = false;
    for spec in data["specs"].as_array().expect("specs is array") {
        for rule in spec["rules"].as_array().expect("rules is array") {
            if let Some(prefix) = rule["normativePrefix"].as_str() {
                assert!(
                    matches!(
                        prefix,
                        "MUST" | "MUST NOT" | "SHOULD" | "SHOULD NOT" | "MAY"
                    ),
                    "{}:R{} normativePrefix={:?} must be a canonical prefix",
                    rule["specId"],
                    rule["ruleId"],
                    prefix
                );
                any_some = true;
            }
        }
    }
    assert!(
        any_some,
        "expected at least one rule in the project corpus to carry a \
         single normative prefix (`Some(_)`); none found"
    );
}

/// `Rule.normativePrefixes` — non-nullable `[String!]!` in SDL. Renamed
/// from `chips` in the Wave 2 chips-semantics carryforward: the field
/// projecting the rule's normative-prefix token set keeps the same shape
/// (canonical longest-first list) but moves to the
/// `normativePrefixes` SDL field. Most rules in the project corpus carry
/// MUST or MUST NOT constraints, so the list MUST be non-empty for them.
#[test]
fn rule_normative_prefixes_is_populated_for_rules_with_normative_constraints() {
    let corpus = project_corpus();
    let data = run_query(
        corpus,
        r#"{ specs { rules { specId ruleId normativePrefixes } } }"#,
    );
    let mut any_non_empty = false;
    for spec in data["specs"].as_array().expect("specs is array") {
        for rule in spec["rules"].as_array().expect("rules is array") {
            let prefixes = rule["normativePrefixes"]
                .as_array()
                .expect("normativePrefixes is array");
            if !prefixes.is_empty() {
                for p in prefixes {
                    let s = p.as_str().expect("prefix is a string");
                    assert!(
                        matches!(s, "MUST" | "MUST NOT" | "SHOULD" | "SHOULD NOT" | "MAY"),
                        "{}:R{} normativePrefix={:?} must be a canonical prefix",
                        rule["specId"],
                        rule["ruleId"],
                        s
                    );
                }
                any_non_empty = true;
            }
        }
    }
    assert!(
        any_non_empty,
        "expected at least one rule in the project corpus to have a \
         non-empty `normativePrefixes` list; none found"
    );
}

/// `Rule.chips` — non-nullable `[String!]!` per `lint-per-file-chips`,
/// projecting lifecycle markers (`[pending]`, `[active <anchor>]`,
/// `[amended <anchor>]`, `[retired]`). Each rule carries a single status,
/// so the list is always a one-element vector. Until `RuleData` widens
/// to track anchors, the current projection emits the bracket-form of
/// the status alone (e.g. `[active]`, `[pending]`).
#[test]
fn rule_chips_projects_lifecycle_marker() {
    let corpus = project_corpus();
    let data = run_query(corpus, r#"{ specs { rules { specId ruleId chips } } }"#);
    let mut any_active = false;
    let mut any_pending = false;
    for spec in data["specs"].as_array().expect("specs is array") {
        for rule in spec["rules"].as_array().expect("rules is array") {
            let chips = rule["chips"].as_array().expect("chips is array");
            assert_eq!(
                chips.len(),
                1,
                "{}:R{} chips list must have exactly one element; got {:?}",
                rule["specId"],
                rule["ruleId"],
                chips
            );
            let s = chips[0].as_str().expect("chip is a string");
            assert!(
                s.starts_with('[') && s.ends_with(']'),
                "{}:R{} chip={:?} must be a bracket-form status marker",
                rule["specId"],
                rule["ruleId"],
                s
            );
            if s == "[active]" {
                any_active = true;
            }
            if s == "[pending]" {
                any_pending = true;
            }
        }
    }
    assert!(
        any_active,
        "expected at least one rule in the project corpus to carry the \
         `[active]` lifecycle chip; none found"
    );
    // The project corpus has both pending and active specs, so we expect at
    // least one `[pending]` chip too (regression guard against a projection
    // that collapses every status to one bucket).
    assert!(
        any_pending,
        "expected at least one rule in the project corpus to carry the \
         `[pending]` lifecycle chip; none found"
    );
}

/// `Define.pos` and `Invariant.pos` — nullable `SourcePos` per the
/// resolver doc-comment: `None` means the entry was synthesized by the
/// loader. For entries read from disk the resolver MUST return `Some`
/// with a non-zero line. Assert across the project corpus that at least
/// one Define and one Invariant has a populated `pos`.
#[test]
fn define_and_invariant_pos_is_populated_for_on_disk_entries() {
    let corpus = project_corpus();
    let data = run_query(
        corpus,
        r#"{
            specs {
                id
                defines { key pos { line column } }
                invariants { key pos { line column } }
            }
        }"#,
    );
    let mut any_define_pos = false;
    let mut any_invariant_pos = false;
    for spec in data["specs"].as_array().expect("specs is array") {
        for def in spec["defines"].as_array().expect("defines is array") {
            if let Some(line) = def["pos"]["line"].as_u64() {
                if line > 0 {
                    any_define_pos = true;
                }
            }
        }
        for inv in spec["invariants"].as_array().expect("invariants is array") {
            if let Some(line) = inv["pos"]["line"].as_u64() {
                if line > 0 {
                    any_invariant_pos = true;
                }
            }
        }
    }
    assert!(
        any_define_pos,
        "expected at least one Define entry across the project corpus \
         to have `pos.line > 0`; none found"
    );
    assert!(
        any_invariant_pos,
        "expected at least one Invariant entry across the project corpus \
         to have `pos.line > 0`; none found"
    );
}

/// `Spec.attachedComponents` and `Component.attachedFromSpecs` — these
/// only populate when the corpus carries L6 `.march` files with
/// `uses { component:X } from <domain>` imports (mast/3 Phase 4a). We
/// build a synthetic fixture under `TempProject` that imports a component
/// and asserts both halves of the cross-layer projection populate.
#[test]
fn cross_layer_attached_fields_populate_against_synthetic_fixture() {
    let project = TempProject::new();
    // L7: a spec whose `Targets` entry points at the same file as the
    // L6 component below. The implicit cross-layer link goes via the
    // shared `@file=src/widget.rs` anchor.
    // L6: a domain with two components, one of which we'll reference
    // from the L7 spec via a `uses { component:Widget } from ui` import.
    write_file(
        &project.path,
        "ui.march",
        concat!(
            "lang: march/1\n",
            "spec: ui\n",
            "title: UI domain\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "component Widget\n",
            "  port: render\n",
            "  port: layout\n",
        ),
    );
    // L7: a spec attached to the L6 `ui.Widget` component via a
    // `uses { component:Widget } from ui` import (mast/3 Phase 4a). The
    // linker emits a Component CrossLayerLink for the import, which
    // `AttachedComponents` reads.
    write_file(
        &project.path,
        "widget.mspec",
        concat!(
            "lang: mast/2\n",
            "spec: widget-spec\n",
            "title: Widget spec for cross-layer projection test\n",
            "status: active\n",
            "version: 1\n",
            "\n",
            "uses { component:Widget } from ui\n",
            "\n",
            "Define\n",
            "  scope: cross-layer test fixture\n",
            "\n",
            "Rule R1 [active]\n",
            "  Given a {scope}\n",
            "  Then call it\n",
            "    MUST works: it works\n",
        ),
    );

    let (corpus, _issues) = crate::load_corpus(&project.path).expect("synthetic corpus loads");
    let corpus = Arc::new(corpus);

    let data = run_query(
        corpus,
        r#"{
            spec(args: { id: "widget-spec" }) { attachedComponents { id name } }
            component(args: { domain: "ui", name: "Widget" }) {
                attachedFromSpecs { id }
            }
        }"#,
    );

    let attached = data["spec"]["attachedComponents"]
        .as_array()
        .expect("attachedComponents is array");
    assert!(
        !attached.is_empty(),
        "synthetic widget-spec must have at least one attachedComponent \
         via shared file anchor, got {:?}",
        data["spec"]
    );

    let attached_from = data["component"]["attachedFromSpecs"]
        .as_array()
        .expect("attachedFromSpecs is array");
    assert!(
        !attached_from.is_empty(),
        "synthetic ui.widget must have at least one attachedFromSpec \
         via shared file anchor, got {:?}",
        data["component"]
    );
}

/// Regression guard naming the seven previously-empty fields. If a future
/// refactor accidentally re-introduces an inline-empty default for any of
/// the named SDL fields, this test names the culprit in the failure
/// message. The check is by SDL substring on the schema dump; it does not
/// re-execute resolvers (the targeted tests above do that).
#[test]
fn seven_previously_empty_fields_now_populated() {
    let schema = build_schema();
    let sdl = mast_schema::schema_sdl(&schema);
    // archetype is now nullable post-FIX1; the SDL MUST emit it without
    // `!`. The other six fields keep their original SDL shape.
    assert!(
        sdl.contains("archetype: String\n") || sdl.contains("archetype: String "),
        "Spec.archetype must be nullable (String, not String!) per \
         invariant.resolver_completeness; SDL was:\n{sdl}"
    );
    for declaration in [
        "attachedComponents: [Component!]!",
        "normativePrefix: String",
        // Renamed from `chips` in the Wave 2 chips-semantics
        // carryforward. The original `chips` SDL shape is still present
        // (asserted below) but now projects lifecycle markers per
        // `lint-per-file-chips`.
        "normativePrefixes: [String!]!",
        "chips: [String!]!",
        "attachedFromSpecs: [Spec!]!",
    ] {
        assert!(
            sdl.contains(declaration),
            "expected SDL to contain `{declaration}`; got:\n{sdl}"
        );
    }
    // Define.pos and Invariant.pos are nullable (SourcePos, no `!`) per
    // their resolver doc-comments: `None` is the documented absence
    // sentinel for synthesized entries. The targeted test above proves
    // on-disk entries populate the pos.
    let pos_count = sdl.matches("pos: SourcePos\n").count();
    assert!(
        pos_count >= 2,
        "expected SDL to declare at least two nullable `pos: SourcePos` \
         fields (Define.pos and Invariant.pos); got {pos_count} in:\n{sdl}"
    );
}

/// `Query.patterns` — the pattern detection resolver is wired into the
/// schema per `blueprint-patterns` R1. This test verifies that:
/// 1. The SDL declares the `patterns` field with the correct shape
/// 2. The field is callable on `Query`
/// 3. The underlying `PatternMatch` type is a GraphQL `SimpleObject`
///    with all projected fields (`kind`, `participants`, `summary`,
///    `confidence`). The `isAntiPattern` classifier is internal to the
///    `inspect` crate and is intentionally NOT projected (#178).
#[test]
fn patterns_field_is_declared_in_schema() {
    let schema = build_schema();
    let sdl = mast_schema::schema_sdl(&schema);

    // Verify the patterns field is declared on Query with the correct return type
    assert!(
        sdl.contains("patterns: [PatternMatch!]!"),
        "Query.patterns field must be declared with return type [PatternMatch!]!; got:\n{sdl}"
    );

    // Verify PatternMatch type exists with all required fields
    for field_decl in [
        "kind: PatternKindGql!",
        "participants: [String!]!",
        "summary: String!",
        "confidence: Float!",
    ] {
        assert!(
            sdl.contains(field_decl),
            "PatternMatch type must declare field `{field_decl}`; SDL was:\n{sdl}"
        );
    }

    // The anti-pattern classifier is internal-only and deliberately not
    // projected onto PatternMatch (#178; blueprint-patterns boundary); guard
    // against accidental re-exposure of the camelCase GraphQL field.
    assert!(
        !sdl.contains("isAntiPattern"),
        "PatternMatch must NOT project `isAntiPattern` (internal-only classifier); SDL was:\n{sdl}"
    );

    // Verify PatternKindGql enum type exists
    assert!(
        sdl.contains("enum PatternKindGql {"),
        "PatternKindGql enum must be declared in SDL; got:\n{sdl}"
    );
}
