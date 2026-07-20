#![forbid(unsafe_code)]

use crate::SpecCreateKind;
use std::io;
use std::path::{Path, PathBuf};

use mast_lint::Severity;

// Re-export the inspect-side `InboundData` so the CLI continues to use the
// short local name while the public type lives in `mast-inspect` per
// `projection-schema` v4 R13 `inbound_entry` and `data-plane` v3 R22
// `canonical_lives_in_inspect`. Wave 2 task 2G deleted the parallel
// `build_inbound_data` helper that previously wrapped the projection; the
// CLI now routes through `<mast_inspect::catalog::Inbound as
// CatalogEntry>::read` directly per R22 `cli_consumes_catalog_entry`.
pub(crate) use mast_inspect::InboundData;

use crate::read_transport::StatelessExec;

// ── Card F5 — route spec init/read formatting through the GraphQL facade ──────
//
// The two engine-formatter calls that `spec init` scaffolding and
// `spec read <id> R<n>` used to make DIRECTLY (`mast_lang_format::format` and
// `mast_lang_format::format_rule`) now route through the GraphQL `formatText` /
// `formatRuleText` resolvers via the injected corpus-free [`StatelessExec`]
// seam (mirroring `lint::format_text_via_graphql`, Cards F3+F4). Both resolvers
// are stateless: they re-parse the supplied text from scratch and never touch
// the corpus, so they format cleanly even on a bare root with no `mast.toml`
// (the scaffold path runs before any project exists). Routing these closes the
// last `cli -> mast_lang_format` edges in `spec.rs`, so the fmt-fence (Card F7)
// can drop `mast-lang-format` from the CLI's allowed imports.

/// The `formatText(text, kind, width)` query (Card F5, mirroring
/// `lint::FORMAT_TEXT_QUERY`). The resolver is stateless -- it re-parses `text`
/// and returns the canonical bytes for that parsed input at `width` -- so it
/// routes through the corpus-free [`StatelessExec`] seam.
const FORMAT_TEXT_QUERY: &str = concat!(
    "query FormatText($text: String!, $kind: FileKindGql!, $width: Int!) {\n",
    "  formatText(text: $text, kind: $kind, width: $width)\n",
    "}\n",
);

/// The `formatRuleText(text, ruleId, kind)` query (Card F5). The resolver (F2)
/// parses `text` from scratch and returns the canonical single-`Rule R<n>` text,
/// byte-identical to `mast_lang_format::format_rule` for the same parsed input.
/// It is stateless (no corpus member), so it routes through [`StatelessExec`].
const FORMAT_RULE_TEXT_QUERY: &str = concat!(
    "query FormatRuleText($text: String!, $ruleId: Int!, $kind: FileKindGql!) {\n",
    "  formatRuleText(text: $text, ruleId: $ruleId, kind: $kind)\n",
    "}\n",
);

/// The async-graphql `FileKindGql` enum value (SCREAMING_SNAKE) the `formatText`
/// resolver expects, mapped from the parser's [`mast_lang_ast::FileKind`].
/// Mirrors `lint::file_kind_gql`.
fn file_kind_gql(kind: mast_lang_ast::FileKind) -> &'static str {
    match kind {
        mast_lang_ast::FileKind::Mspec => "MSPEC",
        mast_lang_ast::FileKind::March => "MARCH",
        mast_lang_ast::FileKind::MarchTypes => "MTYPES",
    }
}

/// Format `text` of the given [`mast_lang_ast::FileKind`] at `width` through the
/// GraphQL `formatText` resolver, returning the canonical bytes (Card F5). The
/// resolver mirrors the CLI's own `AsciiBuffer::parse` -> `parse_str` -> format
/// pipeline, so the returned bytes are byte-identical to the pre-routing direct
/// `mast_lang_format::format(&ast)` call for the same `(text, kind, width)`.
fn format_text_via_graphql(
    exec: &StatelessExec,
    text: &str,
    kind: mast_lang_ast::FileKind,
    width: usize,
) -> std::result::Result<String, String> {
    let vars = serde_json::json!({
        "text": text,
        "kind": file_kind_gql(kind),
        "width": width as i64,
    });
    let data = exec(FORMAT_TEXT_QUERY, vars)?;
    data.get("formatText")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| "formatText: missing or non-string response".to_string())
}

/// Format the single `Rule R<rule_id>` block parsed from `text` through the
/// GraphQL `formatRuleText` resolver, returning the canonical rule text (Card
/// F5). A missing rule surfaces as the resolver's `Err` ("no rule R<n>..."),
/// which the caller maps back to its pre-routing "rule R<n> not found"
/// diagnostic so byte-parity and exit-code parity hold.
fn format_rule_text_via_graphql(
    exec: &StatelessExec,
    text: &str,
    rule_id: u32,
) -> std::result::Result<String, String> {
    let vars = serde_json::json!({
        "text": text,
        "ruleId": rule_id as i64,
        "kind": "MSPEC",
    });
    let data = exec(FORMAT_RULE_TEXT_QUERY, vars)?;
    data.get("formatRuleText")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| "formatRuleText: missing or non-string response".to_string())
}

// ── M3 — typed spec-id validation at the CLI mutation boundary ──────────────
//
// The legacy regex `^[a-z0-9][a-z0-9-]*$` is permissive enough for the
// linter (which treats `9livesmaybe` as a well-formed-but-unusual ID) but
// too permissive for the three CLI mutation commands (`spec create`,
// `spec write`, `spec delete`). The mutation commands materialize a
// filename on disk — `<specs_dir>/<id>.mspec` — and the regex accepts
// three failure modes:
//
//   1. Reserved grammar keywords (`lang`, `spec`, `title`, …) collide with
//      the parser's header field names. A spec called `spec` would
//      generate `spec.mspec` whose contents start with `spec: spec` —
//      grep-confusing and reads like a meta-spec about the language.
//   2. Leading digits (`1abc`) reserve a parser look-ahead slot for future
//      integer literals at the start of identifiers and produce
//      sort-order surprises in directory listings.
//   3. Empty IDs (caught upstream today, but the validator must still
//      reject them so callers can rely on `Valid → SpecId(String)`
//      meaning "safe to materialize a file with this stem").
//
// `validate_spec_id` returns a `SpecIdValidation` enum so callers can map
// each rejection mode to its own diagnostic. The Display impl renders the
// rejection reason; callers prepend their command-specific prefix
// (`spec create:`, `spec write:`, `spec delete:`).
//
// Byte-parity note: the existing oracle fixture
// `spec_create_invalid_id_byte_identical` exercises the InvalidChar
// branch with `INVALID ID!`. Its diagnostic is preserved literally as
// `invalid spec ID "INVALID ID!"`; the new branches (`ReservedKeyword`,
// `LeadingDigit`, `LeadingHyphen`, `Empty`) are unique to Rust and have
// no Go counterpart, so their diagnostics are free to be specific.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SpecIdValidation {
    Valid,
    Empty,
    LeadingDigit,
    LeadingHyphen,
    InvalidChar { c: char, pos: usize },
    ReservedKeyword(&'static str),
}

/// Reserved grammar keywords that must not be used as spec IDs. Sourced
/// from `lang/parser/src/lib.rs`'s `KW_*` constants (lowercased — the
/// validator only sees lowercase IDs because earlier branches reject
/// uppercase via the `[a-z0-9-]` char class).
const RESERVED_SPEC_IDS: &[&str] = &[
    "lang",
    "spec",
    "title",
    "status",
    "version",
    "extends",
    "references",
    "targets",
    "depends",
    "exports",
    "define",
    "boundary",
    "invariants",
    "rule",
    "given",
    "when",
    "then",
    "on",
    "open",
];

/// Validate `id` against the CLI mutation contract. Returns the matching
/// `SpecIdValidation` variant so the caller can emit a precise diagnostic.
pub(crate) fn validate_spec_id(id: &str) -> SpecIdValidation {
    if id.is_empty() {
        return SpecIdValidation::Empty;
    }
    let mut chars = id.char_indices();
    match chars.next() {
        Some((_, c)) if c.is_ascii_digit() => return SpecIdValidation::LeadingDigit,
        Some((_, '-')) => return SpecIdValidation::LeadingHyphen,
        Some((pos, c)) if !c.is_ascii_lowercase() => {
            return SpecIdValidation::InvalidChar { c, pos };
        }
        Some(_) => {}
        None => return SpecIdValidation::Empty, // unreachable, kept for completeness
    }
    for (pos, c) in chars {
        if !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
            return SpecIdValidation::InvalidChar { c, pos };
        }
    }
    if let Some(reserved) = RESERVED_SPEC_IDS.iter().find(|k| **k == id) {
        return SpecIdValidation::ReservedKeyword(reserved);
    }
    SpecIdValidation::Valid
}

impl SpecIdValidation {
    /// Render the rejection reason for `id`. Caller is responsible for
    /// prepending its command-specific prefix (`spec create:`, etc.) and
    /// the trailing newline. The `InvalidChar`, `Empty`, `LeadingDigit`,
    /// and `LeadingHyphen` variants emit the legacy
    /// `invalid spec ID "<id>"` byte sequence so the Go-oracle byte-parity
    /// test for `INVALID ID!` keeps passing without per-variant
    /// fixtures. The `ReservedKeyword` variant emits a specific message
    /// because grammar collisions are a Rust-side rejection not present
    /// in the Go binary's regex.
    fn diagnostic(&self, id: &str) -> String {
        match self {
            SpecIdValidation::Valid => String::new(),
            SpecIdValidation::ReservedKeyword(kw) => {
                format!(
                    "invalid spec ID {:?}: {:?} is a reserved grammar keyword",
                    id, kw
                )
            }
            SpecIdValidation::LeadingDigit => {
                format!("invalid spec ID {:?}: must not start with a digit", id)
            }
            SpecIdValidation::LeadingHyphen => {
                format!("invalid spec ID {:?}: must not start with a hyphen", id)
            }
            SpecIdValidation::Empty | SpecIdValidation::InvalidChar { .. } => {
                format!("invalid spec ID {:?}", id)
            }
        }
    }
}

// ── M6 — symlink-preserving atomic write ────────────────────────────────────
//
// The atomic-write primitive lives in `mast_internal_utils::fs::atomic_write`.
// It is symlink-aware (writing through a symlink updates the link's target,
// preserving worktree-sharing / monorepo-split workflows), `O_CREAT|O_EXCL`
// for the tempfile, `fsync` before rename, mode 0o644 on Unix, and best-effort
// tempfile cleanup on the error path.
//
// `mast_spec_write` and `mast_init` both go through it; the lockfile writer
// in `lint/src/cite.rs::write_lockfile` was migrated to it as well so all
// three call sites share the same crash-safety guarantees.

pub(crate) fn load_corpus_for_cli(
    root: &str,
    stderr: &mut dyn io::Write,
) -> Option<(mast_store::Corpus, Vec<mast_store::LoadIssue>)> {
    match load_corpus(root) {
        Ok(r) => Some(r),
        Err(e) => {
            writeln!(stderr, "load: {}", e).ok();
            None
        }
    }
}

pub(crate) fn load_corpus(
    root: &str,
) -> Result<(mast_store::Corpus, Vec<mast_store::LoadIssue>), mast_config::ConfigError> {
    let (graph, issues, root_str, specs_dir_str) = mast_lint::load_corpus_inputs(root)?;
    Ok((
        mast_store::Corpus::from_specs(&graph, &root_str, &specs_dir_str),
        issues,
    ))
}

pub(crate) fn report_load_issues(issues: &[mast_store::LoadIssue], stderr: &mut dyn io::Write) {
    for iss in issues {
        if iss.severity == Severity::Error {
            let id: &str = if !iss.spec_id.is_empty() {
                iss.spec_id.as_str()
            } else {
                iss.file.as_str()
            };
            writeln!(stderr, "load: {}: {}", id, iss.message).ok();
        }
    }
}

fn render_inbound_text(d: &InboundData) -> String {
    let mut b = String::new();
    b.push_str("Depended on by:\n");
    if d.depended_on_by.is_empty() {
        b.push_str("  (none)\n");
    } else {
        for id in &d.depended_on_by {
            b.push_str(&format!("  {}\n", id));
        }
    }
    b.push_str("Extended by:\n");
    if d.extended_by.is_empty() {
        b.push_str("  (none)\n");
    } else {
        for id in &d.extended_by {
            b.push_str(&format!("  {}\n", id));
        }
    }
    b.push_str("Shares targets with:\n");
    if d.shared_targets.is_empty() {
        b.push_str("  (none)\n");
    } else {
        let keys = mast_internal_utils::sorted_keys(&d.shared_targets);
        for path in &keys {
            let ids = &d.shared_targets[path];
            b.push_str(&format!("  {}: {}\n", path, ids.join(", ")));
        }
    }
    b.push_str("Referenced by:\n");
    if d.referenced_by.is_empty() {
        b.push_str("  (none)\n");
    } else {
        let keys = mast_internal_utils::sorted_keys(&d.referenced_by);
        for path in &keys {
            let ids = &d.referenced_by[path];
            b.push_str(&format!("  {}: {}\n", path, ids.join(", ")));
        }
    }
    b.push_str("Cited by:\n");
    if d.cited_by.is_empty() {
        b.push_str("  (none)\n");
    } else {
        for r in &d.cited_by {
            b.push_str(&format!(
                "  {}.R{} -> R{}\n",
                r.citing_spec_id.as_str(),
                r.citing_rule_id.get(),
                r.target_rule_id.get()
            ));
        }
    }
    // `Used by:` — `.march` domains that import one of this domain's components
    // via a `uses { component:X } from <this> ` clause. A distinct category
    // (not folded into `Depended on by:`, which carries `.mspec` `Depends on`
    // semantics) so architecture-layer importers are visible to the pre-edit
    // "what breaks if I change this?" safety check.
    b.push_str("Used by:\n");
    if d.used_by.is_empty() {
        b.push_str("  (none)\n");
    } else {
        for u in &d.used_by {
            b.push_str(&format!(
                "  {} (component:{})\n",
                u.importer_domain.as_str(),
                u.component
            ));
        }
    }
    b
}

fn render_stats_text(stats: &mast_store::CorpusStats) -> String {
    let mut b = String::new();
    b.push_str(&format!("specs: {}\n", stats.spec_count));
    let mut status_keys: Vec<&mast_lang_ast::Lifecycle> = stats.specs_by_status.keys().collect();
    status_keys.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    for s in &status_keys {
        b.push_str(&format!(
            "  {}: {}\n",
            s.as_str(),
            stats.specs_by_status[*s]
        ));
    }
    b.push_str(&format!("rules: {}\n", stats.rule_count));
    let mut rule_keys: Vec<&mast_lang_ast::Lifecycle> = stats.rules_by_status.keys().collect();
    rule_keys.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    for s in &rule_keys {
        b.push_str(&format!(
            "  {}: {}\n",
            s.as_str(),
            stats.rules_by_status[*s]
        ));
    }
    b.push_str(&format!("refs: {}\n", stats.ref_count));
    b.push_str(&format!("targets: {}\n", stats.target_count));
    b.push_str(&format!("deps: {}\n", stats.dep_count));
    b.push_str(&format!("defines: {}\n", stats.def_count));
    b.push_str(&format!("invariants: {}\n", stats.inv_count));
    b
}

fn render_cited_by_text(ids: &[String]) -> String {
    if ids.is_empty() {
        return "  (none)\n".to_string();
    }
    let mut b = String::new();
    for id in ids {
        b.push_str(&format!("  {}\n", id));
    }
    b
}

fn render_rules_summary_text(rules: &[mast_store::RuleRecord]) -> String {
    if rules.is_empty() {
        return "  (none)\n".to_string();
    }
    let mut b = String::new();
    for r in rules {
        b.push_str(&format!(
            "  R{}\tstatus={}\tconstraints={}\n",
            r.rule_id,
            r.status.as_str(),
            r.constraint_count
        ));
    }
    b
}

fn render_blocked_by_text(blockers: &[mast_store::SpecRecord]) -> String {
    if blockers.is_empty() {
        return "  (none — all transitive deps and parents are active)\n".to_string();
    }
    let mut b = String::new();
    for s in blockers {
        b.push_str(&format!(
            "  {}\tstatus={}\n",
            s.spec_id.as_str(),
            s.status.as_str()
        ));
    }
    b
}

/// Initialize a mast project root: write a minimal `mast.toml`
/// (`specs_dir = "specs"`) when absent, and create the resolved
/// specs_dir when absent. Idempotent — leaves an existing `mast.toml`
/// untouched (even if malformed) so operators keep ownership of their
/// config. Reports each creation to `stdout`; emits an "already
/// initialized" line when both artifacts already exist.
///
/// This is the always-first command for a new mast project. Every
/// command that loads the corpus (`list`, `describe`, `graph`, `spec
/// read|write|patch`, `context import`, ...) requires the project be
/// initialized first; without `mast spec init` having been run, those
/// commands fail with an actionable diagnostic.
///
/// This wrapper takes no [`StatelessExec`] so its (test-only) call sites are
/// unchanged by Card F5. The scaffold's `.mtypes` canonicalization still routes
/// through the GraphQL `formatText` resolver, but the executor is supplied here:
/// under `cfg(test)` it is the real corpus-free executor
/// (`mast_executor::run_in_process_stateless`, a dev-dependency), so the
/// scaffold formats; in a non-test build it falls back to a stub that errs (the
/// binary uses [`run_spec_init_with_exec`] with the injected executor instead,
/// so this stub is never hit in production). Mirrors `lint::run_lint_fmt`.
pub fn run_spec_init(root: &str, stdout: &mut dyn io::Write, stderr: &mut dyn io::Write) -> i32 {
    #[cfg(test)]
    let stateless: &StatelessExec = &mast_executor::run_in_process_stateless;
    #[cfg(not(test))]
    let stateless: &StatelessExec = &|_q, _v| {
        Err(
            "stateless GraphQL execution is unavailable (run_spec_init called without an injected executor)"
                .to_string(),
        )
    };
    run_spec_init_with_exec(root, stdout, stderr, stateless)
}

/// Full entry point for `mast spec init` that accepts the injected corpus-free
/// [`StatelessExec`] used to canonicalize the scaffolded `vocabulary.mtypes`
/// through the GraphQL `formatText` resolver (Card F5). The binary dispatch
/// passes the real executor; the public [`run_spec_init`] wrapper injects a
/// `cfg(test)` executor for test call sites. Mirrors
/// `lint::run_lint_fmt_with_root`.
pub fn run_spec_init_with_exec(
    root: &str,
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
    stateless_exec: &StatelessExec,
) -> i32 {
    let root_path = Path::new(root);
    let cfg_path = root_path.join("mast.toml");
    let mut changed = false;
    if !cfg_path.exists() {
        if let Err(e) = std::fs::write(&cfg_path, "specs_dir = \"specs\"\n") {
            let _ = writeln!(stderr, "spec init: {}: {}", cfg_path.display(), e);
            return 3;
        }
        let _ = writeln!(
            stdout,
            "spec init: created {} (specs_dir = \"specs\")",
            cfg_path.display()
        );
        changed = true;
    }

    // Scaffold a `.mastignore` at the repo root so every mast project ships
    // with one and consumers discover the mechanism. It is comment-only by
    // default (blank/`#` lines are filtered by `mast_index::load_ignore_file`),
    // so the placeholder is an inert no-op until an operator uncomments a rule.
    let ignore_path = root_path.join(".mastignore");
    if !ignore_path.exists() {
        let ignore_content = "\
# .mastignore -- paths excluded from `mast` spec discovery.
#
# One path prefix or glob per line; lines starting with '#' and blank lines
# are ignored. A trailing '/' matches a directory and everything under it.
# `mast` walks from this directory and skips anything matched here, so vendored
# code, build output, and nested mast projects never pollute the corpus.
#
# Uncomment or add entries as needed:
# target/
# node_modules/
# vendor/
# examples/
";
        if let Err(e) = std::fs::write(&ignore_path, ignore_content) {
            let _ = writeln!(stderr, "spec init: {}: {}", ignore_path.display(), e);
            return 3;
        }
        let _ = writeln!(stdout, "spec init: created {}", ignore_path.display());
        changed = true;
    }

    // Honor whatever specs_dir the (possibly pre-existing) config names.
    // We parse the TOML directly instead of going through `mast_config::load`
    // because that loader stat-verifies specs_dir and treats a missing
    // dir as an error — which would defeat the very thing init is here to
    // do. Fall back to `<root>/specs` if mast.toml is unparseable;
    // operators with malformed config can repair and re-run.
    let specs_dir_rel: Option<String> = std::fs::read_to_string(&cfg_path)
        .ok()
        .and_then(|s| s.parse::<toml::Value>().ok())
        .and_then(|v| {
            v.get("specs_dir")
                .and_then(|x| x.as_str())
                .map(String::from)
        });
    let specs_dir: PathBuf = specs_dir_rel
        .map(|rel| root_path.join(rel))
        .unwrap_or_else(|| root_path.join("specs"));
    if !specs_dir.exists() {
        if let Err(e) = std::fs::create_dir_all(&specs_dir) {
            let _ = writeln!(stderr, "spec init: {}: {}", specs_dir.display(), e);
            return 3;
        }
        let _ = writeln!(stdout, "spec init: created {}/", specs_dir.display());
        changed = true;
    }

    // Scaffold a default vocabulary.mtypes file when no .mtypes file exists
    // in specs_dir yet (march-typing R8 `scaffold_default_mtypes`).
    let has_mtypes = specs_dir
        .read_dir()
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .any(|e| e.path().extension().is_some_and(|ext| ext == "mtypes"))
        })
        .unwrap_or(false);
    if !has_mtypes {
        let mtypes_path = specs_dir.join("vocabulary.mtypes");
        let mtypes_content = "\
spec: vocabulary
title: Project edge-type and component-type vocabulary
status: pending
version: 1
default-edge-type: Calls

EdgeTypes
  edge-type Calls
    transport: in-process
    direction: directed
    description: a component synchronously invokes an operation on another component
  edge-type Reads
    transport: in-process
    direction: directed
    description: a component reads data owned or produced by another component
  edge-type Handles
    transport: http
    direction: inbound
    description: a component receives an inbound request and delegates to domain logic

ComponentTypes
  component-type service
    description: encapsulates domain logic and exposes operations to consumers
  component-type controller
    description: handles inbound requests and delegates to domain services
  component-type repository
    description: manages persistence and data access for a bounded context
  component-type gateway
    description: mediates access across a trust or network boundary
  component-type proxy
    description: controls access to another component via delegation or interception
  component-type adapter
    description: translates between two incompatible interfaces
  component-type facade
    description: provides a simplified interface to a complex subsystem
  component-type factory
    description: encapsulates object creation logic
  component-type dispatcher
    description: routes commands or events to their handlers
  component-type coordinator
    description: orchestrates multi-step workflows across components
  component-type middleware
    description: intercepts and transforms requests in a processing pipeline
  component-type registry
    description: maintains a directory of available services or components
  component-type validator
    description: enforces domain rules and input constraints
  component-type scanner
    description: discovers or indexes resources by walking a search space
  component-type store
    description: provides in-memory queryable storage for domain entities
";
        // march-typing R8 `canonical_scaffold`: route the scaffold through the
        // same parse->format pipeline `mast lint ci`'s fmt-check uses, so the
        // bytes written are canonical and a freshly-initialized repo passes the
        // format phase. The seed declares a starter `EdgeTypes` vocabulary
        // (Calls/Reads/Handles) plus a `default-edge-type:` header alongside
        // the ComponentTypes seed, so the first `edge-type-undeclared` warning
        // an author hits has a local template to copy from.
        //
        // Card F5: the formatter is reached through the stateless GraphQL
        // `formatText(text, MTYPES, 0)` resolver, which re-parses `mtypes_content`
        // and produces byte-identical canonical bytes to the former direct
        // `format(&ast)` call (width 0 / no reflow). The resolver runs corpus-free
        // through the injected [`StatelessExec`], so it formats cleanly here on a
        // bare root with no `mast.toml`. On any resolver error the raw literal is
        // written, matching the pre-routing parse-error/non-ascii fallback.
        let canonical = format_text_via_graphql(
            stateless_exec,
            mtypes_content,
            mast_lang_ast::FileKind::MarchTypes,
            0,
        )
        .unwrap_or_else(|_| mtypes_content.to_string());
        if let Err(e) = mast_internal_utils::fs::atomic_write(&mtypes_path, canonical.as_bytes()) {
            let _ = writeln!(stderr, "spec init: {}: {}", mtypes_path.display(), e);
            return 3;
        }
        let _ = writeln!(stdout, "spec init: created {}", mtypes_path.display());
        changed = true;
    }

    if !changed {
        let _ = writeln!(stdout, "spec init: already initialized");
    }
    0
}

// ── Card 2.1 — narrow-waist write routing (createSpec/writeSpec/deleteSpec) ───
//
// The three CLI mutation verbs (`spec create`, `spec write`, `spec delete`) and
// the AGENTS.md import write (`context::write_via_pipeline`) used to call
// `mast_manager_core::write::*` DIRECTLY. Per the narrow-waist invariant
// (presentation-layer R4 `mutations_through_manager`, ADR-016 "one schema
// surface"), every write now routes through the GraphQL facade — the same
// `createSpec`/`writeSpec`/`deleteSpec` mutations `serve` uses — executed via
// the injected in-process executor seam (`crate::read_transport::InProcessExec`),
// mirroring `run_mask_patch`'s `patchSpec` routing.
//
// The mutations return a `MutationResult` envelope (`success`, `message`,
// `findings`, `warnings`, `baseFingerprint`). `render_write_mutation_result`
// drives the CLI's stdout/stderr/exit-code shape from that envelope, preserving
// the pre-routing behavior byte-for-byte. Client-side gates that the facade
// mutations do not carry (`--confirm` on delete, `--strict` warning escalation
// on write) are enforced in the CLI around the mutation call.

/// Render a write-path `MutationResult` (createSpec / writeSpec / deleteSpec)
/// into the CLI's stdout/stderr + exit-code shape.
///
/// On `success`: emits `success_line` (the file path / "deleted: <path>"
/// confirmation the direct-pipeline path printed) on stdout, then any non-error
/// findings AND legacy `warnings` strings as `{prefix}: warning: …` on stderr.
/// Returns 0.
///
/// On failure: a structured `baselineMismatch` renders the
/// "baseline mismatch …" diagnostic (exit 1); otherwise error findings (or the
/// envelope `message`) are written to stderr (exit 1). The executor surfaces all
/// pipeline errors (parse, lint, spec-ID mismatch, already-exists, unknown-spec,
/// invalid-spec-id, baseline mismatch) through `message`, so substring contracts
/// (`"mismatch"`, `"already exists"`, `"unknown spec"`, `"invalid spec ID"`)
/// hold on this path exactly as they did on the direct-pipeline path.
fn render_write_mutation_result(
    data: &serde_json::Value,
    result_field: &str,
    prefix: &str,
    success_line: &str,
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
) -> i32 {
    let result = match data.get(result_field) {
        Some(r) => r,
        None => {
            writeln!(
                stderr,
                "{}: unexpected response shape (no {} field)",
                prefix, result_field
            )
            .ok();
            return 1;
        }
    };

    let success = result
        .get("success")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    if success {
        writeln!(stdout, "{}", success_line).ok();
        // Surface non-error findings and the legacy warnings array as warnings.
        if let Some(findings) = result.get("findings").and_then(|v| v.as_array()) {
            for f in findings {
                let sev = f
                    .get("severity")
                    .and_then(|v| v.as_str())
                    .unwrap_or("warning");
                let msg = f.get("message").and_then(|v| v.as_str()).unwrap_or("");
                // Wire `Severity` is SCREAMING-CASE (`ERROR`/`WARNING`/`INFO`);
                // compare case-insensitively (CARD FIX-2).
                if !sev.eq_ignore_ascii_case("error") {
                    writeln!(stderr, "{}: warning: {}", prefix, msg).ok();
                }
            }
        }
        if let Some(warnings) = result.get("warnings").and_then(|v| v.as_array()) {
            for w in warnings {
                if let Some(msg) = w.as_str() {
                    writeln!(stderr, "{}: warning: {}", prefix, msg).ok();
                }
            }
        }
        return 0;
    }

    // Failure: structured CAS mismatch first (exit 1).
    if let Some(code) = crate::read_transport::render_cas_mismatch(result, prefix, stderr) {
        return code;
    }

    // Error findings, else the envelope message. The exit code splits between
    // "finding path" (parse / lint / non-ascii rejection → exit 2,
    // cli-api-contract R7 `finding_path`) and "user error" (already-exists /
    // unknown-spec / spec-ID-mismatch / invalid-id → exit 1, R7 `user_path`),
    // matching the pre-routing `render_pipeline_error` split.
    if let Some(findings) = result
        .get("findings")
        .and_then(|v| v.as_array())
        .filter(|a| !a.is_empty())
    {
        // Typed findings present: any error-severity finding is a finding-path
        // rejection (exit 2). The GraphQL `Severity` enum serializes
        // SCREAMING-CASE on the wire (`ERROR` / `WARNING` / `INFO`), so the
        // comparison is case-insensitive; the printed token is lowercased so the
        // diagnostic line stays `spec write: error: …` (CARD FIX-2).
        let mut has_error = false;
        for f in findings {
            let sev_raw = f
                .get("severity")
                .and_then(|v| v.as_str())
                .unwrap_or("error");
            let sev = sev_raw.to_ascii_lowercase();
            let msg = f.get("message").and_then(|v| v.as_str()).unwrap_or("");
            if sev == "error" {
                has_error = true;
            }
            writeln!(stderr, "{}: {}: {}", prefix, sev, msg).ok();
        }
        return if has_error { 2 } else { 1 };
    }

    // No typed findings: classify by the flattened pipeline-error message. The
    // `writeSpec`/`createSpec` resolvers currently collapse parse/lint/non-ascii
    // rejections to the `PipelineError` `Display` string (no typed findings on
    // the envelope yet), so the finding-path exit code is recovered by exact /
    // prefix matching against those stable typed-error strings.
    if let Some(msg) = result.get("message").and_then(|v| v.as_str()) {
        writeln!(stderr, "{}: {}", prefix, msg).ok();
        let is_finding = msg == "lint error"
            || msg.starts_with("parse error")
            || msg.starts_with("non-ascii content:");
        if is_finding {
            return 2;
        }
    } else {
        writeln!(stderr, "{}: write failed", prefix).ok();
    }
    1
}

/// Compute the on-disk path string the create/write pipeline would print for
/// `<spec_id>.<ext>` under the configured `specs_dir`. Mirrors
/// `mast_manager_core`'s `cfg.specs_dir.join(...).to_string_lossy()` so the
/// stdout path line is byte-identical to the pre-routing direct path.
fn scaffold_path_str(root: &str, spec_id: &str, ext: &str) -> String {
    let specs_dir = mast_config::load(root)
        .map(|c| c.specs_dir)
        .unwrap_or_else(|_| std::path::Path::new(root).join("specs"));
    specs_dir
        .join(format!("{}.{}", spec_id, ext))
        .to_string_lossy()
        .into_owned()
}

/// Scaffold a minimal valid spec file at `<specs_dir>/<spec_id>.<ext>`.
/// Mirrors Go's `RunSpecCreate`, extended with `--kind march|mspec|mtypes`
/// per cli-api-contract R16 `scaffold_subcommand` and lang-march R14
/// `spec_create_kind_flag`.
///
/// Card 2.1: routes through the `createSpec` GraphQL facade mutation (executed
/// via the injected in-process executor) instead of calling
/// `mast_manager_core::write::create_spec` directly. CLI-side arg validation
/// (`validate_spec_id`, title checks) stays as a fast pre-flight gate.
#[allow(clippy::too_many_arguments)]
pub fn run_spec_create(
    root: &str,
    spec_id: &str,
    title: &str,
    status: &str,
    kind: SpecCreateKind,
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
    in_process_exec: &crate::read_transport::InProcessExec,
) -> i32 {
    if spec_id.is_empty() {
        writeln!(stderr, "spec create: spec ID is required").ok();
        return 1;
    }
    match validate_spec_id(spec_id) {
        SpecIdValidation::Valid => {}
        v => {
            writeln!(stderr, "spec create: {}", v.diagnostic(spec_id)).ok();
            return 1;
        }
    }
    if title.is_empty() {
        writeln!(stderr, "spec create: --title is required").ok();
        return 1;
    }
    if title.contains('\n') || title.contains('\r') {
        writeln!(
            stderr,
            "spec create: --title must be a single line (no newlines)"
        )
        .ok();
        return 1;
    }
    let (kind_str, ext) = match kind {
        SpecCreateKind::Mspec => ("mspec", "mspec"),
        SpecCreateKind::March => ("march", "march"),
        SpecCreateKind::Mtypes => ("mtypes", "mtypes"),
    };

    let mutation_doc = concat!(
        "mutation CreateSpec($input: CreateSpecInput!) {\n",
        "  createSpec(input: $input) {\n",
        "    success\n",
        "    message\n",
        "    findings { code severity line col message entry }\n",
        "    baseFingerprint\n",
        "    baselineMismatch { expected found }\n",
        "    warnings\n",
        "  }\n",
        "}\n",
    );
    // `status` empty → omit so the resolver applies its default ("pending"). The
    // direct path defaulted an empty status to "draft"; preserve that here by
    // sending "draft" explicitly when the CLI passes no status.
    let status_val = if status.is_empty() { "draft" } else { status };
    let vars = serde_json::json!({
        "input": {
            "specId": spec_id,
            "title": title,
            "status": status_val,
            "kind": kind_str,
        }
    });

    let success_line = scaffold_path_str(root, spec_id, ext);
    match in_process_exec(mutation_doc, vars, root) {
        Ok(data) => render_write_mutation_result(
            &data,
            "createSpec",
            "spec create",
            &success_line,
            stdout,
            stderr,
        ),
        Err(msg) => {
            writeln!(stderr, "spec create: {}", msg).ok();
            1
        }
    }
}

/// Output formatted spec content with optional inbound augmentation section.
/// Mirrors Go's `RunSpecRead`.
///
/// When `json_output` is `true` (`--format json`), emits a single-line JSON
/// object `{"content": "<escaped>", "fingerprint": "<hex>"}`. This is the
/// only surface that emits the per-spec content fingerprint (FNV-1a 64-bit,
/// computed from the canonical content bytes) for compare-and-swap writes.
#[allow(clippy::too_many_arguments)] // mirrors Go signature
pub fn run_spec_read(
    root: &str,
    spec_id: &str,
    no_inbound: bool,
    with_stats: bool,
    with_cited_by: &str,
    with_rules: bool,
    with_blocked_by: bool,
    json_output: bool,
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
) -> i32 {
    let (corpus, issues) = match load_corpus_for_cli(root, stderr) {
        Some(r) => r,
        None => return 1,
    };
    report_load_issues(&issues, stderr);
    // Resolve the spec's canonical formatted text — try `.mspec` first
    // (NodeId::spec), then `.march` (NodeId::domain), then `.mtypes`
    // (vocab_file_index). `spec_by_id` indexes only `.mspec` nodes, so
    // `.march`/`.mtypes` IDs must use the kind-appropriate accessor (BUGFIX-1).
    let content = match corpus.spec_by_id(spec_id) {
        Some(s) if !s.formatted.is_empty() => s.formatted.clone(),
        Some(_) => {
            writeln!(stderr, "spec read: no formatted content for {:?}", spec_id).ok();
            return 1;
        }
        None => {
            // Try .march (Domain node)
            if let Some(d) = corpus.domain_by_id(spec_id) {
                if !d.formatted.is_empty() {
                    d.formatted.clone()
                } else {
                    match std::fs::read_to_string(&d.file_path) {
                        Ok(t) => t,
                        Err(e) => {
                            writeln!(stderr, "spec read: read march file: {e}").ok();
                            return 1;
                        }
                    }
                }
            } else if let Some((file_path, formatted)) = corpus.vocab_file_by_id(spec_id) {
                // Try .mtypes (vocab_file_index)
                if !formatted.is_empty() {
                    formatted
                } else {
                    match std::fs::read_to_string(&file_path) {
                        Ok(t) => t,
                        Err(e) => {
                            writeln!(stderr, "spec read: read mtypes file: {e}").ok();
                            return 1;
                        }
                    }
                }
            } else {
                writeln!(stderr, "spec read: unknown spec {:?}", spec_id).ok();
                return 1;
            }
        }
    };

    // JSON output mode (`--format json`): the fingerprint is computed from
    // the same canonical content bytes the write pipeline will compare
    // against, so a read → edit → write --base-fingerprint round-trip is
    // race-detectable.
    if json_output {
        let fp = mast_internal_utils::content_fingerprint(content.as_bytes());
        let obj = serde_json::json!({ "content": content, "fingerprint": fp });
        match serde_json::to_string(&obj) {
            Ok(s) => {
                writeln!(stdout, "{}", s).ok();
                return 0;
            }
            Err(e) => {
                writeln!(stderr, "spec read: json serialization failed: {}", e).ok();
                return 1;
            }
        }
    }

    struct Section {
        name: &'static str,
        text: String,
    }
    let mut sections: Vec<Section> = Vec::new();

    if !no_inbound {
        let inb = mast_inspect::inbound(spec_id, &corpus);
        sections.push(Section {
            name: "Inbound",
            text: render_inbound_text(&inb),
        });
    }
    if with_stats {
        let stats = corpus.stats();
        sections.push(Section {
            name: "Stats",
            text: render_stats_text(&stats),
        });
    }
    if !with_cited_by.is_empty() {
        let citing = corpus.cited_by(with_cited_by);
        sections.push(Section {
            name: "Cited by",
            text: render_cited_by_text(&citing),
        });
    }
    if with_rules {
        let rules = corpus.rules_by_spec(spec_id);
        sections.push(Section {
            name: "Rules",
            text: render_rules_summary_text(&rules),
        });
    }
    if with_blocked_by {
        let blockers = corpus.blocking_specs(spec_id);
        sections.push(Section {
            name: "Blocked by",
            text: render_blocked_by_text(&blockers),
        });
    }

    write!(stdout, "{}", content).ok();
    for s in &sections {
        write!(stdout, "\n--- {} ---\n", s.name).ok();
        write!(stdout, "{}", s.text).ok();
    }
    0
}

/// Resolve the on-disk path string for an existing `<spec_id>` under
/// `specs_dir`, probing `.mspec` → `.march` → `.mtypes` (the order the write
/// pipeline uses) and defaulting to `.mspec` when no file exists yet. Used to
/// reproduce the `result.path` stdout line the direct write pipeline printed.
fn existing_spec_path_str(root: &str, spec_id: &str) -> String {
    let specs_dir = mast_config::load(root)
        .map(|c| c.specs_dir)
        .unwrap_or_else(|_| std::path::Path::new(root).join("specs"));
    for ext in ["mspec", "march", "mtypes"] {
        let p = specs_dir.join(format!("{}.{}", spec_id, ext));
        if p.exists() {
            return p.to_string_lossy().into_owned();
        }
    }
    specs_dir
        .join(format!("{}.mspec", spec_id))
        .to_string_lossy()
        .into_owned()
}

/// Run a `lintCheck` query in-process and return `Some(warning_count)` on a
/// successful query, or `None` if the executor/query failed. Used by the
/// `spec write --lint --strict` path to escalate post-write linker warnings to
/// exit 2 (cli-api-contract R8 `affects_spec_write`) — a capability the
/// `writeSpec` mutation envelope does not carry directly (it drops post-write
/// linker warnings when `strict=false`), so the CLI composes it from the
/// already-committed write plus a follow-up `lintCheck`.
fn post_write_warning_count(
    root: &str,
    in_process_exec: &crate::read_transport::InProcessExec,
) -> Option<i64> {
    let doc = concat!(
        "query LintCheck {\n",
        "  lintCheck {\n",
        "    warningCount\n",
        "  }\n",
        "}\n",
    );
    match in_process_exec(doc, serde_json::json!({}), root) {
        Ok(data) => data
            .get("lintCheck")
            .and_then(|v| v.get("warningCount"))
            .and_then(|v| v.as_i64()),
        Err(_) => None,
    }
}

/// Thin CLI adapter for `mast spec write`. Reads stdin and routes the
/// full-content replacement through the `writeSpec` GraphQL facade mutation
/// (Card 2.1) — executed via the injected in-process executor — instead of
/// calling `mast_manager_core::write::write_spec` directly.
///
/// `base_fingerprint`: when `Some(<hex>)`, the write is gated on the on-disk
/// content matching that fingerprint (compare-and-swap, T3.A) via the
/// mutation's `baseFingerprint` input.  `None` gives the pre-existing
/// last-writer-wins behavior.
///
/// `run_link`/`strict`: the mutation's `link` input drives the post-write
/// cross-spec linker (rollback-on-error is enforced inside the resolver). The
/// `strict` warning-escalation half of cli-api-contract R8 is reconstructed
/// CLI-side: after a committed `--lint` write, a `lintCheck` query reports the
/// post-write warning count, and any warning escalates the exit code to 2
/// (matching the direct pipeline's `LinkWarningsStrict` exit-2-no-rollback
/// semantics).
#[allow(clippy::too_many_arguments)] // mirrors the run_spec_read adapter shape
pub fn run_spec_write(
    root: &str,
    spec_id: &str,
    stdin: &mut dyn io::Read,
    run_link: bool,
    strict: bool,
    base_fingerprint: Option<&str>,
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
    in_process_exec: &crate::read_transport::InProcessExec,
) -> i32 {
    let mut raw = String::new();
    if let Err(e) = std::io::Read::read_to_string(stdin, &mut raw) {
        writeln!(stderr, "spec write: reading stdin: {}", e).ok();
        return 3;
    }

    let mutation_doc = concat!(
        "mutation WriteSpec($input: WriteSpecInput!) {\n",
        "  writeSpec(input: $input) {\n",
        "    success\n",
        "    message\n",
        "    findings { code severity line col message entry }\n",
        "    baseFingerprint\n",
        "    baselineMismatch { expected found }\n",
        "    warnings\n",
        "  }\n",
        "}\n",
    );
    let vars = serde_json::json!({
        "input": {
            "specId": spec_id,
            "content": raw,
            "baseFingerprint": base_fingerprint,
            "link": run_link,
        }
    });

    let success_line = existing_spec_path_str(root, spec_id);
    let code = match in_process_exec(mutation_doc, vars, root) {
        Ok(data) => render_write_mutation_result(
            &data,
            "writeSpec",
            "spec write",
            &success_line,
            stdout,
            stderr,
        ),
        Err(msg) => {
            writeln!(stderr, "spec write: {}", msg).ok();
            1
        }
    };

    // R8 affects_spec_write: under `--lint --strict`, a committed write that
    // leaves any post-write linker warning escalates the exit code to 2 (no
    // rollback — the file is retained). The resolver already rolled back on a
    // post-write linker *error*; here we only escalate on residual warnings.
    if code == 0 && run_link && strict {
        if let Some(warn_count) = post_write_warning_count(root, in_process_exec) {
            if warn_count > 0 {
                return 2;
            }
        }
    }
    code
}

/// Thin CLI adapter for `mast spec patch` (the 9 typed call sites: header
/// set/remove, rule add/update/remove/set-status, boundary add/remove).
///
/// Cards D+E+F (`docs/typed-patch-routing-design.md`): the typed `Patch` is
/// translated to the equivalent `patchSpec` / `patchMarch` / `patchMtypes`
/// mask and dispatched through the in-process GraphQL executor — the LAST
/// `cli → mast_manager_core::write` call edge is gone. The existence checks
/// (rule add-collision, update unknown-id / id-mismatch, remove unknown-id)
/// are now raised by the mask rule resolver (Card C) as
/// `GateError::Apply(PatchError)`, rendered byte-identically by
/// [`render_typed_patch_result`] (Card D, prefix stripped).
///
/// The 5-arg public signature is PRESERVED (Finding C) so external callers keep
/// compiling. It constructs the engine-free
/// [`default_in_process_exec`](crate::default_in_process_exec) internally — the
/// same stub the read path uses when no real executor is injected. The binary
/// (`cmd/mast`) and the integration tests drive [`run_patch_with_exec`] with the
/// real `mast_executor::run_in_process` instead (the binary via the Card-F
/// dispatch threading; tests via an explicit injected `EXEC`). Mirrors the
/// `run_spec_init` / `run_spec_init_with_exec` split.
pub fn run_patch(
    root: &str,
    spec_id: &str,
    patch: crate::spec_patch::Patch,
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
) -> i32 {
    run_patch_with_exec(
        root,
        spec_id,
        patch,
        stdout,
        stderr,
        &crate::default_in_process_exec,
        &crate::default_stateless_exec,
    )
}

/// Full entry point for `mast spec patch` that accepts the injected in-process
/// [`InProcessExec`](crate::read_transport::InProcessExec). The binary dispatch
/// (Card F) threads the real executor; the public [`run_patch`] wrapper injects
/// the engine-free default stub for callers that have no executor (Finding C).
///
/// Routes the typed `Patch` through the mask facade:
/// - `HeaderSet { key, value }` (any file kind) → generic `headers`
///   keyed-leaf entry (upsert when `value` is `Some`, tombstone when `None`).
/// - `RuleAdd` / `RuleUpdate` / `RuleRemove` → a `RuleEntryInput` tagged with
///   `mode: Add | Update | Remove` (existence-checked manager op, Card C).
/// - `RuleSetStatus` → a `RuleEntryInput` carrying `status` + `anchors` (the
///   keyed status-set path; `mode: None` ⇒ Upsert).
/// - `BoundaryAdd` / `BoundaryRemove { dir, idx }` → read the current boundary
///   list, apply the add / remove-by-direction-index CLI-side, then send BOTH
///   `boundaryIn` and `boundaryOut` (the full new lists) via the
///   multiline-preserving structured boundary fields. An out-of-bounds remove
///   is rejected CLI-side (byte-identical to `PatchError::BoundaryIndexOutOfBounds`),
///   no mutation dispatched.
#[allow(clippy::too_many_arguments)]
pub fn run_patch_with_exec(
    root: &str,
    spec_id: &str,
    patch: crate::spec_patch::Patch,
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
    in_process_exec: &crate::read_transport::InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32 {
    use crate::read_transport::render_typed_patch_result;
    use crate::spec_patch::Patch;

    // Detect the file kind from the corpus (mspec → march → mtypes), mirroring
    // `run_mask_patch`. Kind-detection failure surfaces as "unknown spec" + exit
    // 1 (r16 `spec_patch_unknown_spec_returns_exit1`). The pre-patch spec-level
    // status is captured in the same corpus pass so a `rule set-status` that
    // auto-flips a pending spec to active can REPORT the flip afterwards (the
    // flip is a named, visible step per manager-layer {status_reconciliation},
    // not an invisible side effect).
    let (kind, pre_status_pending) = {
        let corpus = match load_corpus_for_cli(root, stderr) {
            Some((c, issues)) => {
                report_load_issues(&issues, stderr);
                c
            }
            None => return 1,
        };
        let pre_status_pending = corpus
            .spec_by_id(spec_id)
            .map(|s| s.status.as_str() == "pending")
            .unwrap_or(false);
        match detect_mask_kind(&corpus, spec_id) {
            Some(k) => (k, pre_status_pending),
            None => {
                writeln!(stderr, "spec patch: unknown spec {:?}", spec_id).ok();
                return 1;
            }
        }
    };

    // Rule and boundary patches are only valid on `.mspec`; header patches are
    // valid on all three kinds. Reject the mismatched-kind cases CLI-side with
    // the manager's `UnsupportedPatchKind` wording (byte-faithful to the prior
    // direct path) before constructing a mask the resolver would reject anyway.
    let ext = match kind {
        MaskKind::Spec => "mspec",
        MaskKind::March => "march",
        MaskKind::Mtypes => "mtypes",
    };
    if !matches!(kind, MaskKind::Spec) && !matches!(patch, Patch::HeaderSet { .. }) {
        writeln!(
            stderr,
            "spec patch: patch kind {:?} is not supported for .{} files; \
             only `header set`/`header remove` are valid for this file kind",
            patch.kind_label(),
            ext
        )
        .ok();
        return 1;
    }

    // Build the mask JSON for this patch. Boundary ops need the current on-disk
    // boundary list, so `build_patch_mask` may itself fail (read/parse error or
    // out-of-bounds) — those are rendered CLI-side and short-circuit.
    let mask = match build_patch_mask(root, spec_id, &patch, stderr, stateless_exec) {
        Ok(m) => m,
        Err(code) => return code,
    };

    let (mutation_doc, result_field) = patch_mutation_doc(&kind);

    let selector = serde_json::json!({
        "specId": spec_id,
        "baseFingerprint": serde_json::Value::Null,
    });
    let vars = serde_json::json!({
        "selector": selector,
        "mask": mask,
        "dryRun": false,
    });

    let success_path = existing_spec_path_str(root, spec_id);
    let is_set_status = matches!(patch, Patch::RuleSetStatus { .. });
    let code = match in_process_exec(mutation_doc, vars, root) {
        Ok(data) => render_typed_patch_result(
            &data,
            result_field,
            "spec patch",
            &success_path,
            stdout,
            stderr,
        ),
        Err(msg) => {
            writeln!(stderr, "spec patch: {}", strip_apply_prefix(&msg)).ok();
            1
        }
    };

    // Report the §4.3 auto-flip when it fired: a `rule set-status` on a
    // pending spec whose committed bytes now read `status: active` graduated
    // the spec in the same atomic write (first-graduation or last-pending-rule
    // trigger — `maybe_flip_spec_status`). The flip is a named, visible step
    // (manager-layer R29 `status_reconciliation_post_merge`); printing it here
    // keeps the CLI's documented mental model observable instead of silent.
    if code == 0 && is_set_status && pre_status_pending {
        let now_active = std::fs::read_to_string(&success_path)
            .map(|text| text.lines().any(|l| l.trim_end() == "status: active"))
            .unwrap_or(false);
        if now_active {
            writeln!(
                stdout,
                "spec patch: spec status auto-flipped: pending -> active \
                 (graduating a rule activates a pending spec; any remaining \
                 [pending] rules are unchanged)"
            )
            .ok();
        }
    }
    code
}

/// Strip a leading `apply: ` / `parse: ` `GateError` discriminator prefix from a
/// raw executor error string, mirroring the finding-message stripping in
/// [`render_typed_patch_result`]. Returns the message unchanged when absent.
fn strip_apply_prefix(msg: &str) -> &str {
    msg.strip_prefix("apply: ")
        .or_else(|| msg.strip_prefix("parse: "))
        .unwrap_or(msg)
}

/// Pick the `(mutation_doc, result_field)` for the detected file kind. Each
/// mutation shares the same `MutationResult` selection set used by
/// [`render_typed_patch_result`] (`success` / `message` / `findings` /
/// `baselineMismatch`).
fn patch_mutation_doc(kind: &MaskKind) -> (&'static str, &'static str) {
    match kind {
        MaskKind::Spec => (
            concat!(
                "mutation PatchSpec(",
                "$selector: SpecSelectorInput!, ",
                "$mask: PatchInput!, ",
                "$dryRun: Boolean!",
                ") {\n",
                "  patchSpec(selector: $selector, mask: $mask, dryRun: $dryRun) {\n",
                "    success\n",
                "    message\n",
                "    findings { code severity line col message entry }\n",
                "    baselineMismatch { expected found }\n",
                "  }\n",
                "}\n",
            ),
            "patchSpec",
        ),
        MaskKind::March => (
            concat!(
                "mutation PatchMarch(",
                "$selector: SpecSelectorInput!, ",
                "$mask: MarchPatchInput!, ",
                "$dryRun: Boolean!",
                ") {\n",
                "  patchMarch(selector: $selector, mask: $mask, dryRun: $dryRun) {\n",
                "    success\n",
                "    message\n",
                "    findings { code severity line col message entry }\n",
                "    baselineMismatch { expected found }\n",
                "  }\n",
                "}\n",
            ),
            "patchMarch",
        ),
        MaskKind::Mtypes => (
            concat!(
                "mutation PatchMtypes(",
                "$selector: SpecSelectorInput!, ",
                "$mask: MtypesPatchInput!, ",
                "$dryRun: Boolean!",
                ") {\n",
                "  patchMtypes(selector: $selector, mask: $mask, dryRun: $dryRun) {\n",
                "    success\n",
                "    message\n",
                "    findings { code severity line col message entry }\n",
                "    baselineMismatch { expected found }\n",
                "  }\n",
                "}\n",
            ),
            "patchMtypes",
        ),
    }
}

/// Translate a typed [`Patch`](crate::spec_patch::Patch) into the JSON mask the
/// `patchSpec` / `patchMarch` / `patchMtypes` mutations accept.
///
/// Returns `Err(exit_code)` for the CLI-side preconditions that must surface
/// before any mutation is dispatched: a boundary read/parse failure, or an
/// out-of-bounds boundary remove (byte-identical to
/// `PatchError::BoundaryIndexOutOfBounds`).
fn build_patch_mask(
    root: &str,
    spec_id: &str,
    patch: &crate::spec_patch::Patch,
    stderr: &mut dyn io::Write,
    stateless_exec: &StatelessExec,
) -> Result<serde_json::Value, i32> {
    use crate::spec_patch::Patch;

    match patch {
        Patch::HeaderSet { key, value } => Ok(serde_json::json!({
            "headers": [{
                "key": key,
                "value": value,
                "delete": value.is_none(),
            }],
        })),
        Patch::RuleAdd(rule) => Ok(serde_json::json!({
            "rules": [rule_entry(rule.rule_id, Some(rule_to_text(stateless_exec, rule)), "ADD")],
        })),
        Patch::RuleUpdate { rule_id, rule } => Ok(serde_json::json!({
            "rules": [rule_entry(*rule_id, Some(rule_to_text(stateless_exec, rule)), "UPDATE")],
        })),
        Patch::RuleRemove(rule_id) => Ok(serde_json::json!({
            "rules": [rule_entry(*rule_id, None, "REMOVE")],
        })),
        Patch::RuleSetStatus {
            rule_id,
            status,
            anchors,
        } => Ok(serde_json::json!({
            "rules": [{
                "id": rule_id.get(),
                "status": status.as_str(),
                "anchors": anchors,
            }],
        })),
        Patch::BoundaryAdd(entry) => {
            let mut boundary = read_boundary(root, spec_id, stderr)?;
            boundary.push(entry.clone());
            Ok(boundary_mask(&boundary))
        }
        Patch::BoundaryRemove { direction, index } => {
            let mut boundary = read_boundary(root, spec_id, stderr)?;
            match boundary_absolute_index(&boundary, direction, *index) {
                Some(abs) => {
                    boundary.remove(abs);
                    Ok(boundary_mask(&boundary))
                }
                None => {
                    let len = boundary
                        .iter()
                        .filter(|e| &e.direction == direction)
                        .count();
                    writeln!(
                        stderr,
                        "spec patch: boundary {} index {} out of bounds (have {})",
                        direction.as_str(),
                        index,
                        len
                    )
                    .ok();
                    Err(1)
                }
            }
        }
    }
}

/// One `RuleEntryInput` JSON object tagged with a dispatch `mode` (`"ADD"` /
/// `"UPDATE"` / `"REMOVE"`), used by the existence-checked rule path (Card C).
fn rule_entry(
    rule_id: mast_lang_ast::RuleId,
    rule_text: Option<String>,
    mode: &str,
) -> serde_json::Value {
    serde_json::json!({
        "id": rule_id.get(),
        "ruleText": rule_text,
        "mode": mode,
    })
}

/// Format a single parsed [`Rule`](mast_lang_ast::Rule) back to canonical
/// `ruleText` so the mask resolver can re-parse it via `parse_single_rule`.
/// `format_rule` is the canonical single-rule formatter; `parse ∘ format` is
/// idempotent, so the re-parsed `Rule` is semantically identical and the final
/// formatted spec is byte-identical to the prior direct `Patch::apply` path.
///
/// Card F6: routes through the GraphQL `formatRuleAst` resolver via the injected
/// corpus-free [`StatelessExec`] instead of calling `mast_lang_format::format_rule`
/// directly. The resolver deserializes the one-rule `SpecFile` AST and formats
/// it, so the returned bytes are byte-identical to the prior direct call. On any
/// resolver error the prior `unwrap_or_default()` fallback is preserved
/// (`String::default()`), keeping the observable patch output unchanged.
fn rule_to_text(exec: &StatelessExec, rule: &mast_lang_ast::Rule) -> String {
    let sf = mast_lang_ast::SpecFile {
        rules: vec![rule.clone()],
        ..Default::default()
    };
    crate::lint::format_rule_via_graphql(exec, &sf, rule.rule_id.get() as i64).unwrap_or_default()
}

/// Read the current structured boundary list for `spec_id` by parsing the
/// on-disk file. Returns `Err(2)` on a read / non-ascii / parse failure
/// (matching the stdin-parse exit code family for malformed input).
fn read_boundary(
    root: &str,
    spec_id: &str,
    stderr: &mut dyn io::Write,
) -> Result<Vec<mast_lang_ast::BoundaryEntry>, i32> {
    let path = existing_spec_path_str(root, spec_id);
    let raw = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) => {
            writeln!(stderr, "spec patch: reading {}: {}", path, e).ok();
            return Err(2);
        }
    };
    let buf = match mast_lang_ast::AsciiBuffer::parse(raw) {
        Ok(b) => b,
        Err(e) => {
            writeln!(stderr, "spec patch: non-ascii-content: {}", e).ok();
            return Err(2);
        }
    };
    let (sf, _errs) = mast_lang_parser::parse(&buf);
    Ok(sf.boundary)
}

/// Resolve the absolute slice index of the `index`-th entry in `direction`
/// (direction-local addressing — mirrors `apply_boundary_remove`). Returns
/// `None` when the per-direction index is out of bounds.
fn boundary_absolute_index(
    boundary: &[mast_lang_ast::BoundaryEntry],
    direction: &mast_lang_ast::Direction,
    index: usize,
) -> Option<usize> {
    let mut matched = 0usize;
    for (i, e) in boundary.iter().enumerate() {
        if &e.direction == direction {
            if matched == index {
                return Some(i);
            }
            matched += 1;
        }
    }
    None
}

/// Build the `{ boundaryIn, boundaryOut }` mask fragment that replaces BOTH
/// directions with their full new lists. Sending both fields yields the
/// canonical grouped (`in`-block then `out`-block) layout the structured
/// boundary resolver produces, so a round-trip over a grouped spec is
/// byte-identical (the multiline flag is preserved per entry).
fn boundary_mask(boundary: &[mast_lang_ast::BoundaryEntry]) -> serde_json::Value {
    use mast_lang_ast::Direction;
    let entries = |dir: &Direction| -> Vec<serde_json::Value> {
        boundary
            .iter()
            .filter(|e| &e.direction == dir)
            .map(|e| serde_json::json!({ "text": e.text, "multiline": e.multiline }))
            .collect()
    };
    serde_json::json!({
        "boundaryIn": { "clear": false, "set": entries(&Direction::In) },
        "boundaryOut": { "clear": false, "set": entries(&Direction::Out) },
    })
}

/// Thin back-compat adapter: the legacy `run_spec_patch` signature is
/// preserved so existing callers continue to compile. Constructs a
/// `Patch::RuleSetStatus` and routes through [`run_patch`] (which now masks the
/// patch through GraphQL — Cards D+E+F) using the engine-free default executor.
pub fn run_spec_patch(
    root: &str,
    spec_id: &str,
    rule_id: u32,
    new_status: mast_lang_ast::Lifecycle,
    anchors: &[String],
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
) -> i32 {
    run_spec_patch_with_exec(
        root,
        spec_id,
        rule_id,
        new_status,
        anchors,
        stdout,
        stderr,
        &crate::default_in_process_exec,
        &crate::default_stateless_exec,
    )
}

/// Status-set entry point for `mast spec patch <id> rule set-status` that accepts
/// the injected [`InProcessExec`](crate::read_transport::InProcessExec). Mirrors
/// [`run_patch_with_exec`]; the [`run_spec_patch`] wrapper injects the default
/// stub. Used by the binary dispatch and by integration tests that supply the
/// real `mast_executor::run_in_process`.
///
/// `stateless_exec` is threaded for signature symmetry with `run_patch_with_exec`
/// (Card F6 routes rule-body formatting through the GraphQL `formatRuleAst`
/// resolver); the `RuleSetStatus` patch this wrapper builds carries no rule body
/// so the stateless exec is never actually invoked on this path.
#[allow(clippy::too_many_arguments)]
pub fn run_spec_patch_with_exec(
    root: &str,
    spec_id: &str,
    rule_id: u32,
    new_status: mast_lang_ast::Lifecycle,
    anchors: &[String],
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
    in_process_exec: &crate::read_transport::InProcessExec,
    stateless_exec: &StatelessExec,
) -> i32 {
    let patch = crate::spec_patch::Patch::RuleSetStatus {
        rule_id: mast_lang_ast::RuleId::new(rule_id),
        status: new_status,
        anchors: anchors.to_vec(),
    };
    run_patch_with_exec(
        root,
        spec_id,
        patch,
        stdout,
        stderr,
        in_process_exec,
        stateless_exec,
    )
}

/// Thin CLI adapter for `mast spec delete`. Routes through the `deleteSpec`
/// GraphQL facade mutation (Card 2.1) — executed via the injected in-process
/// executor — instead of calling `mast_manager_core::write::delete_spec`
/// directly.
///
/// The `--confirm` gate (cli-api-contract R13 `spec_delete_only`) is enforced
/// CLI-side here: the `DeleteSpecInput` facade mutation carries no `confirm`
/// field (the resolver always commits), so the destructive-op guard lives in
/// the CLI before the mutation is dispatched — no bytes are touched without it.
pub fn run_spec_delete(
    root: &str,
    spec_id: &str,
    confirm: bool,
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
    in_process_exec: &crate::read_transport::InProcessExec,
) -> i32 {
    if !confirm {
        writeln!(stderr, "spec delete: --confirm is required").ok();
        return 1;
    }

    // Resolve the path before the delete so the "deleted: <path>" line matches
    // the direct pipeline's `result.path` (the file is gone after the mutation).
    let success_line = format!("deleted: {}", existing_spec_path_str(root, spec_id));

    let mutation_doc = concat!(
        "mutation DeleteSpec($input: DeleteSpecInput!) {\n",
        "  deleteSpec(input: $input) {\n",
        "    success\n",
        "    message\n",
        "    findings { code severity line col message entry }\n",
        "    baseFingerprint\n",
        "    baselineMismatch { expected found }\n",
        "    warnings\n",
        "  }\n",
        "}\n",
    );
    let vars = serde_json::json!({ "input": { "specId": spec_id } });

    match in_process_exec(mutation_doc, vars, root) {
        Ok(data) => render_write_mutation_result(
            &data,
            "deleteSpec",
            "spec delete",
            &success_line,
            stdout,
            stderr,
        ),
        Err(msg) => {
            writeln!(stderr, "spec delete: {}", msg).ok();
            1
        }
    }
}

// ── P2-T14: mask-builder write surface ───────────────────────────────────────

/// File-kind enum for mask-patch routing. Detected from the corpus by looking
/// up the `spec_id` in the spec index first (`.mspec`), then the domain index
/// (`.march`), then the vocab-file index (`.mtypes`).
enum MaskKind {
    Spec,
    March,
    Mtypes,
}

/// Detect which kind of file `spec_id` refers to by probing the corpus in the
/// same order BUGFIX-1 uses for `run_spec_read`: spec → domain → vocab.
fn detect_mask_kind(corpus: &mast_store::Corpus, spec_id: &str) -> Option<MaskKind> {
    if corpus.spec_by_id(spec_id).is_some() {
        return Some(MaskKind::Spec);
    }
    if corpus.domain_by_id(spec_id).is_some() {
        return Some(MaskKind::March);
    }
    if corpus.vocab_file_by_id(spec_id).is_some() {
        return Some(MaskKind::Mtypes);
    }
    None
}

/// Dispatch a mask-based GraphQL mutation (`patchSpec` / `patchMarch` /
/// `patchMtypes`) constructed from a `PatchInput`/`MarchPatchInput`/
/// `MtypesPatchInput` mask read from `stdin` (raw JSON object).
///
/// This is the agent-facing write surface for the mask-builder path (P2-T14).
/// The file kind is detected from the corpus and routed to the correct mutation:
/// - `.mspec`  → `patchSpec(selector, mask: PatchInput, dryRun)`
/// - `.march`  → `patchMarch(selector, mask: MarchPatchInput, dryRun)`
/// - `.mtypes` → `patchMtypes(selector, mask: MtypesPatchInput, dryRun)`
///
/// The mask JSON is forwarded verbatim as the `mask` variable. The caller is
/// responsible for shaping a valid mask object. A `base_fingerprint` enables
/// compare-and-swap safety; absent means last-writer-wins.
///
/// Exit codes:
/// - 0: success (dry-run preview printed, or committed fingerprint printed)
/// - 1: mutation failed (baseline mismatch, or executor returned an error)
/// - 2: stdin read / JSON parse error / kind detection failed
#[allow(clippy::too_many_arguments)]
pub fn run_mask_patch(
    root: &str,
    spec_id: &str,
    base_fingerprint: Option<&str>,
    dry_run: bool,
    _confirm: bool,
    _force_no_cas: bool,
    stdin: &mut dyn io::Read,
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
    in_process_exec: &crate::read_transport::InProcessExec,
) -> i32 {
    use crate::read_transport::render_patch_spec_result;

    // 1. Read the mask JSON from stdin.
    let mut buf = String::new();
    if let Err(e) = std::io::Read::read_to_string(stdin, &mut buf) {
        writeln!(stderr, "spec patch: stdin read failed: {}", e).ok();
        return 2;
    }

    let mask: serde_json::Value = match serde_json::from_str(&buf) {
        Ok(v) => v,
        Err(e) => {
            writeln!(stderr, "spec patch: invalid mask JSON: {}", e).ok();
            return 2;
        }
    };

    // 2. Detect the file kind by loading the corpus. This mirrors the
    //    BUGFIX-1 resolution order used by `run_spec_read`.
    let kind = {
        let corpus = match load_corpus_for_cli(root, stderr) {
            Some((c, issues)) => {
                report_load_issues(&issues, stderr);
                c
            }
            None => return 1,
        };
        match detect_mask_kind(&corpus, spec_id) {
            Some(k) => k,
            None => {
                writeln!(stderr, "spec patch: unknown spec {:?}", spec_id).ok();
                return 1;
            }
        }
    };

    // 3. Build the mutation document and response-field name based on kind.
    //    Keep the GQL documents inline (no include_str! companion file needed
    //    for single-field mutation calls). All three mutations share the same
    //    `MutationResult` return type.
    let (mutation_doc, result_field) = match kind {
        MaskKind::Spec => (
            concat!(
                "mutation PatchSpec(",
                "$selector: SpecSelectorInput!, ",
                "$mask: PatchInput!, ",
                "$dryRun: Boolean!",
                ") {\n",
                "  patchSpec(selector: $selector, mask: $mask, dryRun: $dryRun) {\n",
                "    success\n",
                "    message\n",
                "    findings { code severity line col message entry }\n",
                "    formattedPreview\n",
                "    baseFingerprint\n",
                "    baselineMismatch { expected found }\n",
                "    warnings\n",
                "  }\n",
                "}\n",
            ),
            "patchSpec",
        ),
        MaskKind::March => (
            concat!(
                "mutation PatchMarch(",
                "$selector: SpecSelectorInput!, ",
                "$mask: MarchPatchInput!, ",
                "$dryRun: Boolean!",
                ") {\n",
                "  patchMarch(selector: $selector, mask: $mask, dryRun: $dryRun) {\n",
                "    success\n",
                "    message\n",
                "    findings { code severity line col message entry }\n",
                "    formattedPreview\n",
                "    baseFingerprint\n",
                "    baselineMismatch { expected found }\n",
                "    warnings\n",
                "  }\n",
                "}\n",
            ),
            "patchMarch",
        ),
        MaskKind::Mtypes => (
            concat!(
                "mutation PatchMtypes(",
                "$selector: SpecSelectorInput!, ",
                "$mask: MtypesPatchInput!, ",
                "$dryRun: Boolean!",
                ") {\n",
                "  patchMtypes(selector: $selector, mask: $mask, dryRun: $dryRun) {\n",
                "    success\n",
                "    message\n",
                "    findings { code severity line col message entry }\n",
                "    formattedPreview\n",
                "    baseFingerprint\n",
                "    baselineMismatch { expected found }\n",
                "    warnings\n",
                "  }\n",
                "}\n",
            ),
            "patchMtypes",
        ),
    };

    let selector = serde_json::json!({
        "specId": spec_id,
        "baseFingerprint": base_fingerprint,
    });

    let vars = serde_json::json!({
        "selector": selector,
        "mask": mask,
        "dryRun": dry_run,
    });

    // 4. Execute via the in-process executor (fake or real).
    match in_process_exec(mutation_doc, vars, root) {
        Ok(data) => render_patch_spec_result(&data, result_field, "spec patch", stdout, stderr),
        Err(msg) => {
            writeln!(stderr, "spec patch: {}", msg).ok();
            1
        }
    }
}

/// Isolated rule projection: `mast spec read <id> --rule N --format json`.
///
/// Loads the spec from the corpus, extracts the text for rule `R<rule_id>` from
/// the spec's canonical formatted content, and emits:
/// `{"ruleText": "<rule body>", "specFingerprint": "<hex>"}` on stdout.
///
/// The `specFingerprint` is computed from the full spec's formatted content,
/// matching the `spec read --format json` fingerprint so a caller can feed it
/// directly as `--base-fingerprint` on the next `spec patch` call.
///
/// Exit codes:
/// - 0: success, valid JSON on stdout
/// - 1: rule not found, or spec not found
///
/// This wrapper takes no [`StatelessExec`] so its (test-only) call sites are
/// unchanged by Card F5. The single-rule format still routes through the GraphQL
/// `formatRuleText` resolver, but the executor is supplied here: under
/// `cfg(test)` it is the real corpus-free executor
/// (`mast_executor::run_in_process_stateless`, a dev-dependency); in a non-test
/// build it falls back to a stub that errs (the binary uses
/// [`run_spec_read_rule_with_exec`] with the injected executor instead). Mirrors
/// `lint::run_lint_fmt`.
pub fn run_spec_read_rule(
    root: &str,
    spec_id: &str,
    rule_id: u32,
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
) -> i32 {
    #[cfg(test)]
    let stateless: &StatelessExec = &mast_executor::run_in_process_stateless;
    #[cfg(not(test))]
    let stateless: &StatelessExec = &|_q, _v| {
        Err(
            "stateless GraphQL execution is unavailable (run_spec_read_rule called without an injected executor)"
                .to_string(),
        )
    };
    run_spec_read_rule_with_exec(root, spec_id, rule_id, stdout, stderr, stateless)
}

/// Full entry point for `mast spec read <id> --rule N --format json` that
/// accepts the injected corpus-free [`StatelessExec`] used to format the single
/// `Rule R<n>` block through the GraphQL `formatRuleText` resolver (Card F5).
/// The binary dispatch passes the real executor; the public
/// [`run_spec_read_rule`] wrapper injects a `cfg(test)` executor for test call
/// sites. Mirrors `lint::run_lint_fmt_with_root`.
pub fn run_spec_read_rule_with_exec(
    root: &str,
    spec_id: &str,
    rule_id: u32,
    stdout: &mut dyn io::Write,
    stderr: &mut dyn io::Write,
    stateless_exec: &StatelessExec,
) -> i32 {
    use crate::read_transport::render_spec_read_rule_json;

    // Load the corpus and find the spec's formatted content.
    let (corpus, issues) = match load_corpus_for_cli(root, stderr) {
        Some(r) => r,
        None => return 1,
    };
    report_load_issues(&issues, stderr);

    let spec_record = match corpus.spec_by_id(spec_id) {
        Some(s) if !s.formatted.is_empty() => s,
        Some(_) => {
            writeln!(stderr, "spec read: no formatted content for {:?}", spec_id).ok();
            return 1;
        }
        None => {
            writeln!(stderr, "spec read: unknown spec {:?}", spec_id).ok();
            return 1;
        }
    };
    let formatted = spec_record.formatted.clone();

    // Compute the fingerprint from the full spec content (same as spec read --format json).
    let spec_fingerprint = mast_internal_utils::content_fingerprint(formatted.as_bytes());

    // Extract the canonical single-rule text. This replaces the former
    // line-scanning `extract_rule_text` heuristic (HARD-5): the AST formatter is
    // the single source of truth for `Rule R<n>` text shape.
    //
    // Card F5: the formatter is reached through the stateless GraphQL
    // `formatRuleText(text, ruleId, MSPEC)` resolver, which re-parses `formatted`
    // and runs `format_rule(&ast, RuleId)` — byte-identical to the former direct
    // `mast_lang_format::format_rule` call for the same parsed input. The
    // resolver runs corpus-free through the injected [`StatelessExec`]. The local
    // ASCII guard is kept so the non-ascii case still emits its specific
    // diagnostic before the resolver re-parses (the corpus `formatted` is already
    // ASCII-canonical, so this never fires in practice but preserves the
    // contract). A missing rule surfaces as the resolver's `Err`, which maps back
    // to the pre-routing "rule R<n> not found" diagnostic + exit 1.
    if let Err(e) = mast_lang_ast::AsciiBuffer::parse(formatted.clone()) {
        writeln!(
            stderr,
            "spec read: non-ascii content in spec {:?}: {}",
            spec_id, e
        )
        .ok();
        return 1;
    }
    let rule_text = match format_rule_text_via_graphql(stateless_exec, &formatted, rule_id) {
        Ok(t) => t,
        Err(_) => {
            writeln!(
                stderr,
                "spec read: rule R{} not found in spec {:?}",
                rule_id, spec_id
            )
            .ok();
            return 1;
        }
    };

    render_spec_read_rule_json(&rule_text, &spec_fingerprint, stdout, stderr)
}

#[cfg(test)]
mod spec_init_tests {
    use super::run_spec_init;

    fn fresh_dir(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("mast_spec_init_{}_{}", tag, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn creates_mast_toml_and_specs_dir_on_bare_root() {
        let dir = fresh_dir("bare");
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_spec_init(dir.to_str().unwrap(), &mut out, &mut err);
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
        let out_s = String::from_utf8_lossy(&out);
        assert!(
            out_s.contains("created") && out_s.contains("mast.toml"),
            "stdout: {}",
            out_s
        );
        assert!(
            out_s.contains("created") && out_s.contains("specs/"),
            "stdout: {}",
            out_s
        );
        let cfg = std::fs::read_to_string(dir.join("mast.toml")).unwrap();
        assert_eq!(cfg, "specs_dir = \"specs\"\n");
        assert!(dir.join("specs").is_dir());
        // march-typing R8: vocabulary.mtypes scaffolded with seeded
        // EdgeTypes + ComponentTypes blocks and a default-edge-type header,
        // so a fresh project has a local template for both vocabularies.
        let mtypes_path = dir.join("specs").join("vocabulary.mtypes");
        assert!(mtypes_path.exists(), "vocabulary.mtypes should be created");
        let mtypes = std::fs::read_to_string(&mtypes_path).unwrap();
        assert!(
            mtypes.contains("ComponentTypes"),
            "should contain ComponentTypes"
        );
        assert!(mtypes.contains("EdgeTypes"), "should contain EdgeTypes");
        assert!(
            mtypes.contains("default-edge-type: Calls"),
            "should carry a default-edge-type header"
        );
        assert!(
            out_s.contains("vocabulary.mtypes"),
            "should announce vocabulary.mtypes: {}",
            out_s
        );
        // A placeholder `.mastignore` is scaffolded at the root with a
        // commented placeholder block (so the doctor mastignore-present
        // advisory clears).
        let mastignore_path = dir.join(".mastignore");
        assert!(mastignore_path.exists(), ".mastignore should be created");
        let mastignore = std::fs::read_to_string(&mastignore_path).unwrap();
        assert!(
            mastignore.contains(".mastignore") && mastignore.contains("# vendor/"),
            "placeholder .mastignore should carry a commented example: {mastignore}"
        );
        assert!(
            out_s.contains(".mastignore"),
            "should announce .mastignore: {}",
            out_s
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn idempotent_on_already_initialized_root() {
        let dir = fresh_dir("idem");
        let custom = "specs_dir = \"specs\"\n# operator-authored\n";
        std::fs::write(dir.join("mast.toml"), custom).unwrap();
        std::fs::create_dir_all(dir.join("specs")).unwrap();
        // Pre-seed a .mtypes file so init considers everything present.
        std::fs::write(
            dir.join("specs").join("my-vocab.mtypes"),
            "lang: march-types/1\nspec: my-vocab\ntitle: t\nstatus: pending\nversion: 1\n\nEdgeTypes\n\nComponentTypes\n",
        )
        .unwrap();
        // Pre-seed a .mastignore so the root is fully initialized; init also
        // scaffolds this file, so without it init would create it and report
        // a change instead of "already initialized".
        std::fs::write(dir.join(".mastignore"), "# operator-authored\n").unwrap();
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_spec_init(dir.to_str().unwrap(), &mut out, &mut err);
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
        let out_s = String::from_utf8_lossy(&out);
        assert!(out_s.contains("already initialized"), "stdout: {}", out_s);
        // No mutation of pre-existing config.
        let cfg_after = std::fs::read_to_string(dir.join("mast.toml")).unwrap();
        assert_eq!(cfg_after, custom);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn preserves_existing_mast_toml_creates_only_missing_specs_dir() {
        let dir = fresh_dir("partial");
        let custom = "specs_dir = \"custom\"\n";
        std::fs::write(dir.join("mast.toml"), custom).unwrap();
        // specs_dir custom/ deliberately absent.
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_spec_init(dir.to_str().unwrap(), &mut out, &mut err);
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
        let out_s = String::from_utf8_lossy(&out);
        assert!(
            !out_s.contains("mast.toml"),
            "should not announce mast.toml: {}",
            out_s
        );
        assert!(
            out_s.contains("custom"),
            "should announce custom/: {}",
            out_s
        );
        let cfg_after = std::fs::read_to_string(dir.join("mast.toml")).unwrap();
        assert_eq!(cfg_after, custom);
        assert!(dir.join("custom").is_dir());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn scaffolds_vocabulary_mtypes_with_seeded_component_types() {
        let dir = fresh_dir("mtypes");
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_spec_init(dir.to_str().unwrap(), &mut out, &mut err);
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
        let mtypes_path = dir.join("specs").join("vocabulary.mtypes");
        assert!(mtypes_path.exists(), "vocabulary.mtypes should be created");
        let content = std::fs::read_to_string(&mtypes_path).unwrap();
        // The scaffold seeds BOTH vocabularies: a starter EdgeTypes block
        // (Calls/Reads/Handles with transport/direction/description attrs)
        // plus a default-edge-type header, and the ComponentTypes catalog —
        // so the first `edge-type-undeclared` warning has a local template.
        assert!(
            content.contains("ComponentTypes"),
            "should contain ComponentTypes block"
        );
        assert!(
            content.contains("EdgeTypes"),
            "should contain a seeded EdgeTypes block"
        );
        for et in ["edge-type Calls", "edge-type Reads", "edge-type Handles"] {
            assert!(content.contains(et), "should seed {et}");
        }
        assert!(
            content.contains("default-edge-type: Calls"),
            "should declare a default-edge-type header"
        );
        assert!(
            content.contains("transport:") && content.contains("direction:"),
            "seeded edge types should carry transport/direction attributes"
        );
        assert!(
            content.contains("component-type service"),
            "should contain service component type"
        );
        assert!(
            content.contains("component-type repository"),
            "should contain repository component type"
        );
        assert!(
            content.contains("component-type proxy"),
            "should contain proxy component type"
        );
        assert!(
            content.contains("component-type store"),
            "should contain store component type"
        );
        // mast/3: no `lang:` header — kind is inferred from the .mtypes extension.
        assert!(
            !content.contains("lang:"),
            "mast/3 scaffold must omit lang: header"
        );
        assert!(content.starts_with("spec: vocabulary\n"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn skips_mtypes_scaffold_when_mtypes_already_exists() {
        let dir = fresh_dir("mtypes_skip");
        std::fs::write(dir.join("mast.toml"), "specs_dir = \"specs\"\n").unwrap();
        std::fs::create_dir_all(dir.join("specs")).unwrap();
        let existing = "lang: march-types/1\nspec: custom\ntitle: custom\nstatus: pending\nversion: 1\n\nEdgeTypes\n";
        std::fs::write(dir.join("specs").join("custom.mtypes"), existing).unwrap();
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_spec_init(dir.to_str().unwrap(), &mut out, &mut err);
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
        let out_s = String::from_utf8_lossy(&out);
        // Should NOT create vocabulary.mtypes since custom.mtypes exists.
        assert!(
            !out_s.contains("vocabulary.mtypes"),
            "should not scaffold vocabulary.mtypes when .mtypes exists: {}",
            out_s
        );
        assert!(
            !dir.join("specs").join("vocabulary.mtypes").exists(),
            "vocabulary.mtypes should not be created"
        );
        // Existing file untouched.
        let after = std::fs::read_to_string(dir.join("specs").join("custom.mtypes")).unwrap();
        assert_eq!(after, existing);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn second_init_is_idempotent_with_mtypes() {
        let dir = fresh_dir("mtypes_idem");
        // First init — creates everything.
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_spec_init(dir.to_str().unwrap(), &mut out, &mut err);
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));
        let mtypes_path = dir.join("specs").join("vocabulary.mtypes");
        assert!(mtypes_path.exists());
        let content_first = std::fs::read_to_string(&mtypes_path).unwrap();
        // Second init — should say "already initialized" and not touch files.
        let mut out2 = Vec::<u8>::new();
        let mut err2 = Vec::<u8>::new();
        let code2 = run_spec_init(dir.to_str().unwrap(), &mut out2, &mut err2);
        assert_eq!(code2, 0, "stderr: {}", String::from_utf8_lossy(&err2));
        let out2_s = String::from_utf8_lossy(&out2);
        assert!(
            out2_s.contains("already initialized"),
            "second init should be idempotent: {}",
            out2_s
        );
        let content_second = std::fs::read_to_string(&mtypes_path).unwrap();
        assert_eq!(
            content_first, content_second,
            "mtypes file should not change"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// march-typing R8 `canonical_scaffold`: a freshly-initialized repo must
    /// pass the format-check phase of `mast lint ci`. Before the fix, the
    /// scaffolded `vocabulary.mtypes` carried an empty `EdgeTypes` block the
    /// formatter elides, so `lint fmt --check` flagged it (exit 2) and the
    /// fresh repo failed its own CI gate.
    #[test]
    fn fresh_init_scaffold_passes_fmt_check() {
        let dir = fresh_dir("fmt_check");
        let root = dir.to_str().unwrap();
        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        assert_eq!(run_spec_init(root, &mut out, &mut err), 0);

        let mtypes_path = dir.join("specs").join("vocabulary.mtypes");
        let paths = vec![mtypes_path.to_string_lossy().into_owned()];
        let mut o2 = Vec::<u8>::new();
        let mut e2 = Vec::<u8>::new();
        // run_lint_fmt(paths, write, check, diff, stdout, out, err)
        let code = crate::lint::run_lint_fmt(&paths, false, true, false, false, &mut o2, &mut e2);
        assert_eq!(
            code,
            0,
            "fresh `spec init` scaffold must be canonical; fmt-check stderr:\n{}\nstdout:\n{}",
            String::from_utf8_lossy(&e2),
            String::from_utf8_lossy(&o2),
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod f5_stateless_routing_tests {
    //! Card F5: `spec init` scaffold canonicalization and `spec read <id> R<n>`
    //! single-rule formatting MUST route through the corpus-free GraphQL
    //! `formatText` / `formatRuleText` resolvers via the injected
    //! [`crate::read_transport::StatelessExec`] seam — not a direct
    //! `mast_lang_format::` call. These tests record every query the handler
    //! sends to a fake `StatelessExec` and assert the routing, so a future
    //! regression to a direct engine-formatter call (which would NOT touch the
    //! seam) fails here. (`grep mast_lang_format:: cli/src/spec.rs` is empty
    //! after F5; this test is the behavioral counterpart of that structural
    //! check.)

    use super::{run_spec_init_with_exec, run_spec_read_rule_with_exec};
    use crate::read_transport::StatelessExec;
    use std::cell::RefCell;

    /// A fake stateless executor that records the GraphQL query strings it is
    /// handed, then delegates to the real corpus-free executor so the produced
    /// bytes stay byte-identical to production (`mast-executor` is a
    /// dev-dependency, available under `cfg(test)`).
    fn recording_exec<'a>(
        log: &'a RefCell<Vec<String>>,
    ) -> impl Fn(&str, serde_json::Value) -> Result<serde_json::Value, String> + 'a {
        move |query: &str, vars: serde_json::Value| {
            log.borrow_mut().push(query.to_string());
            mast_executor::run_in_process_stateless(query, vars)
        }
    }

    fn fresh_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mast_spec_f5_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// `spec init` scaffolding the `.mtypes` vocabulary must call the stateless
    /// seam with a `formatText` query (no corpus / no mast.toml required), and
    /// the scaffold it writes must be byte-identical to the production wrapper's
    /// output (which routes through the same resolver under `cfg(test)`).
    #[test]
    fn spec_init_scaffold_routes_through_format_text() {
        let dir = fresh_dir("init");
        let root = dir.to_str().unwrap();
        let log = RefCell::new(Vec::<String>::new());
        let exec = recording_exec(&log);
        let exec_ref: &StatelessExec = &exec;

        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_spec_init_with_exec(root, &mut out, &mut err, exec_ref);
        assert_eq!(code, 0, "stderr: {}", String::from_utf8_lossy(&err));

        // The seam was hit, and with the formatText query specifically.
        let queries = log.borrow();
        assert!(
            queries.iter().any(|q| q.contains("formatText")),
            "spec init must route the scaffold through the stateless `formatText` resolver; \
             recorded queries: {:?}",
            *queries
        );

        // Byte-parity: the file written via the seam matches the production
        // wrapper's output (also seam-routed under cfg(test)).
        let scaffold_via_seam = std::fs::read(dir.join("specs").join("vocabulary.mtypes")).unwrap();
        let dir2 = fresh_dir("init_wrapper");
        let mut o2 = Vec::<u8>::new();
        let mut e2 = Vec::<u8>::new();
        assert_eq!(
            super::run_spec_init(dir2.to_str().unwrap(), &mut o2, &mut e2),
            0
        );
        let scaffold_via_wrapper =
            std::fs::read(dir2.join("specs").join("vocabulary.mtypes")).unwrap();
        assert_eq!(
            scaffold_via_seam, scaffold_via_wrapper,
            "scaffold bytes must be identical regardless of which seam injects the executor"
        );

        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    /// `spec read <id> R<n>` must format the single rule through the stateless
    /// seam with a `formatRuleText` query. We stage a project with a one-rule
    /// spec via `spec init` + a direct file write, load it, and assert the seam
    /// is hit with the rule-format query and exits 0 with the rule body.
    #[test]
    fn spec_read_rule_routes_through_format_rule_text() {
        let dir = fresh_dir("readrule");
        let root = dir.to_str().unwrap();

        // Initialize the project (uses the cfg(test) seam internally).
        {
            let mut o = Vec::<u8>::new();
            let mut e = Vec::<u8>::new();
            assert_eq!(super::run_spec_init(root, &mut o, &mut e), 0);
        }
        // Write a minimal one-rule spec directly so the corpus has formatted
        // content with a `Rule R1`.
        let spec_src = "\
lang: mast/2
spec: my-spec
title: My spec
status: active
version: 1

Rule R1
  Given a request
  Then the system responds correctly
";
        std::fs::write(dir.join("specs").join("my-spec.mspec"), spec_src).unwrap();

        let log = RefCell::new(Vec::<String>::new());
        let exec = recording_exec(&log);
        let exec_ref: &StatelessExec = &exec;

        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_spec_read_rule_with_exec(root, "my-spec", 1, &mut out, &mut err, exec_ref);
        assert_eq!(
            code,
            0,
            "spec read R1 should exit 0; stderr: {}",
            String::from_utf8_lossy(&err)
        );

        let queries = log.borrow();
        assert!(
            queries.iter().any(|q| q.contains("formatRuleText")),
            "spec read R<n> must route through the stateless `formatRuleText` resolver; \
             recorded queries: {:?}",
            *queries
        );

        let stdout = String::from_utf8_lossy(&out);
        let parsed: serde_json::Value =
            serde_json::from_str(&stdout).expect("output must be valid JSON");
        let rule_text = parsed
            .get("ruleText")
            .and_then(|v| v.as_str())
            .expect("ruleText field must be present");
        assert!(
            rule_text.contains("R1") && rule_text.contains("responds correctly"),
            "ruleText must carry the R1 body; got: {rule_text}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A missing rule on the seam-routed path must preserve the pre-routing
    /// "rule R<n> not found" diagnostic and exit 1 (byte/exit parity).
    #[test]
    fn spec_read_rule_missing_via_seam_exits_one() {
        let dir = fresh_dir("readrule_missing");
        let root = dir.to_str().unwrap();
        {
            let mut o = Vec::<u8>::new();
            let mut e = Vec::<u8>::new();
            assert_eq!(super::run_spec_init(root, &mut o, &mut e), 0);
        }
        let spec_src = "\
lang: mast/2
spec: my-spec
title: My spec
status: active
version: 1

Rule R1
  Given a request
  Then the system responds correctly
";
        std::fs::write(dir.join("specs").join("my-spec.mspec"), spec_src).unwrap();

        let log = RefCell::new(Vec::<String>::new());
        let exec = recording_exec(&log);
        let exec_ref: &StatelessExec = &exec;

        let mut out = Vec::<u8>::new();
        let mut err = Vec::<u8>::new();
        let code = run_spec_read_rule_with_exec(root, "my-spec", 99, &mut out, &mut err, exec_ref);
        assert_eq!(code, 1, "missing rule must exit 1");
        let stderr = String::from_utf8_lossy(&err);
        assert!(
            stderr.contains("R99") && stderr.contains("not found"),
            "stderr must carry the pre-routing 'rule R<n> not found' diagnostic; got: {stderr}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
