#![forbid(unsafe_code)]
pub mod cite;
mod gov_constitution_validators;
pub(crate) mod gov_verify;
use aho_corasick::{AhoCorasick, MatchKind};
use mast_lang_ast::{
    AsciiBuffer, Ast, BlockKind, ConstraintItem, DefineEntry, Direction, EdgeProof, FileKind,
    Lifecycle, MarchFile, MtypesFile, Normative, RuleId, RuleSegment, SpecFile, SpecKind, UsesKind,
    VALIDATOR_ORDER,
};
use mast_lint_schema as schema;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::OnceLock;

pub use mast_lint_export::{
    Arch, Barrier, CrossLayerLink, CrossLayerTargetKind, DiagnosticText, Example, FindingCode,
    FindingScope, Fix, Hint, ImportRequest, LinkError, Linked, Overrides, Parsed, Pos, Range,
    ResolvedSymbol, Result, SchemaCode, Severity, Spec, SpecGraph, SpecId, UnknownSchemaCode,
    Vocab, NAMED_CODES,
};

// ── per-file linter ────────────────────────────────────────────────────────────

/// Per-file linter using the built-in core schema. Mirrors Go's lint.Lint.
pub fn lint(spec: &SpecFile) -> Vec<Result> {
    lint_with_schema(spec, &schema::core_schema())
}

/// Kind-dispatched per-file linter for any `Ast` variant.
///
/// Dispatches to the appropriate per-kind validators:
/// - `Ast::Mspec(sf)` → `lint(sf)` (full `.mspec` validator pipeline)
/// - `Ast::March(mf)` → per-file `.march` validators (required fields, spec/filename
///   coherence, roots trailing-slash, enforces syntax, edge-debt)
/// - `Ast::MarchTypes(mt)` → per-file `.mtypes` validators (required fields only)
///
/// This is the entry point used by `pipeline_tail` so the write pipeline is
/// kind-generic (`lint-kind-dispatch` $lint_entry).  The `file` field on
/// returned findings is left empty; callers that know the path should fill it.
pub fn lint_ast(ast: &Ast) -> Vec<Result> {
    lint_ast_with_schema(ast, &schema::core_schema())
}

/// Kind-dispatched per-file linter with a caller-supplied schema.
///
/// Same dispatch as [`lint_ast`] but allows tests and callers with a
/// custom schema to avoid re-loading the core schema.
pub fn lint_ast_with_schema(ast: &Ast, s: &schema::Schema) -> Vec<Result> {
    match ast {
        Ast::Mspec(sf) => lint_with_schema(sf, s),
        Ast::March(mf) => {
            let mut results = Vec::new();
            // Required core header fields (spec, lang, title, status, version).
            results.extend(check_march_required_core_fields(&mf.header_fields, s, ""));
            // spec: value must equal the file basename (R20 `spec_value_is_domain_id`).
            // With no path context we skip this check; callers that know the path
            // can call check_march_spec_id_matches_filename directly.
            // roots: trailing-slash (gov-domain-enforcement R5).
            for finding in check_march_roots_trailing_slash(&mf.header_fields) {
                results.push(finding);
            }
            // enforces: bracket syntax (gov-domain-enforcement R6).
            for finding in check_march_enforces_syntax(&mf.header_fields) {
                results.push(finding);
            }
            // Edge-debt annotation vocabulary (mast/3 PR13).
            for finding in check_march_edge_debt(&mf.edges) {
                results.push(finding);
            }
            results
        }
        Ast::MarchTypes(mt) => {
            // Required core header fields only; no filename-bound coherence check.
            check_march_required_core_fields(&mt.header_fields, s, "")
        }
    }
}

// ── Validator trait + registry (M11 / synthesis-notes.md §6.1 Move 6) ──────
//
// **Why this exists.** `lint_with_schema` previously had 18 hardcoded
// `check_*` calls, each prefixed with `results.extend(...)`. Order was
// enforced by reading top-to-bottom and the type system had no opinion: a
// freshly added 19th validator that forgot the `extend` line would compile
// silently and emit nothing on the wire. Per §6.1 Move 6, the registry
// collapses 18 `extend` lines to a single `iter().flat_map(...).collect()`
// and makes "validator added but not invoked" structurally impossible.
//
// **Trait shape.** `fn run(&self, spec, schema)` is uniform across all 18
// validators even though only `CheckHeaderFields` actually consults the
// schema. The 17 schema-blind validators ignore the parameter — uniformity
// is the point of the trait. Without it, each validator would need its own
// signature and the registry would degenerate back into a sequence of
// hand-rolled calls. `Send + Sync` enables the `&'static dyn Validator`
// references in `CORE_VALIDATORS` to live in static storage and be shared
// across threads (today the workspace is single-threaded, but the bound is
// trivial to add now and avoids a future API break if/when this changes).
//
// **`&[&dyn Validator]` storage.** Each validator is a zero-sized unit
// struct, so `&CheckHeaderFields` is a free `'static` reference — no heap
// allocation. `&[Box<dyn Validator>]` would force a heap-allocated
// `Vec<Box<...>>` initializer (which `static` cannot hold) and incur an
// allocation per registry build. The slice-of-trait-object-refs shape
// keeps the registry constant-time, zero-allocation, and inspectable.
//
// **Order is load-bearing.** Wire output is sorted by `lint_check`
// downstream, but the per-file `lint_with_schema` return order is observed
// directly by tests and by some byte-parity oracle paths. `CORE_VALIDATORS`
// preserves the legacy 18-call order verbatim — adding a 19th validator
// must be appended (not inserted) unless explicitly intended as a
// reordering.

/// A per-file lint validator. Each implementation runs over a parsed
/// SpecFile + the active Schema and returns its findings.
///
/// Validators are registered in [`CORE_VALIDATORS`]. Adding a 19th
/// validator is: (a) define a unit struct, (b) impl Validator, (c) append
/// to CORE_VALIDATORS. The compiler ensures the dispatch wires up;
/// forgetting `results.extend(...)` becomes structurally impossible.
pub trait Validator: Send + Sync {
    /// Run the validator against a single parsed spec.
    fn run(&self, spec: &SpecFile, schema: &schema::Schema) -> Vec<Result>;
    /// A stable identifier for tooling / per-validator skip flags.
    fn name(&self) -> &'static str;
}

struct CheckHeaderFields;
struct CheckNonEmptyBlocks;
struct CheckBoundaryDirections;
struct CheckDuplicateDefines;
struct CheckWeaselWords;
struct CheckProseWidth;
struct CheckOpenMarkers;
struct CheckCompleteness;
struct CheckPlaceholders;
struct CheckRationaleKeys;
struct CheckNewSpecOpenMarkers;
struct CheckRuleStatus;
struct CheckSymbolTable;
struct CheckDefineNoFileRefs;
struct CheckExportsValid;
struct CheckRuleIds;
struct CheckInvariantIds;
struct CheckInvariantPlaceholders;
struct CheckExtendsConstraints;
struct CheckReservedConstraintPrefixes;
struct CheckCiteFindings;
struct CheckSpecFileNotAllowed;
struct CheckWhenSuggestion;
struct CheckSuccessOracleShape;
struct CheckNormativeStyleMismatch;
struct CheckGraduationReady;
struct CheckStaleDesignHeader;
struct CheckDesignPlanSuffix;
struct CheckComplianceBlock;

impl Validator for CheckHeaderFields {
    fn run(&self, spec: &SpecFile, schema: &schema::Schema) -> Vec<Result> {
        check_header_fields(spec, schema)
    }
    fn name(&self) -> &'static str {
        "header-fields"
    }
}

impl Validator for CheckNonEmptyBlocks {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_non_empty_blocks(spec)
    }
    fn name(&self) -> &'static str {
        "non-empty-blocks"
    }
}

impl Validator for CheckBoundaryDirections {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_boundary_directions(spec)
    }
    fn name(&self) -> &'static str {
        "boundary-directions"
    }
}

impl Validator for CheckDuplicateDefines {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_duplicate_defines(spec)
    }
    fn name(&self) -> &'static str {
        "duplicate-defines"
    }
}

impl Validator for CheckWeaselWords {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_weasel_words(spec)
    }
    fn name(&self) -> &'static str {
        "weasel-words"
    }
}

impl Validator for CheckProseWidth {
    fn run(&self, spec: &SpecFile, schema: &schema::Schema) -> Vec<Result> {
        check_prose_width(spec, schema.effective_line_width())
    }
    fn name(&self) -> &'static str {
        "prose-width"
    }
}

impl Validator for CheckOpenMarkers {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_open_markers(spec)
    }
    fn name(&self) -> &'static str {
        "open-markers"
    }
}

impl Validator for CheckCompleteness {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_completeness(spec)
    }
    fn name(&self) -> &'static str {
        "completeness"
    }
}

impl Validator for CheckPlaceholders {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_placeholders(spec)
    }
    fn name(&self) -> &'static str {
        "placeholders"
    }
}

impl Validator for CheckRationaleKeys {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_rationale_keys(spec)
    }
    fn name(&self) -> &'static str {
        "rationale-keys"
    }
}

impl Validator for CheckNewSpecOpenMarkers {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_new_spec_open_markers(spec)
    }
    fn name(&self) -> &'static str {
        "new-spec-open-markers"
    }
}

impl Validator for CheckRuleStatus {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_rule_status(spec)
    }
    fn name(&self) -> &'static str {
        "rule-status"
    }
}

impl Validator for CheckSymbolTable {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_symbol_table(spec)
    }
    fn name(&self) -> &'static str {
        "symbol-table"
    }
}

impl Validator for CheckDefineNoFileRefs {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_define_no_file_refs(spec)
    }
    fn name(&self) -> &'static str {
        "define-no-file-refs"
    }
}

impl Validator for CheckExportsValid {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_exports_valid(spec)
    }
    fn name(&self) -> &'static str {
        "exports-valid"
    }
}

impl Validator for CheckRuleIds {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_rule_ids(spec)
    }
    fn name(&self) -> &'static str {
        "rule-ids"
    }
}

impl Validator for CheckInvariantIds {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_invariant_ids(spec)
    }
    fn name(&self) -> &'static str {
        "invariant-ids"
    }
}

impl Validator for CheckInvariantPlaceholders {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_invariant_placeholders(spec)
    }
    fn name(&self) -> &'static str {
        "invariant-placeholders"
    }
}

impl Validator for CheckExtendsConstraints {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_extends_constraints(spec)
    }
    fn name(&self) -> &'static str {
        "extends-constraints"
    }
}

impl Validator for CheckReservedConstraintPrefixes {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_reserved_constraint_prefixes(spec)
    }
    fn name(&self) -> &'static str {
        "reserved-constraint-prefixes"
    }
}

impl Validator for CheckCiteFindings {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_cite_findings(spec)
    }
    fn name(&self) -> &'static str {
        "cite-findings"
    }
}

impl Validator for CheckSpecFileNotAllowed {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_spec_file_not_allowed(spec)
    }
    fn name(&self) -> &'static str {
        "spec-file-not-allowed"
    }
}

impl Validator for CheckWhenSuggestion {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_when_suggestion(spec)
    }
    fn name(&self) -> &'static str {
        "when-suggestion"
    }
}

impl Validator for CheckSuccessOracleShape {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_success_oracle_shape(spec)
    }
    fn name(&self) -> &'static str {
        "success-oracle-shape"
    }
}

impl Validator for CheckNormativeStyleMismatch {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_normative_style_mismatch(spec)
    }
    fn name(&self) -> &'static str {
        "normative-style-mismatch"
    }
}

impl Validator for CheckGraduationReady {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_graduation_ready(spec)
    }
    fn name(&self) -> &'static str {
        "graduation-ready"
    }
}

impl Validator for CheckStaleDesignHeader {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_stale_design_header(spec)
    }
    fn name(&self) -> &'static str {
        "stale-design-header"
    }
}

impl Validator for CheckDesignPlanSuffix {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_design_plan_suffix(spec)
    }
    fn name(&self) -> &'static str {
        "design-plan-suffix"
    }
}

impl Validator for CheckComplianceBlock {
    fn run(&self, spec: &SpecFile, _schema: &schema::Schema) -> Vec<Result> {
        check_compliance_block(spec)
    }
    fn name(&self) -> &'static str {
        "compliance-block"
    }
}

pub static CORE_VALIDATORS: &[&dyn Validator] = &[
    &CheckHeaderFields,
    &CheckNonEmptyBlocks,
    &CheckBoundaryDirections,
    &CheckDuplicateDefines,
    &CheckWeaselWords,
    &CheckOpenMarkers,
    &CheckCompleteness,
    &CheckPlaceholders,
    &CheckRationaleKeys,
    &CheckNewSpecOpenMarkers,
    &CheckRuleStatus,
    &CheckSymbolTable,
    &CheckDefineNoFileRefs,
    &CheckExportsValid,
    &CheckRuleIds,
    &CheckInvariantPlaceholders,
    &CheckExtendsConstraints,
    &CheckReservedConstraintPrefixes,
    &CheckCiteFindings,
    &CheckSpecFileNotAllowed,
    &CheckWhenSuggestion,
    &CheckSuccessOracleShape,
    &CheckNormativeStyleMismatch,
    &CheckGraduationReady,
    &CheckStaleDesignHeader,
    &CheckDesignPlanSuffix,
    &CheckInvariantIds,
    &CheckComplianceBlock,
    &CheckProseWidth,
];

// ── Kind-indexed validator dispatch (`lint-kind-dispatch` R5–R9) ────────────
//
// `kind_dispatch` maps each `SpecKind` variant to a static slice of
// kind-specific validators. The match is exhaustive with NO wildcard arm per
// R5 / invariant.exhaustive_match — adding a new variant without a match arm
// produces compiler error E0004.
//
// Named per-kind constants follow R8:
//   FEATURE_VALIDATORS       — kind: feature (or Unset via effective())
//   CONSTITUTION_VALIDATORS  — kind: constitution
//   WORKFLOW_VALIDATORS      — kind: workflow
//   COMPONENT_VALIDATORS     — kind: component
//
// All four slices are empty for this Phase 0 foundation; they are populated
// incrementally as kind-specific validators are specified and implemented per
// R17/R18. `Unknown` always maps to an empty slice per R8 / R4.
//
// Two-phase composition (R9):
//   Phase 1: CORE_VALIDATORS (universal, every spec regardless of kind).
//   Phase 2: kind_dispatch(effective kind) — kind-specific validators.
// Both phases run in a single `lint_with_schema` call with no intermediate I/O.

/// Per-kind static validator slice for `Feature` (and `Unset` via `effective()`).
/// Currently empty — populated when the first feature-specific validator is
/// specified per `lint-kind-dispatch` R18.
pub static FEATURE_VALIDATORS: &[&dyn Validator] = &[];

/// Per-kind static validator slice for `Constitution`.
pub static CONSTITUTION_VALIDATORS: &[&dyn Validator] = &[
    &gov_constitution_validators::TierCountValidator,
    &gov_constitution_validators::TierSyntaxValidator,
    &gov_constitution_validators::TierMonotonicityValidator,
];

/// Per-kind static validator slice for `Workflow`.
pub static WORKFLOW_VALIDATORS: &[&dyn Validator] = &[];

/// Per-kind static validator slice for `Component`.
pub static COMPONENT_VALIDATORS: &[&dyn Validator] = &[];

/// Maps a `SpecKind` to its per-kind static validator slice via an exhaustive
/// match. No wildcard arm — adding a new `SpecKind` variant without updating
/// this match is compile error E0004 per `lint-kind-dispatch` invariant.exhaustive_match.
///
/// `Unknown` maps to an empty slice (R4 / R8 `unknown_empty`): no kind-specific
/// validators run on specs with unrecognized kind values.
///
/// Also known as `validators_for_kind` per `lint-kind-dispatch` $validators_for_kind target.
pub fn kind_dispatch(kind: &SpecKind) -> &'static [&'static dyn Validator] {
    match kind {
        SpecKind::Feature => FEATURE_VALIDATORS,
        SpecKind::Constitution => CONSTITUTION_VALIDATORS,
        SpecKind::Workflow => WORKFLOW_VALIDATORS,
        SpecKind::Component => COMPONENT_VALIDATORS,
        SpecKind::Unset => {
            // `effective()` resolves Unset → Feature before dispatch in
            // `lint_with_schema`; this arm exists for direct callers that
            // pass an unresolved Unset value. Return the Feature slice to
            // preserve backward compatibility (invariant.backward_compatible).
            FEATURE_VALIDATORS
        }
        SpecKind::Unknown(_) => &[],
    }
}

/// Per-file linter with a caller-supplied schema.
///
/// Two-phase composition (`lint-kind-dispatch` R9 / `two_phase_composition`):
///   Phase 1: runs all validators in [`CORE_VALIDATORS`] (universal).
///   Phase 2: resolves the spec's `kind:` header via [`SpecKind::from_spec`],
///             normalizes via [`SpecKind::effective`], dispatches to the
///             per-kind slice via [`kind_dispatch`], and appends those results.
///
/// Callers do NOT need to pass a kind argument — resolution is internal per
/// `lint-kind-dispatch` R10 (`backward_compatible`).
pub fn lint_with_schema(spec: &SpecFile, s: &schema::Schema) -> Vec<Result> {
    // Phase 1: universal validators.
    let mut out: Vec<Result> = CORE_VALIDATORS
        .iter()
        .flat_map(|v| v.run(spec, s))
        .collect();
    // Phase 2: kind-specific validators.
    let kind = SpecKind::from_spec(&spec.header_fields).effective();
    let kind_validators = kind_dispatch(&kind);
    for v in kind_validators {
        out.extend(v.run(spec, s));
    }
    out
}

// ── per-extension lang validator (lang-march Task 3.4) ────────────────────
//
// Closed mapping from file extension to the required `lang:` header value.
// The schema-level enum (`mast_lint_schema::core_schema`) admits all three
// values syntactically; this per-extension check is the stricter constraint
// that `.mspec`+`mast/2`, `.march`+`march/1`, `.mtypes`+`march-types/1` are
// the only legal pairings. Files whose extension is unrecognized are not
// flagged — discovery skips them upstream.
//
// Lives outside the [`CORE_VALIDATORS`] registry because the `Validator`
// trait signature takes only `(&SpecFile, &Schema)` and adding a third
// parameter to the trait would churn 20 unrelated validators. Callers that
// know the file path use [`lint_with_schema_for_path`] which composes
// `lint_with_schema` with [`check_lang_extension_match`].
fn expected_lang_for_extension(path: &str) -> Option<&'static str> {
    let p = std::path::Path::new(path);
    let ext = p.extension().and_then(|e| e.to_str())?;
    match ext {
        "mspec" => Some("mast/2"),
        "march" => Some("march/1"),
        "mtypes" => Some("march-types/1"),
        _ => None,
    }
}

/// Per-extension `lang:` validator: emits a [`FindingCode::LangExtensionMismatch`]
/// error when the file's extension and `lang:` header value disagree per
/// `lang-march` Task 3.4. Returns an empty vector when:
///   * the extension is unrecognized (discovery would have skipped the file),
///   * the `lang:` header is missing (the schema check emits
///     [`FindingCode::MissingRequiredField`] separately),
///   * the pairing is correct.
pub fn check_lang_extension_match(spec: &SpecFile, path: &str) -> Vec<Result> {
    let Some(expected) = expected_lang_for_extension(path) else {
        return Vec::new();
    };
    if spec.lang.is_empty() {
        // `check_header_fields` already surfaces missing `lang`; avoid a
        // duplicate error pointing at the same root cause.
        return Vec::new();
    }
    if spec.lang == expected {
        return Vec::new();
    }
    // Locate the `lang` header field's position for accurate line reporting.
    // Fall back to line 0 when the header_fields vec doesn't carry it (shouldn't
    // happen given the non-empty `spec.lang` check above, but defensive).
    let pos = spec
        .header_fields
        .iter()
        .find(|hf| hf.key == "lang")
        .map(|hf| hf.pos.clone())
        .unwrap_or_default();
    vec![error_at_range(
        FindingCode::LangExtensionMismatch,
        Range::point(pos),
        format!(
            "lang value {:?} does not match file extension; expected {:?}",
            spec.lang, expected
        ),
    )]
}

/// Path-aware per-file lint entry: runs every validator in [`CORE_VALIDATORS`]
/// AND the per-extension lang check ([`check_lang_extension_match`]). Used by
/// the single-parse `load_from_config` pipeline where the file path is known;
/// tests that construct `SpecFile` values in-memory without a path may keep
/// calling [`lint`] / [`lint_with_schema`] directly.
pub fn lint_with_schema_for_path(spec: &SpecFile, path: &str, s: &schema::Schema) -> Vec<Result> {
    let mut out = lint_with_schema(spec, s);
    out.extend(check_lang_extension_match(spec, path));
    out
}

// ── Governance validators (gov-domain-enforcement / gov-compliance) ────────────
//
// These validators are public because they are tested directly in the
// integration test suite. They are also called from `load_from_config` via
// the per-arch lint pipeline for `.march` files.

/// `gov-domain-enforcement` R5 `roots_trailing_slash` validator.
///
/// Checks all `roots:` header fields in a `.march` file and emits an error
/// for each value that does not end with a trailing `/`. The validator operates
/// over raw `HeaderField` slices so it can be unit-tested without staging files.
pub fn check_march_roots_trailing_slash(fields: &[mast_lang_ast::HeaderField]) -> Vec<Result> {
    let mut results = Vec::new();
    for hf in fields {
        if hf.key != "roots" {
            continue;
        }
        let value = hf.value.trim();
        if !value.ends_with('/') {
            results.push(error_at_range(
                FindingCode::RootsTrailingSlash,
                mast_lang_ast::Range::point(hf.pos.clone()),
                format!(
                    "roots value {:?} must end with a trailing slash; e.g. {:?}",
                    value,
                    format!("{value}/")
                ),
            ));
        }
    }
    results
}

/// `gov-domain-enforcement` R6 / R7 `enforces_syntax` validator.
///
/// Checks all `enforces:` header fields in a `.march` file. Each value must
/// match the form `<spec-id>[<tier>]` with:
/// - a non-empty spec identifier before `[`,
/// - no whitespace between the spec ID and `[`,
/// - a non-empty tier name inside the brackets,
/// - a closing `]`.
///
/// The validator operates over raw `HeaderField` slices so it can be
/// unit-tested without staging files.
pub fn check_march_enforces_syntax(fields: &[mast_lang_ast::HeaderField]) -> Vec<Result> {
    let mut results = Vec::new();
    for hf in fields {
        if hf.key != "enforces" {
            continue;
        }
        let value = hf.value.trim();
        // Reject if value starts with `[` (no spec-id before the bracket).
        if value.starts_with('[') {
            results.push(error_at_range(
                FindingCode::EnforcesTargetValid,
                mast_lang_ast::Range::point(hf.pos.clone()),
                format!(
                    "enforces value {:?} is missing a spec identifier before `[`; expected `<id>[<tier>]`",
                    value
                ),
            ));
            continue;
        }
        // Find the position of `[`.
        let Some(lb_pos) = value.find('[') else {
            // No `[` at all.
            results.push(error_at_range(
                FindingCode::EnforcesTargetValid,
                mast_lang_ast::Range::point(hf.pos.clone()),
                format!(
                    "enforces value {:?} must use bracket syntax `<id>[<tier>]`; missing `[`",
                    value
                ),
            ));
            continue;
        };
        let before_bracket = &value[..lb_pos];
        // Reject whitespace immediately before `[`.
        if before_bracket.ends_with(|c: char| c.is_ascii_whitespace()) {
            results.push(error_at_range(
                FindingCode::EnforcesTargetValid,
                mast_lang_ast::Range::point(hf.pos.clone()),
                format!(
                    "enforces value {:?} must not have whitespace between the spec identifier and `[`",
                    value
                ),
            ));
            continue;
        }
        // Find closing `]`.
        let Some(rb_pos) = value.find(']') else {
            results.push(error_at_range(
                FindingCode::EnforcesTargetValid,
                mast_lang_ast::Range::point(hf.pos.clone()),
                format!(
                    "enforces value {:?} is missing closing `]` in bracket syntax",
                    value
                ),
            ));
            continue;
        };
        // Extract tier name.
        let tier = &value[lb_pos + 1..rb_pos];
        if tier.trim().is_empty() {
            results.push(error_at_range(
                FindingCode::EnforcesTargetValid,
                mast_lang_ast::Range::point(hf.pos.clone()),
                format!(
                    "enforces value {:?} has an empty tier name inside `[...]`; tier name is required",
                    value
                ),
            ));
        }
    }
    results
}

/// mast/3 PR6b `compliance_block` per-file validator (`gov-compliance` R1, R13).
///
/// Validates the new indented `Compliance <constitution>` blocks on a
/// `.mspec` file (`SpecFile.compliance`). DISTINCT from the legacy mast/2
/// top-level `certify-<C>:` / `pending-<C>:` / `waive-<C>:` header fields,
/// which are validated by [`check_compliance_waive_justification`] and the
/// governance linker; both forms are accepted during the migration.
///
/// Per-file checks (no cross-spec resolution — that is the linker's job):
/// - The block's `constitution` identifier is non-empty
///   ([`FindingCode::ComplianceConstitutionMissing`]).
/// - A `MarchEnforcement` block (one carrying an `enforces:` entry) names a
///   non-empty tier ([`FindingCode::ComplianceTierMissing`]).
///
/// The `certified` / `pending` / `waived` rule IDs in BOTH the
/// `MspecCertification` and `MarchEnforcement` forms reference the
/// *constitution's* rules, NOT this spec's own `Rule R<n>` declarations. A
/// per-file validator cannot see the constitution, so rule existence (and
/// tier membership) is validated cross-spec by the linker
/// (`compliance_binding_check`) and intentionally NOT checked here. The spec's
/// own rule count is irrelevant to a compliance block.
pub fn check_compliance_block(spec: &SpecFile) -> Vec<Result> {
    use mast_lang_ast::ComplianceAttr;
    let mut results = Vec::new();

    for block in &spec.compliance {
        let range = mast_lang_ast::Range::point(block.pos.clone());
        if block.constitution.trim().is_empty() {
            results.push(error_at_range(
                FindingCode::ComplianceConstitutionMissing,
                range.clone(),
                "Compliance block is missing a constitution identifier after the \
                 `Compliance` keyword"
                    .to_string(),
            ));
        }
        match &block.attr {
            // `MspecCertification` rule IDs reference the constitution's rules
            // (cross-spec); existence/tier membership is validated by the linker
            // (compliance_binding_check), not here. Nothing per-file to check
            // beyond the constitution-name guard above.
            ComplianceAttr::MspecCertification(..) => {}
            ComplianceAttr::MarchEnforcement { tier, .. } => {
                if tier.trim().is_empty() {
                    results.push(error_at_range(
                        FindingCode::ComplianceTierMissing,
                        range.clone(),
                        format!(
                            "Compliance block for {:?} carries an `enforces:` entry but names an \
                             empty tier",
                            block.constitution
                        ),
                    ));
                }
                // MarchEnforcement rule IDs reference the constitution's rules
                // (cross-spec); existence is validated by the linker
                // (compliance_binding_check), not here.
            }
        }
    }
    results
}

/// mast/3 PR13 `edge_debt` per-file validator.
///
/// Validates the `!<type>[(status)]` edge-debt annotations on each `.march`
/// edge. The parser stays permissive (out-of-vocab tokens land in
/// `DebtType::Unknown` / `DebtStatus::Unknown`); this validator is where the
/// closed vocabulary is enforced. Two error conditions per the migration
/// plan ([F12]):
///
/// - A debt type word outside the closed five (`bypass`, `dep-inversion`,
///   `dup-path`, `overreach`, `debt`), or a status outside
///   `{ack, pending, resolved}`, emits [`FindingCode::EdgeDebtUnknownType`].
/// - A `!debt` annotation (the generic catch-all) on an edge with no
///   `reason:` continuation emits [`FindingCode::EdgeDebtNeedsReason`]. The
///   four specific types may omit the reason.
///
/// Operates over a raw `EdgeDecl` slice so it can be unit-tested without
/// staging files.
pub fn check_march_edge_debt(edges: &[mast_lang_ast::EdgeDecl]) -> Vec<Result> {
    use mast_lang_ast::{DebtStatus, DebtType};
    let mut results = Vec::new();
    for edge in edges {
        let has_reason = edge
            .reason
            .as_deref()
            .map(str::trim)
            .is_some_and(|r| !r.is_empty());
        for d in &edge.debt {
            // Out-of-vocab type word.
            if let DebtType::Unknown(word) = &d.kind {
                results.push(error_at_range(
                    FindingCode::EdgeDebtUnknownType,
                    mast_lang_ast::Range::point(edge.pos.clone()),
                    format!(
                        "edge {:?} debt type {:?} is not in the closed set \
                         (bypass, dep-inversion, dup-path, overreach, debt)",
                        edge.id, word
                    ),
                ));
            }
            // Out-of-vocab status literal.
            if let DebtStatus::Unknown(word) = &d.status {
                results.push(error_at_range(
                    FindingCode::EdgeDebtUnknownType,
                    mast_lang_ast::Range::point(edge.pos.clone()),
                    format!(
                        "edge {:?} debt status {:?} is not in the closed set \
                         (ack, pending, resolved)",
                        edge.id, word
                    ),
                ));
            }
            // `!debt` requires a `reason:` continuation.
            if matches!(d.kind, DebtType::Debt) && !has_reason {
                results.push(error_at_range(
                    FindingCode::EdgeDebtNeedsReason,
                    mast_lang_ast::Range::point(edge.pos.clone()),
                    format!(
                        "edge {:?} carries a `!debt` annotation but no `reason:` \
                         continuation; the generic `!debt` marker MUST carry prose",
                        edge.id
                    ),
                ));
            }
        }
    }
    results
}

// ── cross-spec linker ──────────────────────────────────────────────────────────

/// Discovers all .mspec files under dir, resolves cross-spec references,
/// and verifies the fully linked graph using the core schema only.
pub fn link(dir: &str) -> SpecGraph {
    link_with_schema(dir, &schema::core_schema())
}

/// Discovers all .mspec files under dir, resolves cross-spec references,
/// and verifies the fully linked graph using the supplied schema.
pub fn link_with_schema(dir: &str, s: &schema::Schema) -> SpecGraph {
    let cfg = match mast_config::load(dir) {
        Ok(c) => c,
        Err(e) => {
            return graph_with_error(LinkError {
                spec_id: SpecId::default(),
                line: 0,
                severity: Severity::Error,
                code: FindingCode::FileIo,
                message: e.to_string(),
                range: Range::default(),
                hint: None,
            });
        }
    };
    let (graph, _results) = load_from_config(&cfg, s, None);
    graph
}

/// Helper: construct an empty `SpecGraph` (no specs, no archs, no vocabs,
/// no errors). Used by the empty-corpus early return and as the
/// foundation for error-decorated graphs via [`graph_with_error`].
fn empty_graph() -> SpecGraph {
    SpecGraph {
        specs: HashMap::new(),
        archs: HashMap::new(),
        vocabs: HashMap::new(),
        order: Vec::new(),
        cross_layer_links: Vec::new(),
        errors: Vec::new(),
    }
}

/// Helper: construct an empty `SpecGraph` carrying a single seed error.
/// Used at config-load failure and discover-failure sites where the
/// linker cannot proceed but the caller still needs a graph-shaped value.
fn graph_with_error(err: LinkError) -> SpecGraph {
    SpecGraph {
        errors: vec![err],
        ..empty_graph()
    }
}

// ── single-parse Load entry point ────────────────────────────────────────────

/// Discovers, parses, per-file lints, and links all .mspec files under root
/// exactly once per invocation using the core schema. Returns the fully linked
/// SpecGraph and the combined per-file + linker Results (lint-load R15).
///
/// **Backward-compatible shape (lint-load R15):** when `mast.toml` cannot be
/// found, the returned `SpecGraph.errors` carries a single Error `LinkError`
/// describing the resolve failure, and `Vec<Result>` is empty. Callers that
/// need to distinguish IO failure from analysis findings should use
/// [`load_io`] instead — see §1.6 / §2 Move 5 for the pure / IO split that
/// drives the M8 `CliOutcome` machinery.
pub fn load(root: &str) -> (SpecGraph, Vec<Result>) {
    load_with_schema(root, &schema::core_schema())
}

/// Single-parse entry point with an explicit schema. See `load` for details.
pub fn load_with_schema(root: &str, s: &schema::Schema) -> (SpecGraph, Vec<Result>) {
    let cfg = match mast_config::load(root) {
        Ok(c) => c,
        Err(e) => {
            return (
                graph_with_error(LinkError {
                    spec_id: SpecId::default(),
                    line: 0,
                    severity: Severity::Error,
                    code: FindingCode::FileIo,
                    message: e.to_string(),
                    range: Range::default(),
                    hint: None,
                }),
                Vec::new(),
            );
        }
    };
    load_from_config(&cfg, s, None)
}

/// Load linker output plus the canonical root/specs_dir strings needed by
/// data-plane consumers to build a `mast_store::Corpus` without making store
/// depend on this validation crate.
pub fn load_corpus_inputs(
    root: &str,
) -> std::result::Result<(SpecGraph, Vec<Result>, String, String), mast_config::ConfigError> {
    let cfg = mast_config::load(root)?;
    let root_str = cfg.root.to_string_lossy().into_owned();
    let specs_dir_str = cfg.specs_dir.to_string_lossy().into_owned();
    let (graph, issues) = load_from_config(&cfg, &schema::core_schema(), None);
    Ok((graph, issues, root_str, specs_dir_str))
}

// ── M8 / §1.6 / §2 Move 5: pure / IO split ─────────────────────────────────────
//
// `link_pure` is the analytical core of the linker: given a pre-collected
// `Vec<Spec<Parsed>>`, a project root, and a schema, it returns the fully
// resolved `SpecGraph` with `errors` populated by every non-IO verifier.
// This is "pure" in the §1.6 sense: total over its inputs, no filesystem
// access, no clocks, no globals, no panics on well-typed input. The `dir`
// argument is used **only** by the message strings of file-ref findings
// whose displayed path is part of the wire shape — it is not used to access
// the filesystem inside `link_pure` itself.
//
// `load_io` is the IO shell: it walks the filesystem to locate `mast.toml`,
// reads each `.mspec` file, runs per-file lint, collects the inputs for
// `link_pure`, and runs the one IO-touching verifier
// (`@file=` existence) afterwards. IO failure surfaces as `Err(io::Error)`;
// analysis findings ride the `Vec<Result>` channel.
//
// Together these two functions split the load pipeline into a pure core and
// a thin imperative shell — the same boundary as Bernhardt's "Functional Core,
// Imperative Shell." The CLI (M8 onward) uses the split to distinguish "could
// not even resolve the project" (`CliOutcome::ResolveError` in the Rust CLI;
// future-facing exit-2 sink) from "found findings" (`CliOutcome::Findings(...)`
// → exit 1, matching Go's `cli.ExitCode` for non-zero `Result` slices).

/// Pure linker over a pre-collected `Vec<Spec<Parsed>>`. Builds the dep graph,
/// topo-sorts, resolves placeholders, and runs every non-IO verifier
/// (everything in `verify_graph` except `verify_file_ref_paths`, which the
/// IO shell layers on top).
///
/// **Per §1.6 (purity reflex):** total over `(specs, dir, schema)`; no
/// observable effect other than its return value. The `dir` argument is
/// embedded in some finding messages but is never used to access the
/// filesystem here. Callers exercising the file-ref existence check should
/// use [`load_io`] (or call [`verify_file_refs_io`] manually after `link_pure`).
pub fn link_pure(specs: Vec<Spec<Parsed>>, dir: &str, s: &schema::Schema) -> SpecGraph {
    link_pure_all(specs, Vec::new(), Vec::new(), dir, s)
}

/// Pure linker over the full three-kind input set. Same shape as
/// [`link_pure`] but accepts the L6 (`Arch<Parsed>`) and L5
/// (`Vocab<Parsed>`) registries too. The L7-only call site
/// (`link_pure`) keeps the historic signature; this entry point is for
/// callers that have already collected L6/L5 inputs and want the full
/// graph back. Wave B2's cross-domain resolver will consume the L6/L5
/// maps populated by this entry.
pub fn link_pure_all(
    specs: Vec<Spec<Parsed>>,
    archs: Vec<Arch<Parsed>>,
    vocabs: Vec<Vocab<Parsed>>,
    dir: &str,
    s: &schema::Schema,
) -> SpecGraph {
    let mut unlinked_specs: HashMap<SpecId, Spec<Parsed>> = HashMap::new();
    for u in specs {
        // Caller guarantees uniqueness; the IO shell rejects duplicates
        // upstream during collection.
        unlinked_specs.insert(u.spec_id.clone(), u);
    }
    let mut unlinked_archs: HashMap<SpecId, Arch<Parsed>> = HashMap::new();
    for u in archs {
        unlinked_archs.insert(u.spec_id.clone(), u);
    }
    let mut unlinked_vocabs: HashMap<SpecId, Vocab<Parsed>> = HashMap::new();
    for u in vocabs {
        unlinked_vocabs.insert(u.spec_id.clone(), u);
    }
    link_from_unlinked_pure(dir, unlinked_specs, unlinked_archs, unlinked_vocabs, s)
}

/// IO-touching `@file=` existence + symbol presence verifier. Layered on top
/// of `link_pure` by [`load_io`]. Exposed publicly so consumers that want the
/// pure linker output without disk access can opt out.
pub fn verify_file_refs_io(g: &SpecGraph, dir: &str) -> Vec<LinkError> {
    verify_file_ref_paths(g, dir)
}

/// IO shell — locates `mast.toml`, reads `.mspec` files, runs per-file lint,
/// builds the `Vec<Spec<Parsed>>` inputs, calls `link_pure`, then layers in
/// the `@file=` existence check.
///
/// Returns `Err(io::Error)` only when configuration resolution fails (no
/// `mast.toml` could be located in the upward walk from `root`). Per-file
/// lint and linker findings ride on `Vec<Result>` in the `Ok` arm.
///
/// **§5.1 / §5.2 dedup:** the `Vec<Result>` here is the single canonical
/// channel for "findings" — `mast_store::LoadIssue` was deleted in M8 and
/// downstream consumers now consume `mast_lint::Result` directly.
pub fn load_io(root: &str) -> std::io::Result<(SpecGraph, Vec<Result>)> {
    load_io_with_schema(root, &schema::core_schema())
}

/// IO shell with explicit schema. See [`load_io`] for details.
pub fn load_io_with_schema(
    root: &str,
    s: &schema::Schema,
) -> std::io::Result<(SpecGraph, Vec<Result>)> {
    let cfg = mast_config::load(root).map_err(|e| {
        // Map mast-config's boxed error to io::Error so the IO shell signature
        // is honest. NotFound is the dominant cause ("no mast.toml found
        // starting from ..."). Message text is preserved verbatim so any
        // downstream renderer matches Go's text byte-for-byte.
        std::io::Error::new(std::io::ErrorKind::NotFound, e.to_string())
    })?;
    Ok(load_from_config(&cfg, s, None))
}

// ── Check entry point (R16) ────────────────────────────────────────────────────

/// Runs per-file lint and the cross-spec linker, returning unified results.
/// Mirrors Go's lint.Check.
///
/// Resolves the per-project schema via config and `schema::load_extension`.
/// When `schema_file` is declared in mast.toml but fails to load, schema
/// diagnostics are translated into lint Results and validation continues with
/// the core schema alone.
///
/// `paths` optionally restricts per-file results to specific file paths. Pass
/// `None` to lint all discovered specs. Linker results (spec_id non-empty)
/// always pass through regardless of paths.
///
/// Hard-fails with a single Error result when mast.toml cannot be located (per
/// mast-config R2).
pub fn check(root: &str, paths: Option<&[String]>) -> Vec<Result> {
    check_with_overrides(root, paths, None)
}

/// `check` variant that consults an in-memory override map before reading
/// disk, per `lsp-adapter` R2 `lint_entry_in_memory_override`. Pass `None`
/// for the override map to behave identically to [`check`].
///
/// The override map lets the LSP adapter lint the editor's unsaved bytes
/// without writing them to disk. Every other file in the corpus continues
/// to be read from disk as usual.
pub fn check_with_overrides(
    root: &str,
    paths: Option<&[String]>,
    overrides: Option<&Overrides>,
) -> Vec<Result> {
    let mut results: Vec<Result> = Vec::new();

    let cfg = match mast_config::load(root) {
        Err(e) => {
            return vec![Result {
                severity: Severity::Error,
                message: e.to_string(),
                file: root.to_string(),
                ..Result::default()
            }];
        }
        Ok(c) => c,
    };

    // M20: schema_file is `Option<PathBuf>`; the empty-string sentinel was
    // replaced by `None`. When `Some(path)`, the path is passed to
    // `schema::load_extension` as `&str` (paths originate from canonicalize
    // on UTF-8 input from the CLI / `mast.toml`, so `.to_str()` is always
    // present in practice; `.to_string_lossy()` keeps the wire shape stable
    // on the off-chance of non-UTF-8 bytes).
    let mut s = schema::core_schema();
    if let Some(schema_path) = cfg.schema_file.as_ref() {
        let schema_path_str = schema_path.to_string_lossy();
        let (loaded, schema_results, io_err) = schema::load_extension(schema_path_str.as_ref());
        for sr in schema_results {
            results.push(from_schema(sr));
        }
        match (io_err, loaded) {
            (Some(e), _) => {
                results.push(Result {
                    severity: Severity::Error,
                    message: format!("load extension schema {}: {}", schema_path.display(), e),
                    ..Result::default()
                });
            }
            (None, Some(loaded_schema)) => {
                s = loaded_schema;
            }
            _ => {}
        }
    }
    // Thread the prose line-width budget from mast.toml into the schema so the
    // `prose-width` validator enforces the project's configured width.
    s.line_width = cfg.line_width;

    let (_, load_results) = load_from_config(&cfg, &s, overrides);
    let lint_all = paths.is_none();
    // Canonicalize user-supplied paths so they match the canonical paths
    // produced by `load_from_config` (which canonicalizes via `mast_config::load`
    // + `mast_index::discover`). Without this, `mast lint check specs/foo.mspec`
    // from the project root silently drops every per-file finding because the
    // raw relative path never matches the absolute canonical `r.file`.
    let lint_set: HashSet<String> = paths
        .unwrap_or(&[])
        .iter()
        .map(|p| {
            std::fs::canonicalize(p)
                .map(|c| c.to_string_lossy().into_owned())
                .unwrap_or_else(|_| p.clone())
        })
        .collect();
    results.extend(load_results.into_iter().filter(|r| {
        if !r.file.is_empty() && !lint_all {
            lint_set.contains(r.file.as_str())
        } else {
            true
        }
    }));
    results
}

// ── internal: Phase 1 (collect) ────────────────────────────────────────────────

/// H6: walks `dir` for every `.mspec` file regardless of whether it has a
/// valid `lang: mast/N` first line, so per-file lint can flag a missing
/// `lang` field instead of silently dropping the file.
///
/// Used to surface "spec missing lang line" findings — `mast_index::discover`
/// gates on the `lang:` prefix and would skip these files entirely.
/// Skips hidden directories and `testdata/` subdirectories to mirror
/// `index::discover`'s walk topology.
///
/// **H4:** mirrors `index::discover`'s file-type filter — non-regular
/// children (FIFO, socket, device, symlink-to-non-regular) are skipped via
/// `symlink_metadata` BEFORE `path.is_dir()` would dereference them, so an
/// unfortunate `mkfifo specs/x.mspec` cannot wedge `read_to_string` on the
/// fallback path.
fn list_all_mspec_files(dir: &str) -> Vec<String> {
    fn visit(out: &mut Vec<String>, root: &std::path::Path, current: &std::path::Path) {
        let entries = match std::fs::read_dir(current) {
            Ok(e) => e,
            Err(_) => return,
        };
        let mut children: Vec<std::path::PathBuf> =
            entries.filter_map(|e| e.ok()).map(|e| e.path()).collect();
        children.sort();
        for path in children {
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default();
            // Inspect file type WITHOUT following symlinks first; FIFO/socket/
            // device entries — and symlinks resolving to any of those — must
            // never reach `read_to_string` (H4).
            let lmeta = match std::fs::symlink_metadata(&path) {
                Ok(m) => m,
                Err(_) => continue,
            };
            let lt = lmeta.file_type();
            if lt.is_dir() {
                if name.starts_with('.') && path != root {
                    continue;
                }
                if name == "testdata" {
                    continue;
                }
                visit(out, root, &path);
                continue;
            }
            if !name.ends_with(".mspec") {
                continue;
            }
            // Resolve symlink target (if any) and require a regular file.
            // `metadata` follows the link; if the target is a FIFO/dir/etc.
            // its `is_file()` is false and we skip without opening.
            let resolved = if lt.is_symlink() {
                match std::fs::metadata(&path) {
                    Ok(m) => m,
                    Err(_) => continue,
                }
            } else {
                lmeta
            };
            if !resolved.file_type().is_file() {
                continue;
            }
            out.push(path.to_string_lossy().into_owned());
        }
    }
    let mut out = Vec::new();
    visit(
        &mut out,
        std::path::Path::new(dir),
        std::path::Path::new(dir),
    );
    out.sort();
    out
}

/// Read a spec file, consulting the in-memory `overrides` map before
/// falling back to disk. Per `lsp-adapter` R2 `lint_entry_in_memory_override`.
fn read_with_override(path: &str, overrides: Option<&Overrides>) -> std::io::Result<String> {
    if let Some(map) = overrides {
        if let Some(content) = map.get(path) {
            return Ok(content.clone());
        }
    }
    std::fs::read_to_string(path)
}

fn load_from_config(
    cfg: &mast_config::Config,
    s: &schema::Schema,
    overrides: Option<&Overrides>,
) -> (SpecGraph, Vec<Result>) {
    let mut results: Vec<Result> = Vec::new();

    // M20: cfg.specs_dir is now `PathBuf`. `mast_index::discover` still takes
    // `&str`; convert via `to_string_lossy()`. Format spec uses `{:?}` to keep
    // Go-parity with `fmt.Errorf("discover %q: %w", cfg.SpecsDir, err)`:
    // `Path`'s `Debug` impl emits the same `"…"` quoted form as `String`'s.
    let specs_dir_str = cfg.specs_dir.to_string_lossy();
    let all_paths = match mast_index::discover(specs_dir_str.as_ref()) {
        Ok(paths) => paths,
        Err(e) => {
            return (
                graph_with_error(LinkError {
                    spec_id: SpecId::default(),
                    line: 0,
                    severity: Severity::Error,
                    code: FindingCode::FileIo,
                    message: format!("discover {:?}: {}", cfg.specs_dir, e),
                    range: Range::default(),
                    hint: None,
                }),
                results,
            );
        }
    };

    // H6: surface `.mspec` files that `index::discover` filtered out because
    // they lack a `lang: mast/N` first line. Run per-file lint on each so
    // `check_header_fields` can emit the existing `MissingRequiredField`
    // error for `lang`.
    let discovered_set: HashSet<&str> = all_paths.iter().map(|p| p.as_str()).collect();
    for p in list_all_mspec_files(specs_dir_str.as_ref()) {
        if discovered_set.contains(p.as_str()) {
            continue;
        }
        let content = match read_with_override(&p, overrides) {
            Ok(c) => c,
            Err(_) => continue, // unreadable; let the next discover pass surface it
        };
        // `list_all_mspec_files` yields only `.mspec` paths; the legacy
        // `parse(&content)` narrow wrapper (Ast::Mspec narrowing) is correct
        // here because every iteration is `.mspec`-scoped by construction.
        let buf = match AsciiBuffer::parse(content) {
            Ok(b) => b,
            Err(e) => {
                // Non-ASCII content: emit the single dedicated finding and
                // skip per-file lint. Per the lsp-adapter ASCII-only
                // refinement, the file is treated as unparseable until
                // its bytes are rewritten to the allowed set.
                results.push(Result {
                    severity: Severity::Error,
                    code: FindingCode::NonAsciiContent,
                    message: e.to_string(),
                    file: p.clone(),
                    ..Result::default()
                });
                continue;
            }
        };
        let (sf, _parse_errs) = mast_lang_parser::parse(&buf);
        for mut r in lint_with_schema_for_path(&sf, &p, s) {
            r.pos.col = 0;
            r.file = p.clone();
            results.push(r);
        }
    }

    if all_paths.is_empty() {
        return (empty_graph(), results);
    }

    // Wave B1.6: three per-kind parsed registries replace the unified
    // `HashMap<SpecId, Spec<Parsed>>`. Each file kind lands directly in its
    // typed map; the linker consumes all three.
    let mut unlinked_specs: HashMap<SpecId, Spec<Parsed>> = HashMap::new();
    let mut unlinked_archs: HashMap<SpecId, Arch<Parsed>> = HashMap::new();
    let mut unlinked_vocabs: HashMap<SpecId, Vocab<Parsed>> = HashMap::new();
    let mut phase1_errs: Vec<LinkError> = Vec::new();

    // Phase 3 Wave B1 (`lang-march` R9 `one_per_project`): the first
    // discovered `.mtypes` file is the canonical project edge-type vocabulary;
    // every subsequent `.mtypes` file emits `imports/duplicate-mtypes` at its
    // own position. `mtypes_canonical` records the path of the first one so
    // duplicates can name the canonical winner in their finding message.
    let mut mtypes_canonical: Option<String> = None;

    for p in &all_paths {
        let file_str = p.clone();
        let path_kind = file_kind_from_path(p);
        let content = match read_with_override(p, overrides) {
            Ok(c) => c,
            Err(e) => {
                let msg = e.to_string();
                results.push(Result {
                    severity: Severity::Error,
                    code: FindingCode::FileIo,
                    message: msg.clone(),
                    file: file_str.clone(),
                    ..Result::default()
                });
                phase1_errs.push(LinkError {
                    spec_id: SpecId::default(),
                    line: 0,
                    severity: Severity::Error,
                    code: FindingCode::FileIo,
                    message: msg,
                    range: Range::default(),
                    hint: None,
                });
                continue;
            }
        };

        // ASCII-only refinement (`lsp-adapter`): every file-read site
        // routes its bytes through `AsciiBuffer::parse` so the lexer can
        // never receive a non-ASCII byte. On failure we emit exactly one
        // `NonAsciiContent` Error finding pointing at the offending
        // position and skip this file's per-file lint and linker collect;
        // sibling files in the same `mast lint check` invocation continue
        // to be processed.
        let buf = match AsciiBuffer::parse(content) {
            Ok(b) => b,
            Err(e) => {
                let msg = e.to_string();
                results.push(Result {
                    severity: Severity::Error,
                    code: FindingCode::NonAsciiContent,
                    message: msg.clone(),
                    file: file_str.clone(),
                    ..Result::default()
                });
                phase1_errs.push(LinkError {
                    spec_id: SpecId::default(),
                    line: e.line,
                    severity: Severity::Error,
                    code: FindingCode::NonAsciiContent,
                    message: msg,
                    range: Range::default(),
                    hint: None,
                });
                continue;
            }
        };

        // Dispatch on file kind. `.mspec` continues through the historic
        // per-file-lint + collect_from_ast pipeline; `.march` and `.mtypes`
        // are parsed via `parse_str` and folded into the linker graph per
        // `lang-march` R19 `file_load` so Wave B2's cross-layer resolver
        // can read them from the cached `Spec<S>` entries.
        match path_kind {
            FileKind::Mspec => {
                // `path_kind == FileKind::Mspec` guards this branch, so the
                // legacy `parse(&content)` narrow wrapper (Ast::Mspec
                // narrowing) is correct here. Other file kinds route to
                // `parse_str(_, kind)` in the `match` arms below.
                let (sf, parse_errs) = mast_lang_parser::parse(&buf);

                // Surface every parse error, regardless of whether a spec ID
                // was recovered. A parse failure strands the AST after the
                // failing token — an out-of-order block, for example, drops
                // every rule that follows it — so silently discarding the
                // diagnostic hides real content loss (the spec lands in the
                // corpus rule-less with no explanation). The earlier gate only
                // emitted these when `spec_id` was empty, which let any file
                // that parsed a valid header but failed later slip through
                // without a parse diagnostic. `.march`/`.mtypes` already
                // surface parse errors unconditionally in the arm below.
                if !parse_errs.is_empty() {
                    for e in &parse_errs {
                        let msg = e.to_string();
                        results.push(Result {
                            severity: Severity::Error,
                            code: FindingCode::FileIo,
                            message: msg.clone(),
                            file: file_str.clone(),
                            ..Result::default()
                        });
                        phase1_errs.push(LinkError {
                            spec_id: SpecId::default(),
                            line: 0,
                            severity: Severity::Error,
                            code: FindingCode::FileIo,
                            message: msg,
                            range: Range::default(),
                            hint: None,
                        });
                    }
                    // With no spec ID there is no linker node to build, so the
                    // file cannot participate in collect/resolve — skip it.
                    // When a spec ID was recovered we fall through to per-file
                    // lint and collect on the partial AST so cross-spec checks
                    // and the remaining per-file findings still run alongside
                    // the parse diagnostic.
                    if sf.spec_id.is_empty() {
                        continue;
                    }
                }

                // Per-file lint on every discovered spec.
                for mut r in lint_with_schema_for_path(&sf, &file_str, s) {
                    r.pos.col = 0; // normalize
                    r.file = file_str.clone();
                    results.push(r);
                }

                // Collect exports and imports.
                match collect_from_ast(p.clone(), sf) {
                    Err(errs) => {
                        for e in errs {
                            results.push(Result {
                                severity: Severity::Error,
                                code: FindingCode::FileIo,
                                message: e.to_string(),
                                file: file_str.clone(),
                                ..Result::default()
                            });
                            phase1_errs.push(LinkError {
                                spec_id: SpecId::default(),
                                line: 0,
                                severity: Severity::Error,
                                code: FindingCode::FileIo,
                                message: e.to_string(),
                                range: Range::default(),
                                hint: None,
                            });
                        }
                    }
                    Ok(u) => {
                        if unlinked_specs.contains_key(&u.spec_id) {
                            let msg = "duplicate spec ID across files".to_string();
                            results.push(Result {
                                severity: Severity::Error,
                                code: FindingCode::DuplicateSpecId,
                                message: msg.clone(),
                                file: file_str.clone(),
                                ..Result::default()
                            });
                            phase1_errs.push(LinkError {
                                spec_id: u.spec_id.clone(),
                                line: 0,
                                severity: Severity::Error,
                                code: FindingCode::DuplicateSpecId,
                                message: msg,
                                range: Range::default(),
                                hint: None,
                            });
                        } else {
                            unlinked_specs.insert(u.spec_id.clone(), u);
                        }
                    }
                }
            }
            FileKind::March | FileKind::MarchTypes => {
                let (ast, parse_errs) = mast_lang_parser::parse_str(&buf, path_kind);

                // Surface parse failures for `.march` / `.mtypes` files via
                // the generic `file-io` catch-all. The underlying parser
                // errors are included in the message so the user can debug.
                if !parse_errs.is_empty() {
                    for e in &parse_errs {
                        let msg = format!("{}: {}", file_str, e);
                        results.push(Result {
                            severity: Severity::Error,
                            code: FindingCode::FileIo,
                            message: msg.clone(),
                            file: file_str.clone(),
                            ..Result::default()
                        });
                        phase1_errs.push(LinkError {
                            spec_id: SpecId::default(),
                            // Surface the underlying parser position so structured
                            // wire consumers can attribute the finding. Pre-parse
                            // variants (IO failure, unknown extension) carry
                            // `PRE_PARSE_POS { line: 0 }` per `lang-parser`.
                            line: e.pos().line,
                            severity: Severity::Error,
                            code: FindingCode::FileIo,
                            message: msg,
                            range: Range::default(),
                            hint: None,
                        });
                    }
                    // Fall through — even on errors the parser returns a
                    // partial AST per `lang-parser` R1 (`non_nil_partial_ast`);
                    // caching the partial value lets Wave B2 still discover
                    // the spec_id / domain id for diagnostics.
                }

                // Per-extension lang validator: ensures `.march` carries
                // `lang: march/1`, etc. Wave A wired this for `.mspec`
                // through `lint_with_schema_for_path`; the spec-only
                // validators (chip check, etc.) don't apply to L6/L5 so
                // we run only the per-extension match here per Part E.
                //
                // The per-extension validator takes `&SpecFile`; bridge by
                // building a SpecFile-shaped projection from the header
                // fields and lang. For `.march`/`.mtypes` the only field
                // it consults is `spec.lang`, so we extract that directly
                // from the AST's header_fields.
                let lang_value = match &ast {
                    Ast::March(mf) => header_value(&mf.header_fields, "lang").unwrap_or(""),
                    Ast::MarchTypes(mt) => header_value(&mt.header_fields, "lang").unwrap_or(""),
                    Ast::Mspec(_) => "", // unreachable given the outer match
                };
                let expected = expected_lang_for_extension(&file_str);
                if let Some(expected) = expected {
                    if !lang_value.is_empty() && lang_value != expected {
                        results.push(Result {
                            severity: Severity::Error,
                            code: FindingCode::LangExtensionMismatch,
                            message: format!(
                                "lang value {:?} does not match file extension; expected {:?}",
                                lang_value, expected
                            ),
                            file: file_str.clone(),
                            ..Result::default()
                        });
                    }
                }

                // lang-march R20: required core header fields + spec/filename
                // coherence on `.march` / `.mtypes`. The `.mspec` per-file
                // pipeline runs the equivalent checks via `check_header_fields`
                // and the `mast spec` write path; L6/L5 carry plain
                // `header_fields` so we apply the same checks here.
                let l6_header_fields: &[mast_lang_ast::HeaderField] = match &ast {
                    Ast::March(mf) => &mf.header_fields,
                    Ast::MarchTypes(mt) => &mt.header_fields,
                    Ast::Mspec(_) => &[],
                };
                results.extend(check_march_required_core_fields(
                    l6_header_fields,
                    s,
                    &file_str,
                ));
                // Spec-id/filename coherence is `.march`-only: lang-march R20
                // `spec_value_is_domain_id` binds the `.march` `spec:` value to
                // the Domain node ID (1-to-1 with the filename). An `.mtypes`
                // `spec:` value names the edge-type *vocabulary* (R9
                // `header_shape`) and is NOT bound to the filename, so it is
                // intentionally excluded.
                if path_kind == FileKind::March {
                    results.extend(check_march_spec_id_matches_filename(
                        l6_header_fields,
                        &file_str,
                    ));
                }

                // gov-domain-enforcement R5 / R6 / R7: per-file validators for
                // `roots:` trailing-slash and `enforces:` bracket syntax.
                // gov-compliance R4: `waive-<C>:` entries must include a quoted
                // justification string.
                // Only applies to `.march` files (not `.mtypes`).
                if path_kind == FileKind::March {
                    if let Ast::March(ref mf) = ast {
                        for mut finding in check_march_roots_trailing_slash(&mf.header_fields) {
                            finding.file = file_str.clone();
                            results.push(finding);
                        }
                        for mut finding in check_march_enforces_syntax(&mf.header_fields) {
                            finding.file = file_str.clone();
                            results.push(finding);
                        }
                        // mast/3 PR13: edge-debt annotation vocabulary +
                        // `!debt` reason enforcement on `.march` edges.
                        for mut finding in check_march_edge_debt(&mf.edges) {
                            finding.file = file_str.clone();
                            results.push(finding);
                        }
                    }
                }

                // R9 `one_per_project`: at most one `.mtypes` file. Emit a
                // generic file-io finding at every subsequent file's
                // position; the first one is treated as canonical.
                if path_kind == FileKind::MarchTypes {
                    if let Some(canonical) = &mtypes_canonical {
                        let msg = format!(
                            "more than one .mtypes file in project; canonical is {:?}",
                            canonical
                        );
                        results.push(Result {
                            severity: Severity::Error,
                            code: FindingCode::FileIo,
                            message: msg.clone(),
                            file: file_str.clone(),
                            ..Result::default()
                        });
                        phase1_errs.push(LinkError {
                            spec_id: SpecId::default(),
                            line: 0,
                            severity: Severity::Error,
                            code: FindingCode::FileIo,
                            message: msg,
                            range: Range::default(),
                            hint: None,
                        });
                    } else {
                        mtypes_canonical = Some(file_str.clone());
                    }
                }

                // Cache the spec under its domain/vocabulary id per R19
                // `file_load`. Wave B2 reads from these maps for cross-layer
                // resolution. Wave B1.6: each AST variant lands in its
                // typed registry — no outer-enum boxing.
                match ast {
                    Ast::March(mf) => {
                        let arch = collect_march_from_ast(p.clone(), mf);
                        if arch.spec_id.is_empty() {
                            continue;
                        }
                        unlinked_archs.entry(arch.spec_id.clone()).or_insert(arch);
                    }
                    Ast::MarchTypes(mt) => {
                        let vocab = collect_mtypes_from_ast(p.clone(), mt);
                        if vocab.spec_id.is_empty() {
                            continue;
                        }
                        unlinked_vocabs
                            .entry(vocab.spec_id.clone())
                            .or_insert(vocab);
                    }
                    Ast::Mspec(_) => continue, // unreachable
                }
            }
        }
    }

    // M20: cfg.root is `PathBuf`; `link_from_unlinked_with_schema` takes `&str`.
    let root_str = cfg.root.to_string_lossy();
    let mut graph = link_from_unlinked_with_schema(
        root_str.as_ref(),
        unlinked_specs,
        unlinked_archs,
        unlinked_vocabs,
        s,
    );

    // Capture linker findings before prepending phase1 errors.
    let linker_errs = graph.errors.clone();
    if !phase1_errs.is_empty() {
        let mut merged = phase1_errs;
        merged.extend(graph.errors);
        graph.errors = merged;
    }
    // Sort for deterministic output — map iteration inside the linker's verify
    // phase is inherently non-deterministic.
    let mut sorted_linker_errs = linker_errs;
    sorted_linker_errs.sort_by(|a, b| {
        a.spec_id
            .cmp(&b.spec_id)
            .then(a.message.cmp(&b.message))
            .then(a.line.cmp(&b.line))
    });
    for le in &sorted_linker_errs {
        let pos = Pos {
            line: le.line,
            col: 0,
        };
        // `diagnostic-surface` R1 `range_threading`: prefer the verifier-
        // threaded `range` extent when present; fall back to a point anchor
        // on `(le.line, 0)` for graph-level and not-yet-threaded sites.
        let span = if le.range.is_zero() {
            Range::point(pos.clone())
        } else {
            le.range.clone()
        };
        results.push(Result {
            severity: le.severity,
            code: le.code.clone(),
            message: le.message.clone(),
            spec_id: le.spec_id.clone(),
            pos,
            span: Some(span),
            // `diagnostic-surface` R1 `hint_present` for linker findings:
            // emit sites that opted in carry a dynamic hint (interpolated
            // IDs / vocabularies); everything else stays hintless — do NOT
            // backfill from the static catalog here, per-file emitters own
            // that via `error_at_range` / `warning_at_range`.
            hint: le.hint.clone(),
            ..Result::default()
        });
    }

    (graph, results)
}

// ── LintError (M29 / synthesis-notes.md §1.7 + §8.4) ─────────────────────
//
// Pre-M29: `collect_from_ast` returned `Vec<Box<dyn std::error::Error>>`.
// Post-M29: a typed enum with named variants. Display preserves Go's wire
// bytes byte-for-byte (`duplicate Define entry "name"`).
//
// Public so downstream consumers can pattern-match on the variant rather
// than substring-matching the Display string.
#[derive(Debug, Clone, thiserror::Error)]
#[non_exhaustive]
pub enum LintError {
    /// A `Define` block had two entries with the same name. Display body
    /// matches Go's `fmt.Errorf("duplicate Define entry %q", name)` shape.
    #[error("duplicate Define entry {name:?}")]
    DuplicateDefineEntry { name: String },
    /// §8.1 escape hatch — preserves Go error strings that have not yet
    /// been migrated to structured variants.
    #[error("{0}")]
    Other(String),
}

/// Extracts exports, imports, and extends from a parsed SpecFile.
///
/// **M29:** error type is now `Vec<LintError>` (was
/// `Vec<Box<dyn std::error::Error>>`). Display preserves wire bytes.
fn collect_from_ast(
    path: String,
    sf: SpecFile,
) -> std::result::Result<Spec<Parsed>, Vec<LintError>> {
    let mut exports: HashMap<String, DefineEntry> = HashMap::new();
    let mut errs: Vec<LintError> = Vec::new();

    for d in &sf.defines {
        if exports.contains_key(&d.name) {
            errs.push(LintError::DuplicateDefineEntry {
                name: d.name.clone(),
            });
        } else {
            exports.insert(d.name.clone(), d.clone());
        }
    }
    if !errs.is_empty() {
        return Err(errs);
    }

    let imports: Vec<ImportRequest> = sf
        .deps
        .iter()
        .map(|d| ImportRequest {
            spec_id: d.spec_id.clone(),
            min_version: d.min_version,
        })
        .collect();

    let (extends_id, extends_min_version) = match &sf.extends {
        Some(c) => (c.spec_id.clone(), c.min_version.unwrap_or(0)),
        None => (SpecId::default(), 0),
    };

    let spec_id = sf.spec_id.clone();
    Ok(Spec::<Parsed>::new_parsed(
        spec_id,
        path,
        sf,
        exports,
        imports,
        extends_id,
        extends_min_version,
    ))
}

/// Collects metadata for an `.march` file into an `Arch<Parsed>`. Per
/// `lang-march` R19 `file_load`, `.march` parse outputs are cached in the
/// linker's per-kind `archs` registry so cross-layer references can be
/// resolved in Wave B2.
fn collect_march_from_ast(path: String, mf: MarchFile) -> Arch<Parsed> {
    let spec_id = header_value(&mf.header_fields, "spec")
        .map(|s| SpecId::from(s.to_string()))
        .unwrap_or_default();
    Arch::<Parsed>::new(spec_id, path, mf)
}

/// Collects metadata for an `.mtypes` file into a `Vocab<Parsed>`. Per
/// R9 `one_per_project` there is at most one `.mtypes` file per project;
/// the load-time linker phase enforces this and emits
/// `imports/duplicate-mtypes` when a second is discovered.
fn collect_mtypes_from_ast(path: String, mt: MtypesFile) -> Vocab<Parsed> {
    let spec_id = header_value(&mt.header_fields, "spec")
        .map(|s| SpecId::from(s.to_string()))
        .unwrap_or_default();
    Vocab::<Parsed>::new(spec_id, path, mt)
}

// ── internal: Phase 2+3 (resolve + verify) ────────────────────────────────────

fn link_from_unlinked_with_schema(
    dir: &str,
    unlinked_specs: HashMap<SpecId, Spec<Parsed>>,
    unlinked_archs: HashMap<SpecId, Arch<Parsed>>,
    unlinked_vocabs: HashMap<SpecId, Vocab<Parsed>>,
    s: &schema::Schema,
) -> SpecGraph {
    // Full link: pure phase 2+3-non-IO, plus phase 3 IO passes.
    let mut g = link_from_unlinked_pure(dir, unlinked_specs, unlinked_archs, unlinked_vocabs, s);
    g.errors.extend(verify_file_ref_paths(&g, dir));
    g.errors
        .extend(verify_cite_checks(&g, std::path::Path::new(dir)));
    g.errors.extend(verify_edge_proofs(&g, dir));
    g
}

/// Phase 2+3-pure: topo-sort over L7, resolve, then run every non-IO
/// verifier. Public shape via [`link_pure`] / [`link_pure_all`]. Stays
/// internal so the constructor invariant (each `HashMap` key matches its
/// payload's `spec_id`) remains an internal concern.
///
/// **Per-kind input registries.** `.mspec` deps drive `order`; `.march`
/// and `.mtypes` files are phase-transitioned into their typed
/// registries verbatim (Wave B2 will land cross-domain resolution).
fn link_from_unlinked_pure(
    dir: &str,
    mut unlinked_specs: HashMap<SpecId, Spec<Parsed>>,
    unlinked_archs: HashMap<SpecId, Arch<Parsed>>,
    unlinked_vocabs: HashMap<SpecId, Vocab<Parsed>>,
    s: &schema::Schema,
) -> SpecGraph {
    let mut g = empty_graph();

    // Phase 2: topo-sort over L7 deps, then resolve in dependency-first
    // order. `.march` / `.mtypes` files do not participate in L7's
    // `Depends on` / `extends` dep graph in v1 — they are phase-promoted
    // separately.
    let edges = build_dep_graph(&unlinked_specs);
    let order = match topo_sort(&edges) {
        Ok(o) => o,
        Err(msg) => {
            g.errors.push(LinkError {
                spec_id: SpecId::default(),
                line: 0,
                severity: Severity::Error,
                code: FindingCode::CycleDetected,
                message: msg,
                range: Range::default(),
                hint: None,
            });
            return g;
        }
    };

    g.order = order.clone();
    for id in &order {
        let mut m = unlinked_specs
            .remove(id)
            .expect("topo order covers all specs");
        // resolve_spec walks `uses` statements and `attached_to:` header
        // values for cross-layer references and populates
        // `cross_layer_links` per R19 `cross_layer_link_emission`.
        let (res, link_errs, links) =
            resolve_spec(&mut m, &g.specs, &unlinked_archs, &unlinked_vocabs);
        g.errors.extend(link_errs);
        g.cross_layer_links.extend(links);
        // Type-level "link happens once per spec": `into_linked` consumes
        // the parsed Spec and produces the linked one.
        g.specs.insert(id.clone(), m.into_linked(res));
    }

    // Wave B2: walk every `.march` file for cross-domain `expose:`
    // references and emit per-Arch resolver findings (R12
    // `unused_alias_warning`, `alias_collision_error`,
    // `reserved_prefix_collision_error`, `unknown_entity_error`,
    // `wrong_kind_warning`, `shadowed_define_warning`,
    // `edge_type_undeclared_warning`). Cross-domain resolved refs land
    // in `g.cross_layer_links` alongside the L7 ones — Wave B3 projects
    // both into the corpus.
    for arch in unlinked_archs.values() {
        let (errs, links) = resolve_arch(arch, &unlinked_archs, &unlinked_vocabs);
        g.errors.extend(errs);
        g.cross_layer_links.extend(links);
    }

    // Wave B2: `.mtypes` resolver pass — minimal in v1 (alias-collision,
    // unused-alias, reserved-prefix-collision) because `.mtypes` files
    // declare edge-type vocabulary, not the placeholder-bearing rule
    // text that drives cross-layer resolution.
    for vocab in unlinked_vocabs.values() {
        g.errors.extend(resolve_vocab(vocab));
    }

    // L6 / L5 phase transition: marker swap after the resolve pass has
    // collected all cross-layer findings. Each registry is homogeneous
    // by construction.
    for (id, a) in unlinked_archs {
        g.archs.insert(id, a.into_linked());
    }
    for (id, v) in unlinked_vocabs {
        g.vocabs.insert(id, v.into_linked());
    }

    // Phase 3-pure: every verifier except `verify_file_ref_paths` (which is
    // the lone IO-touching pass and lives behind `verify_file_refs_io`).
    g.errors.extend(verify_graph_pure(&g, dir, s));
    g
}

// ── dep graph + topo sort ──────────────────────────────────────────────────────

/// Builds a reverse dependency graph: edge[importee] → [dependents].
/// Only adds edges for importees known in the spec map. The input is
/// the L7 registry — `.mspec` specs carry `imports` / `extends_id`;
/// `.march`/`.mtypes` do not participate in L7 dep edges in v1.
fn build_dep_graph(specs: &HashMap<SpecId, Spec<Parsed>>) -> HashMap<SpecId, Vec<SpecId>> {
    let mut edges: HashMap<SpecId, Vec<SpecId>> = HashMap::new();
    for id in specs.keys() {
        edges.entry(id.clone()).or_default();
    }
    for (id, m) in specs {
        // Dedupe per importing spec: Depends-on, uses-from, and extends
        // can all converge on the same source. The dep graph wants one
        // edge per (source, importer) pair so topo-sort's in-degree count
        // stays correct.
        let mut sources: HashSet<SpecId> = HashSet::new();
        for imp in &m.imports {
            if specs.contains_key(&imp.spec_id) {
                sources.insert(imp.spec_id.clone());
            }
        }
        // lint-linker-graph R2 / lang-march R10: each `uses { ... } from
        // <spec-id>` statement contributes a dep edge from this spec to
        // <spec-id>.
        for u in &m.sf.uses {
            let target = SpecId::from(u.from.clone());
            if target != *id && specs.contains_key(&target) {
                sources.insert(target);
            }
        }
        if !m.extends_id.is_empty() && specs.contains_key(&m.extends_id) {
            sources.insert(m.extends_id.clone());
        }
        for src in sources {
            edges.entry(src).or_default().push(id.clone());
        }
    }
    edges
}

/// Kahn's algorithm with byte-lexicographic tie-breaking via BTreeSet.
/// Returns spec IDs in topological order (dependencies first) or an error
/// if the graph contains a cycle.
fn topo_sort(edges: &HashMap<SpecId, Vec<SpecId>>) -> std::result::Result<Vec<SpecId>, String> {
    let mut in_deg: HashMap<SpecId, usize> = HashMap::new();
    for id in edges.keys() {
        in_deg.entry(id.clone()).or_insert(0);
    }
    for dependents in edges.values() {
        for dep in dependents {
            *in_deg.entry(dep.clone()).or_insert(0) += 1;
        }
    }

    let mut queue: BTreeSet<SpecId> = in_deg
        .iter()
        .filter(|(_, &d)| d == 0)
        .map(|(k, _)| k.clone())
        .collect();

    let mut order = Vec::new();
    while !queue.is_empty() {
        let n = queue.iter().next().unwrap().clone();
        queue.remove(&n);
        order.push(n.clone());
        if let Some(dependents) = edges.get(&n) {
            for dep in dependents {
                let d = in_deg.get_mut(dep).unwrap();
                *d -= 1;
                if *d == 0 {
                    queue.insert(dep.clone());
                }
            }
        }
    }

    if order.len() != in_deg.len() {
        return Err(format!(
            "cycle detected: resolved {} of {} specs",
            order.len(),
            in_deg.len()
        ));
    }
    Ok(order)
}

// ── resolve ────────────────────────────────────────────────────────────────────

// Default exported entity set, per file kind, when no explicit `Exports` block
// is present (`lang-march` R19 `exported_set_default_l6` /
// `lint-linker-phases` R3 `exports_default_per_layer`):
//
//   .mspec (L7)  -> every `Define` name (unchanged from R3's historic wording).
//   .march (L6)  -> every `Component` name ∪ every named `EdgeDecl` ID ∪ the
//                   file's single `Domain` (the `spec:` header value per R20
//                   `spec_value_is_domain_id`). `EdgeTypeDecl` is NOT here —
//                   edge-type declarations belong to `.mtypes`, not `.march`.
//   .mtypes (L5) -> every `EdgeTypeDecl` name.
//
// These helpers are pure data projections over the AST shapes. The
// `default_exports` dispatcher takes a `&Ast` and forks on the variant.
// Wave B's resolver work (Task 3.2 / 3.3) holds the L6/L5 AST values it
// needs to call the per-kind helpers; today `Spec<S>` only carries
// `SpecFile`, so the `is_exported<S>` runtime path is restricted to
// `FileKind::Mspec`.

/// Default exported set for an `.mspec` (L7) file: every `Define` name.
/// Pure projection over `SpecFile.defines`.
pub fn default_exports_mspec(sf: &SpecFile) -> Vec<String> {
    sf.defines.iter().map(|d| d.name.clone()).collect()
}

/// Default exported set for an `.march` (L6) file: every `Component` name,
/// every named `EdgeDecl` ID, and the file's `Domain` (the `spec:` header
/// value per `lang-march` R20). EdgeDecl entries with empty IDs are
/// filtered out defensively — `lang-march` R7 `required_edge_id` already
/// rejects them at parse time, but the projection is total.
pub fn default_exports_march(mf: &MarchFile) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(mf.components.len() + mf.edges.len() + 1);
    for c in &mf.components {
        out.push(c.name.clone());
    }
    for e in &mf.edges {
        if !e.id.is_empty() {
            out.push(e.id.clone());
        }
    }
    if let Some(domain) = header_value(&mf.header_fields, "spec") {
        if !domain.is_empty() {
            out.push(domain.to_string());
        }
    }
    out
}

/// Default exported set for a `.mtypes` (L5) file: every `EdgeTypeDecl` name.
pub fn default_exports_mtypes(mf: &MtypesFile) -> Vec<String> {
    mf.edge_types.iter().map(|et| et.name.clone()).collect()
}

/// File-kind-aware default exported set. Pure data projection over the
/// `Ast` sum from `mast_lang_ast`; forks on the AST variant which aligns
/// 1:1 with `FileKind`. Per `lang-march` R19, this generalizes the
/// historic L7 default ("every Define name") to L6 and L5.
pub fn default_exports(ast: &Ast) -> Vec<String> {
    match ast {
        Ast::Mspec(sf) => default_exports_mspec(sf),
        Ast::March(mf) => default_exports_march(mf),
        Ast::MarchTypes(mf) => default_exports_mtypes(mf),
    }
}

/// Same as [`default_exports`] but over a typed L7 `&Spec<S>`. Wave B1.6:
/// split from the prior outer-enum dispatcher into one function per kind
/// — see also [`default_exports_for_arch`] and [`default_exports_for_vocab`].
pub fn default_exports_for_spec<S>(spec: &Spec<S>) -> Vec<String> {
    let sf = &spec.sf;
    if sf.exports_pos.is_some() {
        return sf.exports.iter().map(|e| e.name.clone()).collect();
    }
    default_exports_mspec(sf)
}

/// Same as [`default_exports`] but over a typed L6 `&Arch<A>`. Per R19
/// `exports_block_v2_open`, `.march` files do not have an explicit
/// `Exports` block in v1 — always returns the default set.
pub fn default_exports_for_arch<A>(arch: &Arch<A>) -> Vec<String> {
    default_exports_march(&arch.mf)
}

/// Same as [`default_exports`] but over a typed L5 `&Vocab<V>`. `.mtypes`
/// has no explicit `Exports` block in v1 — always returns the default
/// set.
pub fn default_exports_for_vocab<V>(vocab: &Vocab<V>) -> Vec<String> {
    default_exports_mtypes(&vocab.mf)
}

/// Lookup the first header field with the given key. Used by
/// `default_exports_march` to fish the `spec:` value out of a `MarchFile`,
/// which (unlike `SpecFile`) stores common header values only in
/// `header_fields`.
fn header_value<'a>(fields: &'a [mast_lang_ast::HeaderField], key: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|hf| hf.key == key)
        .map(|hf| hf.value.as_str())
}

/// `lang-march` R20 `core_fields_required` (adapted from custom-headers R7):
/// a `.march` / `.mtypes` file must declare the same required core header
/// fields the `.mspec` per-file check enforces. The `.mspec` validator
/// (`check_header_fields`) walks `s.core` for `def.required` and emits
/// `MissingRequiredField`; L6/L5 files carry a `Vec<HeaderField>` rather than
/// a `SpecFile`, so we apply the identical schema-driven check to their header
/// representation. Using the schema's `required` flags (not a hardcoded list)
/// keeps L6/L5 in lock-step with `.mspec` parity — today that is
/// `spec` / `title` / `status`.
fn check_march_required_core_fields(
    fields: &[mast_lang_ast::HeaderField],
    s: &schema::Schema,
    file_str: &str,
) -> Vec<Result> {
    let mut results = Vec::new();
    for def in &s.core {
        if !def.required {
            continue;
        }
        if header_value(fields, &def.name).is_none() {
            results.push(Result {
                severity: Severity::Error,
                code: FindingCode::MissingRequiredField,
                message: format!("missing required field: {}", def.name),
                file: file_str.to_string(),
                span: Some(Range::point(Pos::default())),
                ..Result::default()
            });
        }
    }
    results
}

/// `lang-march` R20 `spec_value_is_domain_id` + `one_domain_per_file`: the
/// `.march` `spec:` value IS the domain ID surfaced as a corpus Domain node
/// and must equal the file's basename (without extension), mirroring the
/// `.mspec` filename/ID coherence enforced when specs are written. A
/// mismatch silently relabels the domain, so flag it at Error severity.
/// `.mtypes` is excluded by the caller — its `spec:` names a vocabulary
/// (R9 `header_shape`), not a filename-bound domain.
fn check_march_spec_id_matches_filename(
    fields: &[mast_lang_ast::HeaderField],
    file_str: &str,
) -> Vec<Result> {
    let Some(spec_field) = fields.iter().find(|hf| hf.key == "spec") else {
        // A missing `spec:` is already reported by the required-field check.
        return Vec::new();
    };
    let spec_value = spec_field.value.as_str();
    let stem = std::path::Path::new(file_str)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    if !stem.is_empty() && spec_value != stem {
        return vec![Result {
            severity: Severity::Error,
            code: FindingCode::MarchSpecIdMismatch,
            message: format!(
                "spec id {spec_value:?} does not match filename {stem:?}; the spec: value must equal the file basename"
            ),
            file: file_str.to_string(),
            // Anchor to the `spec:` header key (diagnostic-surface R1); falls
            // back to a zero range when the field was synthesized in-memory.
            span: Some(spec_field.key_range.clone()),
            ..Result::default()
        }];
    }
    Vec::new()
}

/// Map a discovered file path to its [`FileKind`] by extension. Defaults to
/// `Mspec` for unrecognized extensions — `mast_index::discover` already
/// filters to the three recognized extensions per index-discovery R4
/// `recognized_extensions`, so the fallback is defensive only.
///
/// Phase 3 Wave B1 — kept inline (rather than depending on
/// `mast-lang-layer-dispatch`) per R12's explicit ban on `mast-lint`
/// importing the layer-dispatch crate.
fn file_kind_from_path(path: &str) -> FileKind {
    match std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
    {
        Some("march") => FileKind::March,
        Some("mtypes") => FileKind::MarchTypes,
        _ => FileKind::Mspec,
    }
}

/// Reads the L7 spec's exports block, honoring explicit `Exports` blocks
/// when present and falling back to the default set ("every `Define`
/// name") otherwise. After Wave B1.6 this is L7-only — the L6/L5 default
/// sets are computed inline at the (future) call sites since they have
/// no explicit Exports blocks in v1.
fn is_exported_spec<S>(s: &Spec<S>, term: &str) -> bool {
    let sf = &s.sf;
    if sf.exports_pos.is_some() {
        return sf.exports.iter().any(|e| e.name == term);
    }
    default_exports_mspec(sf).iter().any(|n| n == term)
}

// ── Reserved-prefix support for line-level uses statements ─────────────────
//
// The set of `lint-reserved-prefixes` prefix names whose use as a
// `uses { kind:name }` entry name triggers
// `uses/reserved-prefix-collision`. Mirrors the constraint-key reserved
// prefixes (`success`, `invariant`) so cross-layer imports cannot
// shadow reserved constraint keys.
const RESERVED_ALIAS_PREFIXES: &[&str] = &["success", "invariant"];

/// Returns `true` if `name` is a reserved-constraint-key prefix per
/// `lint-reserved-prefixes`.
fn is_reserved_alias_prefix(name: &str) -> bool {
    RESERVED_ALIAS_PREFIXES.contains(&name)
}

/// Per-file aggregate of the resolver's per-uses-statement checks. Keyed
/// on imported entity names (flat namespace; no alias prefix). Each
/// `uses { kind:name, ... } from foo` statement contributes one entry
/// per name in the curly-brace list. The `kind` is the typed
/// [`UsesKind`] — `Unknown(_)` lands here from the permissive parser;
/// the scan flags it as `uses/unknown-kind` and drops the entry from
/// the lookup table.
#[derive(Default)]
struct ResolverUsesCtx {
    /// Map imported name -> (target spec-id, kind, position). First
    /// occurrence wins on collision.
    names: HashMap<String, (SpecId, UsesKind, mast_lang_ast::Pos)>,
    pre_findings: Vec<LinkError>,
}

/// Walks every `uses { ... } from <spec-id>` statement once and emits
/// pre-resolve findings: invalid kind, name collision, reserved-prefix
/// collision. Returns the flat `name → (from-spec-id, kind, pos)` map
/// used by the placeholder resolver.
fn scan_uses_statements(
    uses: &[mast_lang_ast::UsesStatement],
    importing_spec_id: &SpecId,
) -> ResolverUsesCtx {
    let mut ctx = ResolverUsesCtx::default();
    for stmt in uses {
        let from = SpecId::new(stmt.from.clone());
        for entry in &stmt.entries {
            if !entry.kind.is_known() {
                ctx.pre_findings.push(LinkError {
                    spec_id: importing_spec_id.clone(),
                    line: entry.pos.line,
                    severity: Severity::Warning,
                    code: FindingCode::UsesUnknownKind,
                    message: format!(
                        "uses statement: unknown kind {:?} (expected one of component, edge, edge-type, rule, define, spec)",
                        entry.kind.as_str()
                    ),
                    range: Range::default(),
                    hint: None,
                });
                continue;
            }
            if is_reserved_alias_prefix(&entry.name) {
                ctx.pre_findings.push(LinkError {
                    spec_id: importing_spec_id.clone(),
                    line: entry.pos.line,
                    severity: Severity::Error,
                    code: FindingCode::UsesReservedPrefixCollision,
                    message: format!(
                        "uses entry {}:{}: name shadows reserved \
                         constraint-key prefix",
                        entry.kind.as_str(),
                        entry.name
                    ),
                    range: Range::default(),
                    hint: None,
                });
                continue;
            }
            if let Some((existing_from, _, _)) = ctx.names.get(&entry.name) {
                // mast/3 Phase 4a: a duplicate component NAME imported from a
                // DIFFERENT domain is not an error — the two are distinct,
                // dotted `<domain>.<Component>` entities (e.g.
                // `store.Catalog` vs `inspect.Catalog`). The flat `names`
                // table keeps first-wins for bare-name placeholder lookup,
                // but cross-domain attachment imports are addressable per
                // (domain, component) by the resolver below. Only flag a
                // genuine same-domain duplicate as a collision.
                if existing_from == &from {
                    ctx.pre_findings.push(LinkError {
                        spec_id: importing_spec_id.clone(),
                        line: entry.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::UsesNameCollision,
                        message: format!(
                            "uses entry {}:{}: duplicate name (first occurrence wins)",
                            entry.kind.as_str(),
                            entry.name
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                }
                continue;
            }
            ctx.names.insert(
                entry.name.clone(),
                (from.clone(), entry.kind.clone(), entry.pos.clone()),
            );
        }
    }
    ctx
}

/// Attempts to resolve `dotted_path` against a `.march` AST loaded via
/// `imports` alias. Returns the matched [`CrossLayerTargetKind`] (and
/// `Ok` for valid resolution) or `Err(message)` describing the segment
/// that failed to resolve. `dotted_path` is the path AFTER the alias
/// (e.g. `["UserService", "list_users"]` for `{arch.UserService.list_users}`).
fn resolve_dotted_in_march(
    domain_id: &SpecId,
    arch: &Arch<Parsed>,
    dotted_path: &[String],
) -> std::result::Result<CrossLayerTargetKind, String> {
    if dotted_path.is_empty() {
        // Bare alias reference like `{arch}` — resolves to the Domain.
        return Ok(CrossLayerTargetKind::Domain(domain_id.clone()));
    }
    let first = &dotted_path[0];
    // Look up Component first.
    if let Some(component) = arch.mf.components.iter().find(|c| c.name == *first) {
        if dotted_path.len() == 1 {
            return Ok(CrossLayerTargetKind::Component(
                domain_id.clone(),
                first.clone(),
            ));
        }
        // Component.port — look up second segment in ports.
        if dotted_path.len() == 2 {
            let port = &dotted_path[1];
            if component.ports.iter().any(|p| p == port) {
                // R19 `dotted_path_lookup`: the port is the leaf entity.
                // Surface it as a Component target with the port name
                // retained in the dotted_path (the caller already has
                // that; we report Component as the resolved kind).
                return Ok(CrossLayerTargetKind::Component(
                    domain_id.clone(),
                    first.clone(),
                ));
            }
            return Err(format!(
                "port {:?} not found on component {:?} in domain {}",
                port, first, domain_id
            ));
        }
        return Err(format!(
            "dotted path too deep: component {:?} has no nested path beyond ports",
            first
        ));
    }
    // Look up named EdgeDecl (connection).
    if arch.mf.edges.iter().any(|e| e.id == *first) {
        if dotted_path.len() == 1 {
            return Ok(CrossLayerTargetKind::Connection(
                domain_id.clone(),
                first.clone(),
            ));
        }
        return Err(format!(
            "dotted path too deep: connection {:?} has no nested segments",
            first
        ));
    }
    // Look up the Domain id itself.
    if first == domain_id.as_str() && dotted_path.len() == 1 {
        return Ok(CrossLayerTargetKind::Domain(domain_id.clone()));
    }
    Err(format!(
        "no Component / Connection / Domain named {:?} in domain {}",
        first, domain_id
    ))
}

/// Yields every placeholder occurrence in a `.mspec` AST with its
/// position. Unlike the deduplicated `collect_all_placeholders_with_line`
/// (which keys by name and reports only the first line) this preserves
/// duplicates so each occurrence can be addressed separately. Used by
/// the cross-layer resolver to emit one CrossLayerLink per occurrence
/// and to track aliases used across rule text + invariants.
fn collect_placeholder_occurrences(sf: &SpecFile) -> Vec<(String, Pos)> {
    let mut out: Vec<(String, Pos)> = Vec::new();
    for rule in &sf.rules {
        let clauses = [
            (&rule.given, rule.given_pos.clone()),
            (&rule.when, rule.when_pos.clone()),
            (&rule.then, rule.then_pos.clone()),
        ];
        for (segs, pos) in &clauses {
            for seg in *segs {
                if let RuleSegment::Placeholder { name, .. } = seg {
                    if !name.is_empty() {
                        out.push((name.clone(), pos.clone()));
                    }
                }
            }
        }
    }
    out
}

/// Resolves L7 placeholders for an `.mspec` spec against the L7 dep
/// graph. Wave B1.6: the registry is already homogeneous so the L7-only
/// kind requirement is structural in the signature.
///
/// **Cross-layer extension (R19 / R24).** Beyond the legacy local +
/// extends + Depends-on resolution chain, `resolve_spec` now:
/// * Pre-scans `uses { kind:name } from <id>` statements for invalid
///   kinds, name collisions, and reserved-prefix collisions.
/// * Applies the resolution precedence to each placeholder:
///   reserved-prefix-first, then `uses`-table lookup, then fallback
///   to local Define / extends chain / imported spec exports.
/// * Populates a `Vec<CrossLayerLink>` for every successful
///   cross-layer reference (R19 `cross_layer_link_emission`).
fn resolve_spec(
    u: &mut Spec<Parsed>,
    linked: &HashMap<SpecId, Spec<Linked>>,
    unlinked_archs: &HashMap<SpecId, Arch<Parsed>>,
    unlinked_vocabs: &HashMap<SpecId, Vocab<Parsed>>,
) -> (
    HashMap<String, ResolvedSymbol>,
    Vec<LinkError>,
    Vec<CrossLayerLink>,
) {
    let _ = unlinked_vocabs;
    let mut resolved: HashMap<String, ResolvedSymbol> = HashMap::new();
    let mut errs: Vec<LinkError> = Vec::new();
    let mut cross_layer_links: Vec<CrossLayerLink> = Vec::new();
    let sf = &u.sf;

    // Version check: all imports must meet their minimum version. Only
    // L7 deps land in `linked` — `.march`/`.mtypes` files live in the
    // separate `archs`/`vocabs` registries and are never imported via
    // `Depends on` in v1.
    for (i, imp) in u.imports.iter().enumerate() {
        if let Some(dep) = linked.get(&imp.spec_id) {
            let dep_version = dep.sf.version.unwrap_or(0);
            if dep_version < imp.min_version {
                errs.push(LinkError {
                    spec_id: u.spec_id.clone(),
                    line: sf.deps[i].pos.line,
                    severity: Severity::Error,
                    code: FindingCode::SpecConstraintVersionMismatch,
                    message: format!(
                        "import {} requires version >= {}, got {}",
                        imp.spec_id, imp.min_version, dep_version
                    ),
                    range: Range::default(),
                    hint: None,
                });
            }
        }
    }

    // Build scope: own exports + inherited from extends chain.
    struct ScopeEntry {
        origin: SpecId,
        entry: DefineEntry,
    }
    let mut scope: HashMap<String, ScopeEntry> = HashMap::new();
    for (name, entry) in &u.exports {
        scope.insert(
            name.clone(),
            ScopeEntry {
                origin: u.spec_id.clone(),
                entry: entry.clone(),
            },
        );
    }

    if !u.extends_id.is_empty() {
        // `extends` is L7-only — only the `specs` registry holds parents.
        if let Some(parent) = linked.get(&u.extends_id) {
            let parent_version = parent.sf.version.unwrap_or(0);
            if u.extends_min_version > 0 && parent_version < u.extends_min_version {
                errs.push(LinkError {
                    spec_id: u.spec_id.clone(),
                    line: sf.extends.as_ref().map_or(0, |c| c.pos.line),
                    severity: Severity::Error,
                    code: FindingCode::SpecConstraintVersionMismatch,
                    message: format!(
                        "extends {} requires version >= {}, got {}",
                        u.extends_id, u.extends_min_version, parent_version
                    ),
                    range: Range::default(),
                    hint: None,
                });
            }
            // Merge parent exports into scope (child shadows parent).
            for (name, entry) in &parent.exports {
                if !scope.contains_key(name) {
                    let origin = parent
                        .resolved()
                        .get(name)
                        .map(|sym| sym.origin.clone())
                        .unwrap_or_else(|| parent.spec_id.clone());
                    scope.insert(
                        name.clone(),
                        ScopeEntry {
                            origin,
                            entry: entry.clone(),
                        },
                    );
                }
            }
        }
    }

    // Propagate inherited terms into u.exports so grandchild specs see the full chain.
    let inherited: Vec<(String, DefineEntry)> = scope
        .iter()
        .filter(|(name, _)| !u.exports.contains_key(*name))
        .map(|(name, se)| (name.clone(), se.entry.clone()))
        .collect();
    for (name, entry) in inherited {
        u.exports.insert(name, entry);
    }

    // R24: line-level `uses { kind:name, ... } from <spec-id>` statements
    // contribute a flat name-to-target table. Pre-scan emits invalid-kind,
    // name-collision, and reserved-prefix-collision findings.
    let uses_ctx = scan_uses_statements(&sf.uses, &u.spec_id);
    errs.extend(uses_ctx.pre_findings.iter().cloned());

    // Track which placeholder occurrences we've already emitted
    // CrossLayerLink entries for (dedupe by name+pos to keep the link
    // set stable across re-runs while still permitting one link per
    // distinct surface site).
    let mut emitted_link_keys: HashSet<(String, usize, usize)> = HashSet::new();

    // Resolve every placeholder occurrence per R11. Iteration order is
    // document order so emitted findings have stable line numbers.
    for (ph, ph_pos) in collect_placeholder_occurrences(sf) {
        let segments: Vec<String> = ph.split('.').map(|s| s.to_string()).collect();
        if segments.is_empty() {
            continue;
        }
        let first = &segments[0];

        // ── R11 Step 0: reserved_prefix_first ────────────────────────
        // If the first segment is a reserved-constraint-key prefix
        // (`success` / `invariant`), the placeholder is ALWAYS a
        // reserved reference. Skip resolution entirely per R11
        // `reserved_prefix_first` and R17
        // `invariant.reserved_prefix_protected`. The existing
        // `check_reserved_constraint_prefixes` per-file validator
        // owns the validation of these references; we just leave
        // them unresolved here.
        if is_reserved_alias_prefix(first) {
            continue;
        }

        // ── R24: uses-table lookup ───────────────────────────────────
        // A `uses { kind:Name, ... } from <spec-id>` statement makes
        // `Name` a direct cross-layer reference. When the imported
        // entity's kind has a matching `CrossLayerTargetKind` variant
        // (Component, Connection, Domain, EdgeType), emit a
        // `CrossLayerLink` so the resolution lands in the corpus's
        // cross_layer_links Vec per R19 `cross_layer_link_emission`.
        // For kinds without a target-kind variant (rule, define, spec),
        // record the dedupe key so `check_placeholders` skips it.
        if let Some((source_spec_id, uses_kind, _)) = uses_ctx.names.get(first).cloned() {
            let dedupe_key = (ph.clone(), ph_pos.line, ph_pos.col);
            if !emitted_link_keys.insert(dedupe_key) {
                continue;
            }
            let dotted_after = segments[1..].to_vec();
            let target_kind = match uses_kind {
                UsesKind::Component => Some(CrossLayerTargetKind::Component(
                    source_spec_id.clone(),
                    first.clone(),
                )),
                UsesKind::Edge => Some(CrossLayerTargetKind::Connection(
                    source_spec_id.clone(),
                    first.clone(),
                )),
                UsesKind::Spec => Some(CrossLayerTargetKind::Domain(source_spec_id.clone())),
                UsesKind::EdgeType => Some(CrossLayerTargetKind::EdgeType(
                    source_spec_id.clone(),
                    first.clone(),
                )),
                UsesKind::Rule | UsesKind::Define | UsesKind::Unknown(_) => None,
            };
            if let Some(target_kind) = target_kind {
                cross_layer_links.push(CrossLayerLink {
                    importing_spec_id: u.spec_id.clone(),
                    alias: first.clone(),
                    dotted_path: dotted_after,
                    target_kind,
                    pos: ph_pos.clone(),
                });
            }
            continue;
        }

        // ── R11 Step 2: resolution_precedence_fallback ───────────────
        // Fall through to the legacy local Define / extends-chain /
        // imported-spec-exports lookup.
        if let Some((prefix, term)) = ph.split_once('.') {
            // Dotted reference: {prefix.term}. Only L7 deps carry an
            // `exports` map; the homogeneous `specs` registry refuses
            // anything else by typing.
            for imp in &u.imports {
                if imp.spec_id.as_str() != prefix {
                    continue;
                }
                if let Some(dep) = linked.get(&imp.spec_id) {
                    if let Some(entry) = dep.exports.get(term) {
                        if is_exported_spec(dep, term) {
                            resolved.insert(
                                ph.clone(),
                                ResolvedSymbol {
                                    origin: imp.spec_id.clone(),
                                    entry: entry.clone(),
                                },
                            );
                        }
                    }
                }
                break;
            }
            continue;
        }
        // Local + inherited scope (child shadows parent).
        if let Some(se) = scope.get(&ph) {
            resolved.insert(
                ph.clone(),
                ResolvedSymbol {
                    origin: se.origin.clone(),
                    entry: se.entry.clone(),
                },
            );
            continue;
        }
        // Imported spec exports (search in import order), with export filtering.
        for imp in &u.imports {
            if let Some(dep) = linked.get(&imp.spec_id) {
                if let Some(entry) = dep.exports.get(&ph) {
                    if is_exported_spec(dep, &ph) {
                        resolved.insert(
                            ph.clone(),
                            ResolvedSymbol {
                                origin: imp.spec_id.clone(),
                                entry: entry.clone(),
                            },
                        );
                        break;
                    }
                }
            }
        }
    }

    // mast/3 Phase 4a (PR10b): every `uses { component:X } from <domain>`
    // import is itself the attachment-scope declaration — the `uses` import
    // is the mechanism that supersedes the retired `attached_to:` header.
    // Emit one Component `CrossLayerLink` per imported component so the
    // corpus surfaces the attachment set off `uses` alone (independent of
    // whether a `{alias.Component}` placeholder references it). This also
    // makes an attachment-providing import structurally "used", so it never
    // appears as a dangling/unused alias. Dedupe by resolved
    // (domain, component) so a placeholder reference above and the import
    // here do not double-emit the same component target.
    let mut emitted_component_targets: HashSet<(SpecId, String)> = cross_layer_links
        .iter()
        .filter_map(|l| match &l.target_kind {
            CrossLayerTargetKind::Component(d, n) => Some((d.clone(), n.clone())),
            _ => None,
        })
        .collect();
    for stmt in &sf.uses {
        let from = SpecId::new(stmt.from.clone());
        let Some(arch_id) = unlinked_archs.keys().find(|k| k.as_str() == from.as_str()) else {
            // Not an L6 domain — non-component imports (rule/define/spec or
            // imports of other .mspec exports) are handled elsewhere; a
            // genuinely undeclared `from` surfaces via other verifiers.
            continue;
        };
        let arch_id = arch_id.clone();
        let arch = &unlinked_archs[&arch_id];
        for entry in &stmt.entries {
            if entry.kind != UsesKind::Component {
                continue;
            }
            // Resolve the imported component against the source domain's
            // `.march` via the shared dotted-path resolver (lang-march R19
            // `dotted_path_lookup`). An import naming a component that does
            // not exist in the target domain's exported set is an Error — it
            // would otherwise be silently accepted and any
            // `{domain.GhostComp}` placeholder referencing it would slip
            // through unflagged. No other pass covers this case.
            let component_name = entry.name.clone();
            match resolve_dotted_in_march(&arch_id, arch, std::slice::from_ref(&component_name)) {
                Ok(CrossLayerTargetKind::Component(_, _)) => {}
                _ => {
                    errs.push(LinkError {
                        spec_id: u.spec_id.clone(),
                        line: entry.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::UnresolvedCrossLayerImport,
                        message: format!(
                            "uses import {:?} from {:?}: component does not exist in that domain",
                            entry.name,
                            arch_id.as_str()
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
            }
            let key = (arch_id.clone(), entry.name.clone());
            if !emitted_component_targets.insert(key) {
                continue;
            }
            // Emit with the `<domain>.<Component>` alias/dotted_path shape
            // (alias = source domain, dotted_path = [component]) — identical
            // to the form the retired `attached_to:` resolver produced. This
            // lets `verify_unresolved_refs` treat a dotted
            // `{domain.Component}` placeholder in rule/Define text as resolved
            // (it joins alias + dotted_path into the cross-layer-resolved key),
            // so dropping `attached_to:` does not orphan those placeholders.
            // The `resolved_node_id` the store derives is unchanged, so the
            // attachment-set projection is identical.
            cross_layer_links.push(CrossLayerLink {
                importing_spec_id: u.spec_id.clone(),
                alias: arch_id.as_str().to_string(),
                dotted_path: vec![entry.name.clone()],
                target_kind: CrossLayerTargetKind::Component(arch_id.clone(), entry.name.clone()),
                pos: entry.pos.clone(),
            });
        }
    }

    // mast/3 Phase 4a: the `attached_to:` header is retired. Its former
    // resolution loop (which emitted cross-layer links from header values)
    // is deleted — attachment now derives entirely from the `uses` imports
    // resolved above. A residual `attached_to:` header is surfaced by the
    // per-file `imports/attached-to-deprecated` warning, not resolved here.

    (resolved, errs, cross_layer_links)
}

// ── Wave B2: L6 (`.march`) cross-domain resolver ────────────────────────────
//
// `.march` files emit cross-domain references via `uses { ... } from <id>`
// statements and via each Component's `expose:` raw strings:
//
//   * `expose: OtherComponent.port_name` — local-domain reference to a
//     sibling Component in the same `.march` file.
//
// Local refs are validated against `arch.mf.components`. Edge-type
// declarations on the file's Edges block emit `edge-type-undeclared`
// when their referenced type isn't declared in any project `.mtypes`
// (R12 `edge_type_undeclared_warning`).

fn verify_composes_cycles(arch: &Arch<Parsed>, local_components: &HashSet<&str>) -> Vec<LinkError> {
    // FIX (adversarial-input hardening): an explicit work-stack DFS replaces
    // the prior recursive `visit`. A linear `composes:` chain of N components
    // recursed N frames deep, so an N≈30k chain blew the native stack and
    // SIGABRT'd the linter. The iterative form is O(V+E) in heap, never the
    // call stack, so `mast lint ci .` cannot be crashed by a deep chain.
    //
    // Coloring is unchanged: 0 = white (unvisited), 1 = gray (on the current
    // DFS path), 2 = black (fully explored). A back-edge to a gray node is a
    // cycle (`composes/cycle`, Error). To detect that, the node is pushed as a
    // gray "enter" frame, then its children are pushed; a sentinel "exit"
    // frame (handled when we revisit the node already gray) flips it to black
    // after all descendants are done — same pre/post order as the recursion.
    enum Frame<'a> {
        Enter(&'a str),
        Exit(&'a str),
    }

    let mut errs = Vec::new();
    let mut state: HashMap<&str, u8> = HashMap::new();
    let mut roots: Vec<&str> = arch.mf.components.iter().map(|c| c.name.as_str()).collect();
    roots.sort_unstable();

    let mut stack: Vec<Frame> = Vec::new();
    for root in roots.into_iter().rev() {
        stack.push(Frame::Enter(root));
    }

    while let Some(frame) = stack.pop() {
        match frame {
            Frame::Exit(name) => {
                state.insert(name, 2);
            }
            Frame::Enter(name) => {
                // Skip nodes already fully explored or currently on the path
                // (a node can be queued more than once by distinct parents).
                if state.get(name).copied().unwrap_or(0) != 0 {
                    continue;
                }
                state.insert(name, 1);
                // Schedule the post-visit that flips this node to black.
                stack.push(Frame::Exit(name));
                let Some(component) = arch.mf.components.iter().find(|c| c.name == name) else {
                    // Unknown component: nothing to recurse into; the Exit
                    // frame above will mark it black.
                    continue;
                };
                let mut children: Vec<&str> = component
                    .composes
                    .iter()
                    .map(|r| r.as_str())
                    .filter(|child| *child != name && local_components.contains(*child))
                    .collect();
                children.sort_unstable();
                // Push in reverse so popping preserves sorted (deterministic)
                // visitation order, matching the prior recursion.
                for child in children.into_iter().rev() {
                    match state.get(child).copied().unwrap_or(0) {
                        1 => errs.push(LinkError {
                            spec_id: arch.spec_id.clone(),
                            line: component.pos.line,
                            severity: Severity::Error,
                            code: FindingCode::ComposesCycle,
                            message: format!(
                                "component {:?}: composes cycle reaches {:?}",
                                component.name, child
                            ),
                            range: Range::default(),
                            hint: None,
                        }),
                        0 => stack.push(Frame::Enter(child)),
                        _ => {}
                    }
                }
            }
        }
    }
    errs
}

/// Resolves an `.march` file's `uses` statements, its Component
/// `expose:` strings, and its EdgeDecl entries. Emits per-edge
/// `edge-type-undeclared` warnings.
fn resolve_arch(
    arch: &Arch<Parsed>,
    unlinked_archs: &HashMap<SpecId, Arch<Parsed>>,
    unlinked_vocabs: &HashMap<SpecId, Vocab<Parsed>>,
) -> (Vec<LinkError>, Vec<CrossLayerLink>) {
    let mut errs: Vec<LinkError> = Vec::new();
    let mut cross_layer_links: Vec<CrossLayerLink> = Vec::new();
    // R24: walk `uses` statements; pre-scan emits invalid-kind,
    // name-collision, and reserved-prefix-collision findings.
    let uses_ctx = scan_uses_statements(&arch.mf.uses, &arch.spec_id);
    errs.extend(uses_ctx.pre_findings.iter().cloned());

    // Duplicate component names within one `.march` file. The corpus vertex
    // set must be well-defined: a duplicate name makes `iter().find(|c| ...)`
    // silently bind to the first declaration, masking the dup and yielding
    // misleading downstream port errors. Flag the second (and later)
    // occurrence at Error severity. `seen_components` tracks first-seen names
    // in declaration order for deterministic output.
    {
        let mut seen_components: HashSet<&str> = HashSet::new();
        for component in &arch.mf.components {
            if !seen_components.insert(component.name.as_str()) {
                errs.push(LinkError {
                    spec_id: arch.spec_id.clone(),
                    line: component.pos.line,
                    severity: Severity::Error,
                    code: FindingCode::DuplicateComponentName,
                    message: format!("duplicate component name {:?}", component.name),
                    range: Range::default(),
                    hint: None,
                });
            }
        }
    }

    // Duplicate edge IDs within one `.march` file (lang-march R7
    // `edge_id_uniqueness_local`, enforced by the linker NOT the parser), and
    // self-connection edges (same component on both endpoints) — a modeling
    // smell parallel to a `composes:` self-reference, flagged at Error.
    {
        let mut seen_edges: HashSet<&str> = HashSet::new();
        for edge in &arch.mf.edges {
            if !edge.id.is_empty() && !seen_edges.insert(edge.id.as_str()) {
                errs.push(LinkError {
                    spec_id: arch.spec_id.clone(),
                    line: edge.pos.line,
                    severity: Severity::Error,
                    code: FindingCode::DuplicateEdgeId,
                    message: format!("duplicate edge id {:?}", edge.id),
                    range: Range::default(),
                    hint: None,
                });
            }
            if !edge.from.is_empty() && edge.from == edge.to {
                errs.push(LinkError {
                    spec_id: arch.spec_id.clone(),
                    line: edge.pos.line,
                    severity: Severity::Error,
                    code: FindingCode::ConnectsSelfReference,
                    message: format!(
                        "edge {:?}: self-connection {:?} -[..]-> {:?}",
                        edge.id, edge.from, edge.to
                    ),
                    range: Range::default(),
                    hint: None,
                });
            }
        }
    }

    let known_component_types: HashSet<&str> = unlinked_vocabs
        .values()
        .flat_map(|v| v.mf.component_types.iter().map(|ct| ct.name.as_str()))
        .collect();
    for component in &arch.mf.components {
        if !component.component_kind.is_generic()
            && !known_component_types.contains(component.component_kind.as_str())
        {
            errs.push(LinkError {
                spec_id: arch.spec_id.clone(),
                line: component.pos.line,
                severity: Severity::Warning,
                code: FindingCode::ComponentTypeUndeclared,
                message: format!(
                    "component {:?}: component-type {:?} not declared by any .mtypes file",
                    component.name,
                    component.component_kind.as_str()
                ),
                range: Range::default(),
                hint: None,
            });
        }
    }

    let local_components: HashSet<&str> =
        arch.mf.components.iter().map(|c| c.name.as_str()).collect();
    for component in &arch.mf.components {
        for composed in &component.composes {
            let name = composed.as_str();
            if name == component.name {
                errs.push(LinkError {
                    spec_id: arch.spec_id.clone(),
                    line: component.pos.line,
                    severity: Severity::Error,
                    code: FindingCode::ComposesSelfReference,
                    message: format!(
                        "component {:?}: composes self-reference {:?}",
                        component.name, name
                    ),
                    range: Range::default(),
                    hint: None,
                });
                continue;
            }
            if local_components.contains(name) {
                continue;
            }
            let imported_as_component = uses_ctx
                .names
                .get(name)
                .is_some_and(|(_, kind, _)| kind == &UsesKind::Component);
            if !imported_as_component {
                errs.push(LinkError {
                    spec_id: arch.spec_id.clone(),
                    line: component.pos.line,
                    severity: Severity::Error,
                    code: FindingCode::ComposesUnresolved,
                    message: format!(
                        "component {:?}: composes entry {:?} is not a local component or imported component",
                        component.name, name
                    ),
                    range: Range::default(),
                    hint: None,
                });
            }
        }
    }

    errs.extend(verify_composes_cycles(arch, &local_components));

    // Walk each Component's `expose:` raw strings. Two supported shapes:
    //   1. Local-domain `OtherComponent.port_name` — target lives in this
    //      `.march` file.
    //   2. Cross-domain `ImportedComponent.port_name` — the first segment
    //      matches a `uses { component:X, ... } from <domain>` entry; the
    //      target lives in the source domain's `.march` file. The
    //      resolver emits a `CrossLayerLink` so the L6 store ingest path
    //      can project an intra-layer Exposes edge crossing the domain
    //      boundary per `lang-march` R13 `exposes_emission` cross-domain.
    for component in &arch.mf.components {
        for expose in &component.exposes {
            let segments: Vec<&str> = expose.split('.').collect();
            if segments.is_empty() || segments.iter().any(|s| s.is_empty()) {
                continue;
            }
            if segments.len() < 2 {
                continue;
            }
            let comp_name = segments[0];
            let port_name = segments[1];
            // Cross-domain via `uses { component:X } from <domain>`.
            if let Some((source_spec_id, UsesKind::Component, _)) =
                uses_ctx.names.get(comp_name).cloned()
            {
                let target_arch = unlinked_archs.get(&source_spec_id);
                let target_comp =
                    target_arch.and_then(|a| a.mf.components.iter().find(|c| c.name == comp_name));
                match target_comp {
                    Some(t) if t.ports.iter().any(|p| p == port_name) => {
                        cross_layer_links.push(CrossLayerLink {
                            importing_spec_id: arch.spec_id.clone(),
                            alias: comp_name.to_string(),
                            dotted_path: segments[1..].iter().map(|s| s.to_string()).collect(),
                            target_kind: CrossLayerTargetKind::Component(
                                source_spec_id.clone(),
                                comp_name.to_string(),
                            ),
                            pos: component.pos.clone(),
                        });
                    }
                    Some(_) => {
                        errs.push(LinkError {
                            spec_id: arch.spec_id.clone(),
                            line: component.pos.line,
                            severity: Severity::Error,
                            code: FindingCode::UndeclaredImport,
                            message: format!(
                                "expose value {:?} on component {}: port {:?} not found on cross-domain component {}.{}",
                                expose, component.name, port_name, source_spec_id.as_str(), comp_name
                            ),
                            range: Range::default(),
                            hint: None,
                        });
                    }
                    None => {
                        errs.push(LinkError {
                            spec_id: arch.spec_id.clone(),
                            line: component.pos.line,
                            severity: Severity::Error,
                            code: FindingCode::UndeclaredImport,
                            message: format!(
                                "expose value {:?} on component {}: cross-domain component {}.{} not found",
                                expose, component.name, source_spec_id.as_str(), comp_name
                            ),
                            range: Range::default(),
                            hint: None,
                        });
                    }
                }
                continue;
            }
            // Local-domain: validate the target Component and port exist
            // in this file.
            if let Some(target) = arch.mf.components.iter().find(|c| c.name == comp_name) {
                if !target.ports.iter().any(|p| p == port_name) {
                    errs.push(LinkError {
                        spec_id: arch.spec_id.clone(),
                        line: component.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::UndeclaredImport,
                        message: format!(
                            "expose value {:?} on component {}: port {:?} not found on local component {:?}",
                            expose, component.name, port_name, comp_name
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                }
            } else {
                errs.push(LinkError {
                    spec_id: arch.spec_id.clone(),
                    line: component.pos.line,
                    severity: Severity::Error,
                    code: FindingCode::UndeclaredImport,
                    message: format!(
                        "expose value {:?} on component {}: no local component named {:?}",
                        expose, component.name, comp_name
                    ),
                    range: Range::default(),
                    hint: None,
                });
            }
        }
    }

    // Validate every Edges-block endpoint (from / to) against local
    // components. Bare identifiers MUST name a Component declared in
    // this file OR a name imported via `uses { component:X, ... }`.
    for edge in &arch.mf.edges {
        for (label, endpoint) in [("from", edge.from.as_str()), ("to", edge.to.as_str())] {
            if endpoint.is_empty() {
                continue;
            }
            if !arch.mf.components.iter().any(|c| c.name == endpoint) {
                // `lang-march` R24: an edge endpoint may also be a name
                // imported via `uses { component:X, ... } from <id>`.
                // The endpoint resolves to the target spec's component.
                // ONLY entries whose stored kind is `component` qualify
                // — `define`, `edge`, `rule`, etc. are not valid edge
                // endpoints.
                let imported_as_component = uses_ctx
                    .names
                    .get(endpoint)
                    .is_some_and(|(_, kind, _)| kind == &UsesKind::Component);
                if !imported_as_component {
                    errs.push(LinkError {
                        spec_id: arch.spec_id.clone(),
                        line: edge.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::UndeclaredImport,
                        message: format!(
                            "edge {} endpoint {:?}: no local component named {:?} ({})",
                            edge.id, endpoint, endpoint, label
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                }
            }
        }
    }

    // ── R12 / R7 / R16: edge-type-undeclared ─────────────────────────
    // The project's `.mtypes` (at most one per R9) is the registry of
    // declared edge-type names. The default-edge-type fallback (R16
    // `default_edge_type_missing`) is its `default-edge-type:` header
    // field. Walk each EdgeDecl in this .march file:
    //   * `edge_type: Some(name)` -> verify `name` exists in some
    //     .mtypes vocab.
    //   * `edge_type: None` (empty brackets `-[]->`) -> verify the
    //     project declares `default-edge-type:`.
    let known_edge_types: HashSet<&str> = unlinked_vocabs
        .values()
        .flat_map(|v| v.mf.edge_types.iter().map(|et| et.name.as_str()))
        .collect();
    let has_default_edge_type = unlinked_vocabs
        .values()
        .any(|v| header_value(&v.mf.header_fields, "default-edge-type").is_some());
    // Foreign-blind eval P4: the hint must let the reader choose between the
    // two remedies without guessing — list what IS declared (the .mtypes
    // vocabulary is in scope right here) and name both fixes.
    let declared_edge_types: Vec<&str> = {
        let mut v: Vec<&str> = known_edge_types.iter().copied().collect();
        v.sort_unstable();
        v
    };
    for edge in &arch.mf.edges {
        match &edge.edge_type {
            Some(name) => {
                if !known_edge_types.contains(name.as_str()) {
                    let hint = if declared_edge_types.is_empty() {
                        format!(
                            "no .mtypes file declares any edge-types yet; add an 'edge-type {}' entry to a .mtypes file to introduce the vocabulary",
                            name
                        )
                    } else {
                        format!(
                            "declared edge-types: {}; repoint the edge to one of these if it fits the real transport, or add an 'edge-type {}' entry to the .mtypes file if the vocabulary is genuinely missing it",
                            declared_edge_types.join(", "),
                            name
                        )
                    };
                    errs.push(LinkError {
                        spec_id: arch.spec_id.clone(),
                        line: edge.pos.line,
                        severity: Severity::Warning,
                        code: FindingCode::EdgeTypeUndeclared,
                        message: format!(
                            "edge {:?}: edge-type {:?} not declared by any .mtypes file",
                            edge.id, name
                        ),
                        range: Range::default(),
                        hint: Some(hint),
                    });
                }
            }
            None => {
                if !has_default_edge_type {
                    errs.push(LinkError {
                        spec_id: arch.spec_id.clone(),
                        line: edge.pos.line,
                        severity: Severity::Warning,
                        code: FindingCode::EdgeTypeUndeclared,
                        message: format!(
                            "edge {:?}: empty bracket -[]-> requires a .mtypes default-edge-type: declaration",
                            edge.id
                        ),
                        range: Range::default(),
                        hint: Some(if declared_edge_types.is_empty() {
                            "type the edge explicitly with -[SomeType]-> and declare it in a .mtypes file, or add a 'default-edge-type:' header there".to_string()
                        } else {
                            format!(
                                "declared edge-types: {}; type the edge explicitly with one of these (-[Name]->), or add a 'default-edge-type:' header to the .mtypes file",
                                declared_edge_types.join(", ")
                            )
                        }),
                    });
                }
            }
        }
    }

    (errs, cross_layer_links)
}

// ── Wave B2: L5 (`.mtypes`) resolver pass ────────────────────────────────────
//
// `.mtypes` files declare the edge-type vocabulary; in v1 they don't
// host placeholder-bearing rule text or `expose:` references that
// need cross-layer resolution. The resolver still scans `uses`
// statements so unknown-kind / name-collision findings are emitted
// consistently across all three file kinds.

/// Minimal `.mtypes` resolver pass: emits the `uses` statement
/// pre-scan findings.
fn resolve_vocab(vocab: &Vocab<Parsed>) -> Vec<LinkError> {
    let mut errs: Vec<LinkError> = Vec::new();
    // R24: scan `uses` statements for kind/collision findings.
    let uses_ctx = scan_uses_statements(&vocab.mf.uses, &vocab.spec_id);
    errs.extend(uses_ctx.pre_findings.iter().cloned());
    errs
}

// ── verify phase ───────────────────────────────────────────────────────────────

// ── LinkVerifier trait + registry (M12 / synthesis-notes.md §6.1 Move 8) ───
//
// **Why this exists.** The pre-M12 verify phase was 8 free functions with
// **inconsistent signatures** — three took only `&SpecGraph`, two took
// `(&SpecGraph, &Schema)`, one took `(&targets, &g)`, one took
// `(&targets, &references, &g)`, one took `(&g, dir)`. `verify_graph_pure`
// hand-rolled the 8 calls in order, building the `(targets, references)`
// indices inline mid-loop. Per §6.1 Move 8, the trait collapses the
// inconsistent surface to a single `fn verify(&self, ctx: &VerifyCtx<'_>)`,
// builds the indices once *outside* the dispatch loop, and makes "verifier
// added but the indices never built" structurally impossible.
//
// **Trait shape.** `fn verify(&self, ctx)` is uniform across all 8 verifiers
// even though only some of them consult `ctx.schema`, `ctx.targets_idx`, or
// `ctx.references_idx`. The verifiers that don't need a given field simply
// ignore it — uniformity is the point of the trait. Without it, each
// verifier would need its own signature and the registry would degenerate
// back into a sequence of hand-rolled calls. `Send + Sync` enables the
// `&'static dyn LinkVerifier` references in `LINK_VERIFIERS` to live in
// static storage and be shared across threads.
//
// **`&[&dyn LinkVerifier]` storage.** Each verifier is a zero-sized unit
// struct, so `&VerifyMissingDeps` is a free `'static` reference — no heap
// allocation. `&[Box<dyn LinkVerifier>]` would force a heap-allocated
// `Vec<Box<...>>` initializer (which `static` cannot hold). The
// slice-of-trait-object-refs shape keeps the registry constant-time,
// zero-allocation, and inspectable. This mirrors M11's `CORE_VALIDATORS`.
//
// **Order is load-bearing.** R14 byte-parity depends on the per-spec
// `LinkError` order. `LINK_VERIFIERS` preserves the legacy 8-call order
// verbatim — adding a 9th verifier must be appended (not inserted) unless
// explicitly intended as a reordering. The first 7 entries are the "pure"
// verifiers (no filesystem access), and the 8th (`VerifyFileRefPaths`) is
// the lone IO-touching pass — `verify_graph_pure` slices `[..7]` to keep
// the pure-only entry point IO-free.
//
// **Build-indices-once perf win.** The legacy `verify_graph_pure` built
// `(targets, references)` indices via `build_file_index(g)` at one point
// in the loop, after the four `(g)`/`(g, schema)`-only verifiers had
// already run. The new shape builds the indices once at the top of
// `verify_graph` / `verify_graph_pure` and threads them through `VerifyCtx`
// to every verifier — net wash for the four verifiers that don't consult
// them, and a structurally-cheaper hot loop for any future verifier that
// does (no risk of a per-verifier rebuild slipping in).

/// Shared context for all link-phase verifiers. Built once at the top of
/// [`verify_graph`] (or [`verify_graph_pure`]) and passed by reference to
/// every verifier in [`LINK_VERIFIERS`].
///
/// Fields are populated unconditionally; verifiers that don't consult a
/// given field simply ignore it. Uniformity is the trait's purpose.
#[allow(private_interfaces)]
pub struct VerifyCtx<'a> {
    /// The fully-resolved spec graph (post topo-sort, post resolve).
    pub graph: &'a SpecGraph,
    /// The active schema (core + extension fields).
    pub schema: &'a schema::Schema,
    /// Project root used by IO-touching verifiers to resolve `@file=`
    /// paths. Pure verifiers ignore this field.
    pub root: &'a std::path::Path,
    /// Per-file → set-of-spec-ids index over `Targets`. Built once via
    /// [`build_file_index`].
    pub targets_idx: &'a HashMap<String, HashSet<SpecId>>,
    /// Per-file → set-of-spec-ids index over `References`. Built once via
    /// [`build_file_index`].
    pub references_idx: &'a HashMap<String, HashSet<SpecId>>,
    /// Transient governance index built once at verify-phase start.
    /// Populated when the corpus contains `.march` files with governance
    /// headers; absent (empty default) otherwise.
    /// Per gov-linker-verify R1, R6: lives in VerifyCtx, never persisted.
    pub governance_idx: &'a gov_verify::GovernanceIndex,
}

/// One verify-phase pass. Each implementation runs over a shared
/// [`VerifyCtx`] and returns its findings.
///
/// Verifiers are registered in [`LINK_VERIFIERS`]. Adding a 9th verifier
/// is: (a) define a unit struct, (b) impl `LinkVerifier`, (c) append to
/// `LINK_VERIFIERS`. The compiler ensures the dispatch wires up; forgetting
/// to thread the indices into the registry becomes structurally impossible.
pub trait LinkVerifier: Send + Sync {
    /// Run the verifier against a shared context.
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError>;
    /// A stable identifier for tooling / per-verifier skip flags.
    fn name(&self) -> &'static str;
}

struct VerifyMissingDeps;
struct VerifySpecRefResolution;
struct VerifySpecConstraintResolution;
struct VerifyUnresolvedRefs;
struct VerifyTargetConflicts;
struct VerifyRefTargetOverlap;
struct VerifyShadowing;
struct VerifyComponentBindings;
struct VerifyFileRefPaths;
struct VerifyHeaderPaths;

impl LinkVerifier for VerifyMissingDeps {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        verify_missing_deps(ctx.graph)
    }
    fn name(&self) -> &'static str {
        "missing-deps"
    }
}

impl LinkVerifier for VerifySpecRefResolution {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        verify_spec_ref_resolution(ctx.graph, ctx.schema)
    }
    fn name(&self) -> &'static str {
        "spec-ref-resolution"
    }
}

impl LinkVerifier for VerifySpecConstraintResolution {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        verify_spec_constraint_resolution(ctx.graph, ctx.schema)
    }
    fn name(&self) -> &'static str {
        "spec-constraint-resolution"
    }
}

impl LinkVerifier for VerifyUnresolvedRefs {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        verify_unresolved_refs(ctx.graph)
    }
    fn name(&self) -> &'static str {
        "unresolved-refs"
    }
}

impl LinkVerifier for VerifyTargetConflicts {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        verify_target_conflicts(ctx.targets_idx, ctx.graph)
    }
    fn name(&self) -> &'static str {
        "target-conflicts"
    }
}

impl LinkVerifier for VerifyRefTargetOverlap {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        verify_ref_target_overlap(ctx.targets_idx, ctx.references_idx, ctx.graph)
    }
    fn name(&self) -> &'static str {
        "ref-target-overlap"
    }
}

impl LinkVerifier for VerifyShadowing {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        verify_shadowing(ctx.graph)
    }
    fn name(&self) -> &'static str {
        "shadowing"
    }
}

impl LinkVerifier for VerifyComponentBindings {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        verify_component_bindings(ctx.graph)
    }
    fn name(&self) -> &'static str {
        "component-bindings"
    }
}

impl LinkVerifier for VerifyFileRefPaths {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        let dir = ctx.root.to_str().unwrap_or("");
        verify_file_ref_paths(ctx.graph, dir)
    }
    fn name(&self) -> &'static str {
        "file-ref-paths"
    }
}

impl LinkVerifier for VerifyHeaderPaths {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        verify_header_paths(ctx.graph, ctx.root)
    }
    fn name(&self) -> &'static str {
        "header-paths"
    }
}

struct VerifyCites;

impl LinkVerifier for VerifyCites {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        verify_cite_checks(ctx.graph, ctx.root)
    }
    fn name(&self) -> &'static str {
        "cite-verify"
    }
}

/// `lang-march` R23 `edge_proof`: validate that every L6 edge declaration
/// carries either a `@file=...` source-link proof or a `note:`
/// justification. Combines a pure "unproven" check (warning when both
/// fields are absent) with IO-touching proof-file validation (mirrors
/// `VerifyFileRefPaths` for L7 References/Targets). Placed in the
/// IO-touching tail because the proof-file check reads files.
struct VerifyEdgeProofs;

impl LinkVerifier for VerifyEdgeProofs {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        let dir = ctx.root.to_str().unwrap_or("");
        verify_edge_proofs(ctx.graph, dir)
    }
    fn name(&self) -> &'static str {
        "edge-proofs"
    }
}

/// Governance verify entry (gov-linker-verify R16): one `LinkVerifier`
/// registered as the terminal entry in the verify sequence. Dispatches
/// internally to the four governance sub-checks.
///
/// Per gov-linker-verify R16: positioned after all existing verify checks so
/// all cross-spec resolution data is available. Per R15: fits within the
/// existing verify phase with no fourth phase.
struct VerifyGovernance;

impl LinkVerifier for VerifyGovernance {
    fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError> {
        gov_verify::verify_governance(ctx.governance_idx, ctx.graph, false)
    }
    fn name(&self) -> &'static str {
        "governance"
    }
}

/// The link-phase verifiers, in legacy dispatch order.
///
/// **Order is load-bearing**: R14 byte-parity depends on it. The first
/// `PURE_VERIFIER_COUNT` entries are pure (no filesystem access); entries
/// after that (`VerifyFileRefPaths`, `VerifyHeaderPaths`, `VerifyCites`,
/// `VerifyEdgeProofs`) are IO-touching. Pure callers slice
/// `[..PURE_VERIFIER_COUNT]` via [`verify_graph_pure`] to skip IO entries;
/// full callers go through [`verify_graph`] and run all of them.
/// `VerifyGovernance` is appended last among the pure verifiers per
/// gov-linker-verify R16.
pub static LINK_VERIFIERS: &[&dyn LinkVerifier] = &[
    &VerifyMissingDeps,
    &VerifySpecRefResolution,
    &VerifySpecConstraintResolution,
    &VerifyUnresolvedRefs,
    &VerifyTargetConflicts,
    &VerifyRefTargetOverlap,
    &VerifyShadowing,
    // mast/3 Phase 4b (PR11): pure — validates rule-chip component/edge
    // bindings against `uses` imports. Runs after shadowing, before
    // governance, so it stays inside the pure slice.
    &VerifyComponentBindings,
    // VerifyGovernance is pure (no I/O) and runs last among pure verifiers
    // per gov-linker-verify R16 (`last_in_sequence` among pure checks).
    // It MUST be inside the pure slice so that `verify_graph_pure` (used by
    // `check()` and `link_pure()`) executes governance sub-checks.
    &VerifyGovernance,
    // IO-touching verifiers follow — excluded by `verify_graph_pure`.
    &VerifyFileRefPaths,
    &VerifyHeaderPaths,
    &VerifyCites,
    &VerifyEdgeProofs,
];

/// Index of the first IO-touching verifier in [`LINK_VERIFIERS`]. Pure
/// callers iterate `&LINK_VERIFIERS[..PURE_VERIFIER_COUNT]`.
const PURE_VERIFIER_COUNT: usize = 9;

/// Full verifier composition: every verifier in [`LINK_VERIFIERS`],
/// including the IO-touching `verify_file_ref_paths`. Builds the
/// `(targets, references)` indices **once** at the top and threads them
/// through `VerifyCtx` to every verifier — no per-verifier rebuild.
///
/// Also builds the [`gov_verify::GovernanceIndex`] once at the start per
/// gov-linker-verify R1: it is transient and lives only in `VerifyCtx`.
pub fn verify_graph(
    graph: &SpecGraph,
    schema: &schema::Schema,
    root: &std::path::Path,
) -> Vec<LinkError> {
    let (targets_idx, references_idx) = build_file_index(graph);
    let governance_idx = gov_verify::GovernanceIndex::build(graph);
    let ctx = VerifyCtx {
        graph,
        schema,
        root,
        targets_idx: &targets_idx,
        references_idx: &references_idx,
        governance_idx: &governance_idx,
    };
    LINK_VERIFIERS.iter().flat_map(|v| v.verify(&ctx)).collect()
}

/// Pure verifier composition: every verifier in [`LINK_VERIFIERS`] except the
/// IO-touching ones (`verify_file_ref_paths` and `verify_cites`, which
/// loads the lockfile). Used by `link_from_unlinked_pure` and exported
/// indirectly via [`link_pure`].
///
/// **Per §1.6:** total over `(g, dir, schema)`; no filesystem access. The
/// `dir` argument is unused today (kept on the signature for symmetry with
/// the IO half and future verifiers that want to embed the path in
/// messages).
fn verify_graph_pure(g: &SpecGraph, dir: &str, s: &schema::Schema) -> Vec<LinkError> {
    let (targets_idx, references_idx) = build_file_index(g);
    let governance_idx = gov_verify::GovernanceIndex::build(g);
    let ctx = VerifyCtx {
        graph: g,
        schema: s,
        root: std::path::Path::new(dir),
        targets_idx: &targets_idx,
        references_idx: &references_idx,
        governance_idx: &governance_idx,
    };
    LINK_VERIFIERS[..PURE_VERIFIER_COUNT]
        .iter()
        .flat_map(|v| v.verify(&ctx))
        .collect()
}

fn verify_missing_deps(g: &SpecGraph) -> Vec<LinkError> {
    let mut errs = Vec::new();
    for (id, m) in &g.specs {
        // Wave B1.6: the `specs` registry is L7-only by typing. No
        // per-iter kind filter needed — every entry carries `imports` /
        // `extends_id`.
        for (i, imp) in m.imports.iter().enumerate() {
            if !g.specs.contains_key(&imp.spec_id) {
                errs.push(LinkError {
                    spec_id: id.clone(),
                    line: m.sf.deps[i].pos.line,
                    severity: Severity::Error,
                    code: FindingCode::UndeclaredImport,
                    message: format!("imports unknown spec {}", imp.spec_id),
                    // `diagnostic-surface` R1: anchor on the depended-on
                    // spec-id token in the `Depends on` entry.
                    range: m.sf.deps[i].spec_id_range.clone(),
                    hint: None,
                });
            }
        }
        if !m.extends_id.is_empty() && !g.specs.contains_key(&m.extends_id) {
            // `diagnostic-surface` R1: the parser does not yet thread a
            // dedicated extent for the `extends:` value token. The
            // header-field `key_range` is the best currently-available
            // anchor; widen to the value extent when that lands.
            let range =
                m.sf.header_fields
                    .iter()
                    .find(|hf| hf.key == "extends")
                    .map(|hf| hf.key_range.clone())
                    .unwrap_or_default();
            errs.push(LinkError {
                spec_id: id.clone(),
                line: m.sf.extends.as_ref().map_or(0, |c| c.pos.line),
                severity: Severity::Error,
                code: FindingCode::ExtendsUnknownSpec,
                message: format!("extends unknown spec {}", m.extends_id),
                range,
                hint: None,
            });
        }
    }
    errs
}

fn for_each_typed_header_field<F>(
    g: &SpecGraph,
    s: &schema::Schema,
    want: schema::FieldType,
    mut f: F,
) where
    F: FnMut(&SpecId, &schema::FieldDef, &mast_lang_ast::HeaderField, &str),
{
    let defs: HashMap<&str, &schema::FieldDef> = s
        .extension
        .iter()
        .filter(|def| def.field_type == want)
        .map(|def| (def.name.as_str(), def))
        .collect();
    if defs.is_empty() {
        return;
    }
    for (id, m) in &g.specs {
        // Wave B1.6: extension-field validators are L7-only. The
        // homogeneous `specs` registry refuses non-L7 entries by typing.
        for hf in &m.sf.header_fields {
            if let Some(def) = defs.get(hf.key.as_str()) {
                for v in split_for_cardinality(&hf.value, &def.cardinality) {
                    if v.is_empty() {
                        continue;
                    }
                    f(id, def, hf, v);
                }
            }
        }
    }
}

fn split_for_cardinality<'a>(value: &'a str, c: &schema::Cardinality) -> Vec<&'a str> {
    if *c != schema::Cardinality::Multiple {
        return vec![value.trim()];
    }
    value.split(',').map(|p| p.trim()).collect()
}

fn verify_spec_ref_resolution(g: &SpecGraph, s: &schema::Schema) -> Vec<LinkError> {
    let mut errs = Vec::new();
    for_each_typed_header_field(g, s, schema::FieldType::SpecRef, |id, def, hf, v| {
        if !g.specs.contains_key(v) {
            errs.push(LinkError {
                spec_id: id.clone(),
                line: hf.pos.line,
                severity: Severity::Error,
                code: FindingCode::UnresolvedSpecRef,
                message: format!(
                    "extension field {:?} references unknown spec {:?}",
                    def.name, v
                ),
                range: Range::default(),
                hint: None,
            });
        }
    });
    errs
}

/// Parses a spec-constraint value: `<identifier>` or `<identifier> >= <N>`.
/// Returns None if the format is invalid.
fn parse_spec_constraint(s: &str) -> Option<(String, Option<u32>)> {
    let s = s.trim();
    let bytes = s.as_bytes();
    if bytes.is_empty() || !bytes[0].is_ascii_lowercase() {
        return None;
    }
    let mut i = 1;
    while i < bytes.len()
        && (bytes[i].is_ascii_lowercase() || bytes[i].is_ascii_digit() || bytes[i] == b'-')
    {
        i += 1;
    }
    let spec_id = s[..i].to_string();
    let rest = s[i..].trim_start();
    if rest.is_empty() {
        if s[i..].trim().is_empty() {
            return Some((spec_id, None));
        }
        return None;
    }
    let rest = rest.strip_prefix(">=")?;
    let rest = rest.trim_start();
    if rest.is_empty() {
        return None;
    }
    // No leading zeros (except bare "0").
    let num_end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let num_str = &rest[..num_end];
    let after_num = rest[num_end..].trim();
    if !after_num.is_empty() || num_str.is_empty() {
        return None;
    }
    if num_str.len() > 1 && num_str.starts_with('0') {
        return None;
    }
    let num: u32 = num_str.parse().ok()?;
    Some((spec_id, Some(num)))
}

fn verify_spec_constraint_resolution(g: &SpecGraph, s: &schema::Schema) -> Vec<LinkError> {
    let mut errs = Vec::new();
    for_each_typed_header_field(g, s, schema::FieldType::SpecConstraint, |id, def, hf, v| {
        // Skip the core "extends" field — handled by verify_missing_deps + resolve_spec.
        if def.name == "extends" {
            return;
        }
        let parsed = match parse_spec_constraint(v) {
            Some(p) => p,
            None => return, // per-file lint already reported the syntax error
        };
        let dep = match g.specs.get(parsed.0.as_str()) {
            Some(d) => d,
            None => {
                errs.push(LinkError {
                    spec_id: id.clone(),
                    line: hf.pos.line,
                    severity: Severity::Error,
                    code: FindingCode::UnresolvedSpecConstraint,
                    message: format!(
                        "extension field {:?} references unknown spec {:?}",
                        def.name, parsed.0
                    ),
                    range: Range::default(),
                    hint: None,
                });
                return;
            }
        };
        if let Some(min_ver) = parsed.1 {
            let dep_version = dep.sf.version.unwrap_or(0);
            if dep_version < min_ver {
                errs.push(LinkError {
                    spec_id: id.clone(),
                    line: hf.pos.line,
                    severity: Severity::Error,
                    code: FindingCode::SpecConstraintVersionMismatch,
                    message: format!(
                        "extension field {:?} requires {} >= {}, got {}",
                        def.name, parsed.0, min_ver, dep_version
                    ),
                    range: Range::default(),
                    hint: None,
                });
            }
        }
    });
    errs
}

fn verify_unresolved_refs(g: &SpecGraph) -> Vec<LinkError> {
    let mut errs = Vec::new();
    // Build per-spec set of placeholder names that resolved via a cross-layer
    // link (`uses` statement). Resolver places these in
    // `g.cross_layer_links` rather than the per-spec `resolved` map, so
    // checking `resolved` alone reports successfully-resolved cross-layer
    // refs as unresolved.
    let mut cross_layer_resolved: HashMap<SpecId, HashSet<String>> = HashMap::new();
    for link in &g.cross_layer_links {
        let mut name = link.alias.clone();
        for seg in &link.dotted_path {
            name.push('.');
            name.push_str(seg);
        }
        cross_layer_resolved
            .entry(link.importing_spec_id.clone())
            .or_default()
            .insert(name);
    }
    // Sorted for determinism.
    let mut ids: Vec<&SpecId> = g.specs.keys().collect();
    ids.sort();
    for id in ids {
        // Wave B1.6: `.march`/`.mtypes` placeholder resolution is Wave B2's
        // scope; the L7 `specs` registry is homogeneous by typing.
        let m = &g.specs[id];
        let ph_lines = collect_all_placeholders_with_line(&m.sf);
        let empty = HashSet::new();
        let xlayer = cross_layer_resolved.get(id).unwrap_or(&empty);
        // `lang-march` R24: placeholders whose first segment is the name
        // of a `uses` entry resolve via the new shape — treat them as
        // resolved here so `verify_unresolved_refs` does not double-emit.
        let used_names: HashSet<&str> =
            m.sf.uses
                .iter()
                .flat_map(|u| u.entries.iter().map(|e| e.name.as_str()))
                .collect();
        let mut names: Vec<&String> = ph_lines.keys().collect();
        names.sort();
        for ph in names {
            if m.resolved().contains_key(ph) || xlayer.contains(ph) {
                continue;
            }
            let first = ph.split('.').next().unwrap_or(ph.as_str());
            if used_names.contains(first) {
                continue;
            }
            errs.push(LinkError {
                spec_id: id.clone(),
                line: ph_lines[ph],
                severity: Severity::Error,
                code: FindingCode::UnresolvedReference,
                message: format!("unresolved reference {{{}}}", ph),
                // `diagnostic-surface` R1: placeholder-token positions in
                // rule/segment text are not yet threaded by the parser;
                // anchor falls back to a point on `(ph_lines[ph], 0)` via
                // the `LinkError -> Result` projection.
                range: Range::default(),
                hint: None,
            });
        }
    }
    errs
}

fn build_file_index(
    g: &SpecGraph,
) -> (
    HashMap<String, HashSet<SpecId>>,
    HashMap<String, HashSet<SpecId>>,
) {
    let mut targets: HashMap<String, HashSet<SpecId>> = HashMap::new();
    let mut references: HashMap<String, HashSet<SpecId>> = HashMap::new();
    for (id, m) in &g.specs {
        // Wave B1.6: `.march`/`.mtypes` files do not carry
        // References/Targets blocks; the homogeneous `specs` registry
        // is L7-only by typing.
        for r in &m.sf.targets {
            let f = mast_lang_ast::file_ref_path(&r.file_ref).to_string();
            targets.entry(f).or_default().insert(id.clone());
        }
        for r in &m.sf.references {
            let f = mast_lang_ast::file_ref_path(&r.file_ref).to_string();
            references.entry(f).or_default().insert(id.clone());
        }
    }
    (targets, references)
}

fn target_entry_line(g: &SpecGraph, id: &SpecId, file: &str) -> usize {
    if let Some(m) = g.specs.get(id) {
        for t in &m.sf.targets {
            if mast_lang_ast::file_ref_path(&t.file_ref) == file {
                return t.pos.line;
            }
        }
    }
    0
}

/// `diagnostic-surface` R1 `range_threading`: source extent for the
/// Target entry that surfaced as the conflict anchor. Mirrors
/// `target_entry_line` but returns the entry's `symbol_range` so the
/// finding's `span` covers the offending `$symbol` token rather than a
/// point on column 0. Returns `Range::default()` when no entry matches.
fn target_entry_range(g: &SpecGraph, id: &SpecId, file: &str) -> Range {
    if let Some(m) = g.specs.get(id) {
        for t in &m.sf.targets {
            if mast_lang_ast::file_ref_path(&t.file_ref) == file {
                return t.symbol_range.clone();
            }
        }
    }
    Range::default()
}

// M7: typed projection of pairwise dependency suppression. Pre-fix
// `any_depends_on(g, &ids)` was a cluster-wide test — `true` if ANY pair in
// `ids` had a `Depends on` edge — and the entire warning was dropped on a
// single match. Result: `[a, b, c]` with only `b -> a` had ALL three escape
// the warning (including the unrelated `c`).
//
// Post-fix the suppression is per-pair: `SuppressedPair::ByDependency`
// classifies a single (from, to) pair as dropped; `NotSuppressed` keeps it.
// The cluster-vs-pair confusion is structurally impossible because the
// classifier accepts exactly two `SpecId`s.
#[derive(Debug, Clone, PartialEq, Eq)]
enum SuppressedPair {
    /// `from` declares `Depends on to` (or vice versa, when the rule is
    /// symmetric — see `classify_pair_symmetric`). The pair is filtered
    /// from the conflict cluster.
    #[allow(dead_code)]
    ByDependency { from: SpecId, to: SpecId },
    /// No `Depends on` edge between the pair — the conflict still warns.
    NotSuppressed,
}

/// Classifies a `(from, to)` pair under the symmetric rule used by
/// `verify_target_conflicts`: the pair is suppressed when EITHER `from`
/// depends on `to` OR `to` depends on `from`.
fn classify_pair_symmetric(g: &SpecGraph, from: &SpecId, to: &SpecId) -> SuppressedPair {
    if depends_on_one(g, from, to) {
        SuppressedPair::ByDependency {
            from: from.clone(),
            to: to.clone(),
        }
    } else if depends_on_one(g, to, from) {
        SuppressedPair::ByDependency {
            from: to.clone(),
            to: from.clone(),
        }
    } else {
        SuppressedPair::NotSuppressed
    }
}

/// Edge predicate: `from` directly `Depends on` `to`. Only L7 specs
/// carry `imports`; the L7 `specs` registry is homogeneous so the lookup
/// is a direct `.get`.
fn depends_on_one(g: &SpecGraph, from: &SpecId, to: &SpecId) -> bool {
    match g.specs.get(from) {
        Some(m) => m.imports.iter().any(|imp| &imp.spec_id == to),
        None => false,
    }
}

/// M7: filter a target-conflict cluster down to specs whose pairwise dep
/// edges DON'T suppress them. A spec `s` survives when at least one OTHER
/// cluster member has no dep edge with `s` in either direction. Specs whose
/// every pairing inside the cluster is suppressed are dropped — matching
/// the legacy "cluster-wide suppression" behavior for fully-connected
/// dep clusters, while preserving warnings for unrelated members like the
/// task-spec `c` in `[a, b, c]` with only `b -> a`.
fn filter_pairwise_unsuppressed(g: &SpecGraph, ids: &[SpecId]) -> Vec<SpecId> {
    let mut surviving: Vec<SpecId> = Vec::new();
    for s in ids {
        let mut has_unsuppressed_partner = false;
        for other in ids {
            if other == s {
                continue;
            }
            if matches!(
                classify_pair_symmetric(g, s, other),
                SuppressedPair::NotSuppressed
            ) {
                has_unsuppressed_partner = true;
                break;
            }
        }
        if has_unsuppressed_partner {
            surviving.push(s.clone());
        }
    }
    surviving
}

fn any_depends_on_from(g: &SpecGraph, from_id: &SpecId, target_ids: &[SpecId]) -> bool {
    if let Some(m) = g.specs.get(from_id) {
        let target_set: HashSet<&SpecId> = target_ids.iter().collect();
        for imp in &m.imports {
            if target_set.contains(&imp.spec_id) {
                return true;
            }
        }
    }
    false
}

/// Carries the dependency-set context every dep-suppressible verifier needs
/// at suppression time. `verify_target_conflicts` produces `(file, ids)` and
/// the suppression pass walks `g.specs[id].imports` to decide whether to drop.
/// `verify_ref_target_overlap` is structurally similar but with an asymmetric
/// `from -> targets` edge predicate.
///
/// **§1.2 / §2 Move 4:** the load-bearing improvement of M10 — instead of
/// substring-matching on `message` to identify which findings are
/// dep-suppressible, the post-pass matches on `code` directly. Adding a new
/// dep-suppressible verifier becomes a one-line `is_dependency_suppressible`
/// arm change; renaming a finding's wire message is a no-op for suppression.
struct DepSuppressContext {
    /// File path the finding is about (matches Go's substring path).
    file: String,
    /// The set of specs that produced the finding in scope. Suppressed when
    /// any of them `Depends on` another. For ref/target overlap this is the
    /// target set; the ref-from spec is `from`.
    ids: Vec<SpecId>,
    /// For ref/target overlap only: the ref-from spec ID. `None` for plain
    /// target-conflict suppression (where the symmetric `any_depends_on`
    /// rule is used).
    from: Option<SpecId>,
}

fn verify_target_conflicts(
    targets: &HashMap<String, HashSet<SpecId>>,
    g: &SpecGraph,
) -> Vec<LinkError> {
    // Bug 5a: conflicts are computed at file+fragment granularity, not
    // file-only. For each file, group the claiming specs by their fragment
    // (None = whole-file claim). Two specs conflict iff:
    //   • they share the same fragment (same granularity), OR
    //   • at least one of them has no fragment (whole-file claim, conflicts
    //     with everything on that file).
    // Fragment-scoped conflicts only involve the specs sharing that fragment
    // or overlapping with a whole-file claimant.
    let mut emissions: Vec<(LinkError, DepSuppressContext)> = Vec::new();
    // Sort file keys for deterministic output.
    let mut file_keys: Vec<&String> = targets.keys().collect();
    file_keys.sort();
    for file in file_keys {
        let id_set = &targets[file];
        if id_set.len() <= 1 {
            continue;
        }

        // T4.B: Pre-filter constitution-kind specs from the claimant set.
        let id_set_filtered: HashSet<SpecId> = id_set
            .iter()
            .filter(|id| {
                g.specs
                    .get(*id)
                    .map(|m| {
                        !matches!(
                            mast_lang_ast::SpecKind::from_spec(&m.sf.header_fields).effective(),
                            mast_lang_ast::SpecKind::Constitution
                        )
                    })
                    .unwrap_or(true)
            })
            .cloned()
            .collect();
        if id_set_filtered.len() <= 1 {
            continue;
        }

        // For each spec in this file's claimant set, collect its fragments.
        // A spec may target the same file multiple times with different
        // fragments; we collect the set of all fragments it uses on this file.
        // fragment_map: SpecId -> set of Option<String> (None = whole-file)
        let mut fragment_map: HashMap<SpecId, BTreeSet<Option<String>>> = HashMap::new();
        for id in &id_set_filtered {
            if let Some(m) = g.specs.get(id) {
                for t in &m.sf.targets {
                    if mast_lang_ast::file_ref_path(&t.file_ref) == file.as_str() {
                        let frag =
                            mast_lang_ast::file_ref_fragment(&t.file_ref).map(|s| s.to_string());
                        fragment_map.entry(id.clone()).or_default().insert(frag);
                    }
                }
            }
        }
        // Collect the set of whole-file claimants (specs with at least one
        // None/fragment-less entry on this file).
        let whole_file_claimants: Vec<SpecId> = {
            let mut v: Vec<SpecId> = fragment_map
                .iter()
                .filter(|(_, frags)| frags.contains(&None))
                .map(|(id, _)| id.clone())
                .collect();
            v.sort();
            v
        };
        // Collect all distinct fragments appearing in this file's claimants
        // (excluding None / whole-file claims which are handled separately).
        let all_fragments: BTreeSet<String> = fragment_map
            .values()
            .flat_map(|frags| frags.iter().filter_map(|f| f.clone()))
            .collect();
        // Build conflict clusters. Each cluster is a set of specs that
        // actually conflict at a specific granularity.
        // We need to find:
        //   1. Clusters of specs all targeting a specific fragment F (including
        //      those with whole-file claims that also cover F).
        //   2. The cluster of whole-file claimants (specs with no fragment),
        //      only if >= 2.
        // But we want to avoid double-counting: a whole-file claimant vs a
        // fragment-specific claimant is covered by the fragment cluster.
        // Strategy: for each granularity group, build a conflict cluster and
        // emit a finding if >= 2 specs conflict.
        //
        // Approach:
        //   For each fragment F (from whole-file claimants + fragment-specific),
        //   the conflict cluster is:
        //     (specs with fragment F) ∪ (whole-file claimants)
        //   deduplicated. Emit if cluster size >= 2.
        //   For the pure whole-file cluster (no fragment scoping), only emit
        //   if there are >= 2 whole-file claimants.
        //
        // Build the set of "conflict groups" to evaluate.
        // Each group is (Option<String> = fragment label, Vec<SpecId> = cluster).
        let mut groups_to_check: Vec<(Option<String>, Vec<SpecId>)> = Vec::new();

        // Group 1: whole-file vs whole-file (fragment = None).
        if whole_file_claimants.len() >= 2 {
            groups_to_check.push((None, whole_file_claimants.clone()));
        }

        // Group 2+: for each distinct fragment, gather specs claiming it
        // (fragment-specific specs + whole-file claimants).
        for frag in &all_fragments {
            let frag_claimants: Vec<SpecId> = {
                let mut v: Vec<SpecId> = fragment_map
                    .iter()
                    .filter(|(_, frags)| frags.contains(&Some(frag.clone())))
                    .map(|(id, _)| id.clone())
                    .collect();
                v.sort();
                v
            };
            // Merge with whole-file claimants.
            let mut cluster: BTreeSet<SpecId> = frag_claimants.into_iter().collect();
            for wf in &whole_file_claimants {
                cluster.insert(wf.clone());
            }
            if cluster.len() >= 2 {
                let mut v: Vec<SpecId> = cluster.into_iter().collect();
                v.sort();
                groups_to_check.push((Some(frag.clone()), v));
            }
        }

        // Emit one finding per conflict group (after pairwise dep suppression).
        // Emission is at most ONE finding per file (R4 message shape:
        // normalized path + sorted surviving spec IDs). Pairwise dep
        // suppression runs per granularity group; the union of survivors
        // across groups forms the single reported cluster. The fragment
        // label is preserved only when exactly one group survives, so a
        // purely fragment-scoped collision still names the fragment.
        let mut surviving_union: BTreeSet<SpecId> = BTreeSet::new();
        let mut surviving_labels: Vec<Option<String>> = Vec::new();
        for (frag_label, cluster) in groups_to_check {
            let surviving = filter_pairwise_unsuppressed(g, &cluster);
            if surviving.len() <= 1 {
                continue;
            }
            surviving_union.extend(surviving);
            surviving_labels.push(frag_label);
        }
        if surviving_union.len() <= 1 {
            continue;
        }
        let display_path = match surviving_labels.as_slice() {
            [Some(frag)] => format!("{}#{}", file, frag),
            _ => file.clone(),
        };
        let surviving: Vec<SpecId> = surviving_union.into_iter().collect();
        let line = target_entry_line(g, &surviving[0], file);
        let range = target_entry_range(g, &surviving[0], file);
        let id_strs: Vec<&str> = surviving.iter().map(|i| i.as_str()).collect();
        let err = LinkError {
            spec_id: surviving[0].clone(),
            line,
            severity: Severity::Warning,
            code: FindingCode::TargetConflict,
            message: format!(
                "target conflict: {:?} is targeted by specs [{}]",
                display_path,
                id_strs.join(" ")
            ),
            range,
            // Foreign-blind eval P4: name the remedy — the observed repair is
            // narrowing one whole-file anchor to a `#symbol` fragment.
            hint: Some(
                "two specs target overlapping paths; narrow one anchor to a specific symbol \
                 (e.g. @file=src/router.ts#createLink) or split the file so each spec governs \
                 its own target"
                    .to_string(),
            ),
        };
        emissions.push((
            err,
            DepSuppressContext {
                file: file.clone(),
                ids: surviving,
                from: None,
            },
        ));
    }
    apply_dep_suppression(emissions, g)
}

fn verify_ref_target_overlap(
    targets: &HashMap<String, HashSet<SpecId>>,
    references: &HashMap<String, HashSet<SpecId>>,
    g: &SpecGraph,
) -> Vec<LinkError> {
    // Bug 5a: overlap is fragment-aware. A reference with no fragment overlaps
    // any target on that file; a fragment-bearing reference overlaps only
    // same-fragment or fragment-less targets.
    let mut emissions: Vec<(LinkError, DepSuppressContext)> = Vec::new();
    let mut file_keys: Vec<&String> = targets.keys().collect();
    file_keys.sort();
    for file in file_keys {
        let target_set = &targets[file];
        let ref_set = match references.get(file) {
            Some(r) => r,
            None => continue,
        };

        // T4.B: Exclude constitution-kind specs from overlap set formation.
        let is_constitution = |id: &SpecId| -> bool {
            g.specs
                .get(id)
                .map(|m| {
                    matches!(
                        mast_lang_ast::SpecKind::from_spec(&m.sf.header_fields).effective(),
                        mast_lang_ast::SpecKind::Constitution
                    )
                })
                .unwrap_or(false)
        };
        let target_set_filtered: HashSet<SpecId> = target_set
            .iter()
            .filter(|id| !is_constitution(id))
            .cloned()
            .collect();
        let ref_set_filtered: HashSet<SpecId> = ref_set
            .iter()
            .filter(|id| !is_constitution(id))
            .cloned()
            .collect();
        if target_set_filtered.is_empty() || ref_set_filtered.is_empty() {
            continue;
        }

        // Build fragment map for targets on this file.
        // target_frag_map: SpecId -> set of Option<String>
        let mut target_frag_map: HashMap<SpecId, BTreeSet<Option<String>>> = HashMap::new();
        for id in &target_set_filtered {
            if let Some(m) = g.specs.get(id) {
                for t in &m.sf.targets {
                    if mast_lang_ast::file_ref_path(&t.file_ref) == file.as_str() {
                        let frag =
                            mast_lang_ast::file_ref_fragment(&t.file_ref).map(|s| s.to_string());
                        target_frag_map.entry(id.clone()).or_default().insert(frag);
                    }
                }
            }
        }
        // Whole-file targets (None fragment).
        let whole_file_targets: BTreeSet<SpecId> = target_frag_map
            .iter()
            .filter(|(_, frags)| frags.contains(&None))
            .map(|(id, _)| id.clone())
            .collect();

        let mut ref_ids: Vec<SpecId> = ref_set_filtered.iter().cloned().collect();
        ref_ids.sort();

        // For each cross-ref (ref from a spec that does NOT also target this
        // file), determine which targets it overlaps with.
        let mut cross_refs: Vec<(SpecId, Vec<SpecId>)> = Vec::new();
        for ref_id in &ref_ids {
            if target_set_filtered.contains(ref_id) {
                continue; // same spec targets and references — allowed
            }
            // Determine ref fragment(s) this spec uses on this file.
            let ref_frags: BTreeSet<Option<String>> = g
                .specs
                .get(ref_id)
                .map(|m| {
                    m.sf.references
                        .iter()
                        .filter(|r| mast_lang_ast::file_ref_path(&r.file_ref) == file.as_str())
                        .map(|r| {
                            mast_lang_ast::file_ref_fragment(&r.file_ref).map(|s| s.to_string())
                        })
                        .collect()
                })
                .unwrap_or_default();

            // Determine which targets this ref overlaps with.
            // A fragment-less reference overlaps any target on this file.
            // A fragment-bearing reference overlaps only same-fragment or
            // fragment-less targets.
            let overlapping_targets: Vec<SpecId> = if ref_frags.contains(&None) {
                // Fragment-less reference: overlaps all targets on this file.
                let mut v: Vec<SpecId> = target_set_filtered.iter().cloned().collect();
                v.sort();
                v
            } else {
                // Fragment-bearing references: overlaps targets that are
                // whole-file OR have the same fragment.
                let mut overlapping: BTreeSet<SpecId> = whole_file_targets.clone();
                for frag in ref_frags.iter().filter_map(|f| f.as_ref()) {
                    for (target_id, target_frags) in &target_frag_map {
                        if target_frags.contains(&Some(frag.clone())) {
                            overlapping.insert(target_id.clone());
                        }
                    }
                }
                let mut v: Vec<SpecId> = overlapping.into_iter().collect();
                v.sort();
                v
            };

            if !overlapping_targets.is_empty() {
                cross_refs.push((ref_id.clone(), overlapping_targets));
            }
        }

        if cross_refs.is_empty() {
            continue;
        }

        // Emission is at most ONE finding per file: per-cross-ref dep
        // suppression runs first, then the surviving refs and the union of
        // the targets they overlap form a single aggregate finding (the
        // pre-fragment message shape: targeted-by list + referenced-by list).
        let mut surviving_refs: Vec<SpecId> = Vec::new();
        let mut implicated_targets: BTreeSet<SpecId> = BTreeSet::new();
        for (ref_id, overlapping_targets) in cross_refs {
            // Per-cross-ref dep-suppression.
            if any_depends_on_from(g, &ref_id, &overlapping_targets) {
                continue;
            }
            implicated_targets.extend(overlapping_targets);
            surviving_refs.push(ref_id);
        }
        if surviving_refs.is_empty() {
            continue;
        }
        surviving_refs.sort();
        let target_ids_sorted: Vec<SpecId> = implicated_targets.into_iter().collect();
        let target_strs: Vec<&str> = target_ids_sorted.iter().map(|i| i.as_str()).collect();
        let ref_strs: Vec<&str> = surviving_refs.iter().map(|i| i.as_str()).collect();
        let range = target_entry_range(g, &target_ids_sorted[0], file);
        let err = LinkError {
            spec_id: target_ids_sorted[0].clone(),
            line: target_entry_line(g, &target_ids_sorted[0], file),
            severity: Severity::Warning,
            code: FindingCode::RefTargetOverlap,
            message: format!(
                "ref/target overlap: {:?} is targeted by [{}] and referenced by [{}]",
                file,
                target_strs.join(" "),
                ref_strs.join(" ")
            ),
            range,
            // Foreign-blind eval P4 (sibling of target-conflict): same
            // narrow-to-#symbol remedy, phrased for the ref/target pair.
            hint: Some(
                "a path referenced by one spec is targeted by another; narrow one anchor to a \
                 specific symbol (e.g. @file=src/router.ts#createLink) or split the file so \
                 each spec governs its own target"
                    .to_string(),
            ),
        };
        emissions.push((
            err,
            DepSuppressContext {
                file: file.clone(),
                ids: target_ids_sorted,
                from: None,
            },
        ));
    }
    apply_dep_suppression(emissions, g)
}

/// **M10 / §1.2 / §2 Move 4 — load-bearing improvement.**
///
/// Walks the emission list and drops every finding whose `code` is in the
/// dep-suppressible set AND whose `(file, ids)` context shows a `Depends on`
/// edge between the involved specs. The `match finding.code { ... }` here is
/// the type-checked replacement for Go's pre-M10 substring-of-`message`
/// identification — adding a new dep-suppressible code is a one-line change
/// to `FindingCode::is_dependency_suppressible`, and the message wording can
/// drift freely without breaking suppression.
///
/// Today's emit sites (`verify_target_conflicts`, `verify_ref_target_overlap`)
/// already short-circuit suppression upstream for performance; passing them
/// through this post-pass is idempotent (nothing left to suppress) and serves
/// as a parity guard: if a future emit site forgets to short-circuit, the
/// post-pass still drops the finding.
///
/// **M7 update:** `TargetConflict` is now suppressed pairwise inside
/// `verify_target_conflicts` via `filter_pairwise_unsuppressed`, so the
/// post-pass is a structural pass-through for that variant. The arm is left
/// in place for the parity-guard reason above and for the asymmetric
/// `RefTargetOverlap` case which still uses `any_depends_on_from`.
fn apply_dep_suppression(
    emissions: Vec<(LinkError, DepSuppressContext)>,
    g: &SpecGraph,
) -> Vec<LinkError> {
    emissions
        .into_iter()
        .filter_map(|(err, ctx)| {
            // Type-checked dispatch on the finding's kind — replaces Go's
            // pre-M10 substring-match on `message`.
            match err.code {
                // M7: TargetConflict suppression is now pairwise upstream;
                // post-pass is a structural pass-through. Kept on the match
                // for parity-guard symmetry with `RefTargetOverlap`.
                FindingCode::TargetConflict => {}
                FindingCode::RefTargetOverlap
                    if ctx
                        .from
                        .as_ref()
                        .is_some_and(|from| any_depends_on_from(g, from, &ctx.ids)) =>
                {
                    return None;
                }
                // No dep-suppression for other finding kinds — pass through.
                _ => {}
            }
            // Touch `ctx.file` so the field isn't optimized into a never-read
            // warning when neither matching arm uses it — the file is used by
            // the message text, not the suppression rule itself.
            let _ = ctx.file;
            Some(err)
        })
        .collect()
}

fn verify_shadowing(g: &SpecGraph) -> Vec<LinkError> {
    let mut errs = Vec::new();
    let mut ids: Vec<&SpecId> = g.specs.keys().collect();
    ids.sort();
    for id in ids {
        // Shadowing is L7-only — the homogeneous `specs` registry refuses
        // non-L7 entries by typing.
        let linked = &g.specs[id];
        // Compare String name keys against import spec IDs (as &str).
        let import_id_strs: HashSet<&str> =
            linked.imports.iter().map(|i| i.spec_id.as_str()).collect();
        let mut names: Vec<&String> = linked.exports.keys().collect();
        names.sort();
        for name in names {
            if import_id_strs.contains(name.as_str()) {
                if let Some(entry) = linked.exports.get(name) {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: entry.pos.line,
                        severity: Severity::Warning,
                        code: FindingCode::DefineShadowsImport,
                        message: format!("local Define {:?} shadows imported spec ID", name),
                        // `diagnostic-surface` R1: anchor on the shadowing
                        // Define entry's name token.
                        range: entry.name_range.clone(),
                        hint: None,
                    });
                }
            }
        }
    }
    errs
}

/// mast/3 Phase 4b (PR11): every `.march`-layer binding in a rule's status
/// chip (`domain.Component[.port]` or `domain.edge_id`) must be imported via
/// a `uses { component:X } from <domain>` (or `edge:X`) statement. `uses` is
/// the scope declaration — chip component refs must be a subset of `uses`
/// imports.
///
/// **Resolution chain:** rule chip -> component ref -> `uses` import ->
/// domain `.march` -> `roots:` -> governance binding. This verifier owns the
/// first hop: it confirms the ref is *in scope* via `uses`. (Deeper
/// resolution — that the imported component actually exists in the domain's
/// `.march` — is the existing `uses`-statement cross-layer resolver's job;
/// an unresolved `uses` import is flagged there, not duplicated here.)
///
/// The parser models every 2-segment chip ref as a [`RuleBinding::Component`]
/// (it cannot tell a component from an edge syntactically). This verifier
/// reclassifies: a 2-segment `domain.X` ref is in scope if `X` is imported
/// from `domain` as EITHER a `component` OR an `edge`. A 3-segment
/// `domain.Component.port` ref requires a `component:Component` import (a port
/// narrows a component, never an edge).
///
/// Pure (no filesystem) — registered inside the pure verifier slice.
fn verify_component_bindings(g: &SpecGraph) -> Vec<LinkError> {
    let mut errs = Vec::new();
    let mut ids: Vec<&SpecId> = g.specs.keys().collect();
    ids.sort();
    for id in ids {
        let linked = &g.specs[id];
        // Build the `(domain, name)` import scope, split by kind. A binding's
        // `domain` is matched against each `uses { ... } from <domain>`
        // statement's `from` field; its component/edge name against the
        // statement's entry names of the matching kind.
        let mut imported_components: HashSet<(&str, &str)> = HashSet::new();
        let mut imported_edges: HashSet<(&str, &str)> = HashSet::new();
        for stmt in &linked.sf.uses {
            for entry in &stmt.entries {
                match entry.kind {
                    UsesKind::Component => {
                        imported_components.insert((stmt.from.as_str(), entry.name.as_str()));
                    }
                    UsesKind::Edge => {
                        imported_edges.insert((stmt.from.as_str(), entry.name.as_str()));
                    }
                    _ => {}
                }
            }
        }
        for rule in &linked.sf.rules {
            for binding in &rule.bindings {
                let (domain, name, pos, has_port) = match binding {
                    mast_lang_ast::RuleBinding::Component(c) => (
                        c.domain.as_str(),
                        c.component.as_str(),
                        c.pos.clone(),
                        c.port.is_some(),
                    ),
                    mast_lang_ast::RuleBinding::Edge(e) => {
                        (e.domain.as_str(), e.edge.as_str(), e.pos.clone(), false)
                    }
                };
                let in_scope = if has_port {
                    // `domain.Component.port` — only a component import counts.
                    imported_components.contains(&(domain, name))
                } else {
                    // 2-segment `domain.X` — component OR edge import counts.
                    imported_components.contains(&(domain, name))
                        || imported_edges.contains(&(domain, name))
                };
                if !in_scope {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: pos.line,
                        severity: Severity::Error,
                        code: FindingCode::BindingOutsideUses,
                        message: format!(
                            "rule R{} status chip binds to {}.{} but the spec does not import it via `uses {{ component:{} }} from {}`",
                            rule.rule_id, domain, name, name, domain
                        ),
                        range: Range::point(pos),
                        hint: None,
                    });
                }
            }
        }
    }
    errs
}

// H8: typed projection of a `@file=...` path's safety. Pre-fix
// `verify_file_ref_paths` joined the raw path onto `dir` and `metadata`'d the
// result without distinguishing absolute paths, `..` traversal, or empty
// paths from honest project-relative paths. `@file=/etc/passwd` and
// `@file=../../../etc/passwd` were silently accepted; `@file=` (empty)
// became `metadata(dir)` and quietly succeeded.
//
// Post-fix the validator dispatches on the typed enum: each variant has its
// own diagnostic, the existence check runs only on the safe `Project` case,
// and the multi-`if path.starts_with("/")` chain collapses to a single
// `match` with one arm per failure mode.
#[derive(Debug, Clone, PartialEq, Eq)]
enum FileRefPath {
    /// Path is relative and stays inside the project root after `..`
    /// resolution. Existence + symbol-presence checks proceed.
    Project(std::path::PathBuf),
    /// `@file=/abs/path` — absolute paths bypass the project sandbox
    /// entirely. Always rejected.
    Absolute(std::path::PathBuf),
    /// `@file=../../etc/passwd` — relative path that resolves outside the
    /// project root. Always rejected.
    TraversesUp,
    /// `@file=` with no value after the `=`. Always rejected.
    Empty,
}

impl FileRefPath {
    /// Classifies a raw `@file=...` value (as returned by
    /// `mast_lang_ast::file_ref_path`) against the project root `dir`.
    /// Pure: no filesystem access (does NOT call `canonicalize`); the
    /// `..` traversal check walks the path components and cancels them
    /// against preceding non-`..` components, rejecting any path that
    /// would escape the root.
    fn classify(file: &str, _dir: &std::path::Path) -> Self {
        if file.is_empty() {
            return FileRefPath::Empty;
        }
        let path = std::path::Path::new(file);
        if path.is_absolute() {
            return FileRefPath::Absolute(path.to_path_buf());
        }
        // Walk components and cancel `..` against preceding `Normal` segments.
        // If we ever pop past the root (depth < 0), the path traverses out
        // of the project sandbox.
        let mut depth: i64 = 0;
        for component in path.components() {
            match component {
                std::path::Component::CurDir => {} // `.` is a no-op
                std::path::Component::ParentDir => {
                    depth -= 1;
                    if depth < 0 {
                        return FileRefPath::TraversesUp;
                    }
                }
                std::path::Component::Normal(_) => depth += 1,
                // Already covered by `is_absolute`, but be defensive.
                std::path::Component::RootDir | std::path::Component::Prefix(_) => {
                    return FileRefPath::Absolute(path.to_path_buf());
                }
            }
        }
        FileRefPath::Project(path.to_path_buf())
    }
}

fn verify_file_ref_paths(g: &SpecGraph, dir: &str) -> Vec<LinkError> {
    let mut errs = Vec::new();
    let mut ids: Vec<&SpecId> = g.specs.keys().collect();
    ids.sort();
    let dir_path = std::path::Path::new(dir);
    let mut content_cache: HashMap<std::path::PathBuf, std::io::Result<String>> = HashMap::new();
    for id in ids {
        let linked = &g.specs[id];
        let sf = &linked.sf;
        // R4: Code anchors are validated on ALL specs regardless of status.
        // R5: Design anchors are validated on all specs; active rules with
        //     Design anchors are errors.
        // The old blanket New-skip is removed — dispatch is now per-anchor.
        let all_refs: Vec<&mast_lang_ast::RefEntry> =
            sf.references.iter().chain(sf.targets.iter()).collect();
        for r in all_refs {
            let file = mast_lang_ast::file_ref_path(&r.file_ref);

            if r.anchor_kind.blocks_graduation() {
                verify_design_anchor(&mut errs, id, sf, r, file, dir_path);
                continue;
            }

            // Code anchor path — validate on every spec status (R4).
            let project_path = match FileRefPath::classify(file, dir_path) {
                FileRefPath::Empty => {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: r.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::FileRefPathMissing,
                        message: "@file= path is empty".to_string(),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
                FileRefPath::Absolute(_) => {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: r.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::FileRefPathMissing,
                        message: format!(
                            "@file= path must be project-relative, not absolute: {}",
                            file
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
                FileRefPath::TraversesUp => {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: r.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::FileRefPathMissing,
                        message: format!("@file= path traverses outside project root: {}", file),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
                FileRefPath::Project(p) => p,
            };
            let abs = dir_path.join(&project_path);
            match std::fs::metadata(&abs) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: r.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::FileRefPathMissing,
                        message: format!("@file= path does not exist: {}", file),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
                Err(e) => {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: r.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::FileRefIoError,
                        message: format!("cannot read {}: {}", file, e),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
                Ok(_) => {}
            }
            if r.method.is_empty() {
                continue;
            }
            let read_result = content_cache
                .entry(abs.clone())
                .or_insert_with(|| std::fs::read_to_string(&abs));
            match read_result {
                Err(e) => {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: r.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::FileRefIoError,
                        message: format!("cannot read {}: {}", file, e),
                        range: Range::default(),
                        hint: None,
                    });
                }
                Ok(data) => {
                    if !data.contains(r.method.as_str()) {
                        errs.push(LinkError {
                            spec_id: id.clone(),
                            line: r.pos.line,
                            severity: Severity::Warning,
                            code: FindingCode::FileRefMethodNotFound,
                            message: format!("method {:?} not found in {}", r.method, file),
                            range: Range::default(),
                            hint: None,
                        });
                    }
                }
            }
        }
    }
    errs
}

fn verify_design_anchor(
    errs: &mut Vec<LinkError>,
    id: &SpecId,
    sf: &mast_lang_ast::SpecFile,
    r: &mast_lang_ast::RefEntry,
    file: &str,
    dir_path: &std::path::Path,
) {
    let project_path = match FileRefPath::classify(file, dir_path) {
        FileRefPath::Empty | FileRefPath::Absolute(_) | FileRefPath::TraversesUp => {
            errs.push(LinkError {
                spec_id: id.clone(),
                line: r.pos.line,
                severity: Severity::Error,
                code: FindingCode::FileRefPathMissing,
                message: format!("design anchor @file= path is invalid: {}", file),
                range: Range::default(),
                hint: None,
            });
            return;
        }
        FileRefPath::Project(p) => p,
    };
    let abs = dir_path.join(&project_path);
    if std::fs::metadata(&abs).is_err() {
        errs.push(LinkError {
            spec_id: id.clone(),
            line: r.pos.line,
            severity: Severity::Error,
            code: FindingCode::FileRefPathMissing,
            message: format!("design anchor @file= path does not exist: {}", file),
            range: Range::default(),
            hint: None,
        });
        return;
    }
    // R5: check at rule level — active rules with design/plan anchors are
    // errors; new rules inside an active spec can still carry them.
    let symbol = &r.symbol;
    for rule in &sf.rules {
        if rule.rule_status == Lifecycle::Active && rule.anchors.iter().any(|a| a == symbol) {
            errs.push(LinkError {
                spec_id: id.clone(),
                line: r.pos.line,
                severity: Severity::Error,
                code: FindingCode::DesignAnchorOnActiveRule,
                message: format!(
                    "active rule R{} has design/plan anchor {}; graduate to code anchor",
                    rule.rule_id, file
                ),
                range: Range::default(),
                hint: None,
            });
        }
    }
}

// ── edge-proof verify (lang-march R23) ───────────────────────────────────────
//
// Every `.march` `Edges` line carries an optional `@file=...` source-link
// proof or a `note:` justification. An edge with neither is a lint
// warning (`edge-unproven`) — the same shape as `FileRefPathMissing` for
// L7 References/Targets. When the proof IS present, the same
// path-existence + `#Symbol` / `:Method` substring checks from
// `verify_file_ref_paths` apply (mirror codes
// `EdgeProofPathMissing` / `EdgeProofMethodNotFound`). All three
// emitters are Warning in v1; promotion to Error is gated on the corpus
// being fully annotated (lang-march R23 `severity_warning_v1`).

/// Pulls the `#Symbol` or `:Method` suffix out of a raw `@file=` literal.
/// Returns `""` when neither marker is present. Symmetric with the
/// parser's `Parser::file_ref_method` — the delimiter precedence
/// (check `:` before `#`) MUST match the parser so a proof string
/// containing both yields the same symbol on both sides.
fn edge_proof_method(file_ref: &str) -> &str {
    let s = file_ref.strip_prefix("@file=").unwrap_or(file_ref);
    if let Some(idx) = s.find(':') {
        return &s[idx + 1..];
    }
    if let Some(idx) = s.find('#') {
        return &s[idx + 1..];
    }
    ""
}

fn verify_edge_proofs(g: &SpecGraph, dir: &str) -> Vec<LinkError> {
    let mut errs = Vec::new();
    let mut ids: Vec<&SpecId> = g.archs.keys().collect();
    ids.sort();
    let dir_path = std::path::Path::new(dir);
    let mut content_cache: HashMap<std::path::PathBuf, std::io::Result<String>> = HashMap::new();
    for id in ids {
        let arch = &g.archs[id];
        for edge in &arch.mf.edges {
            // R23: the typed `Option<EdgeProof>` makes the four-state
            // "unproven / file-ref / note / both" product unrepresentable —
            // pattern-matching the sum gives exactly three cases.
            let proof = match &edge.proof {
                None => {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: edge.pos.line,
                        severity: Severity::Warning,
                        code: FindingCode::EdgeUnproven,
                        message: format!(
                            "edge {:?}: no @file=... proof or note: justification",
                            edge.id
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
                Some(EdgeProof::Note(_)) => continue,
                Some(EdgeProof::FileRef(s)) => s,
            };
            // IO-touching: validate that the `@file=` path exists. Reuse
            // the L7 `FileRefPath::classify` traversal-up / absolute /
            // empty-path checks so the diagnostic taxonomy stays
            // consistent.
            let file = mast_lang_ast::file_ref_path(proof);
            let project_path = match FileRefPath::classify(file, dir_path) {
                FileRefPath::Empty => {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: edge.pos.line,
                        severity: Severity::Warning,
                        code: FindingCode::EdgeProofPathMissing,
                        message: format!("edge {:?}: @file= path is empty", edge.id),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
                FileRefPath::Absolute(_) => {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: edge.pos.line,
                        severity: Severity::Warning,
                        code: FindingCode::EdgeProofPathMissing,
                        message: format!(
                            "edge {:?}: @file= path must be project-relative, not absolute: {}",
                            edge.id, file
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
                FileRefPath::TraversesUp => {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: edge.pos.line,
                        severity: Severity::Warning,
                        code: FindingCode::EdgeProofPathMissing,
                        message: format!(
                            "edge {:?}: @file= path traverses outside project root: {}",
                            edge.id, file
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
                FileRefPath::Project(p) => p,
            };
            let abs = dir_path.join(&project_path);
            match std::fs::metadata(&abs) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: edge.pos.line,
                        severity: Severity::Warning,
                        code: FindingCode::EdgeProofPathMissing,
                        message: format!(
                            "edge {:?}: @file= path does not exist: {}",
                            edge.id, file
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
                Err(e) => {
                    // Mirror `verify_file_ref_paths` for non-NotFound IO
                    // errors (permission denied, etc.) — surface them
                    // explicitly so a silently-skipped proof check does
                    // not look validated. Reuses `EdgeProofPathMissing`
                    // with an IO-prefixed message rather than adding a
                    // dedicated code.
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: edge.pos.line,
                        severity: Severity::Warning,
                        code: FindingCode::EdgeProofPathMissing,
                        message: format!(
                            "edge {:?}: cannot stat @file= path {}: {}",
                            edge.id, file, e
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
                Ok(_) => {}
            }
            let method = edge_proof_method(proof);
            if method.is_empty() {
                continue;
            }
            let read_result = content_cache
                .entry(abs.clone())
                .or_insert_with(|| std::fs::read_to_string(&abs));
            match read_result {
                Err(e) => {
                    errs.push(LinkError {
                        spec_id: id.clone(),
                        line: edge.pos.line,
                        severity: Severity::Warning,
                        code: FindingCode::EdgeProofPathMissing,
                        message: format!("edge {:?}: cannot read {}: {}", edge.id, file, e),
                        range: Range::default(),
                        hint: None,
                    });
                }
                Ok(data) => {
                    if !data.contains(method) {
                        errs.push(LinkError {
                            spec_id: id.clone(),
                            line: edge.pos.line,
                            severity: Severity::Warning,
                            code: FindingCode::EdgeProofMethodNotFound,
                            message: format!(
                                "edge {:?}: symbol {:?} not found in {}",
                                edge.id, method, file
                            ),
                            range: Range::default(),
                            hint: None,
                        });
                    }
                }
            }
        }
    }
    errs
}

// ── cite verify (R7) ─────────────────────────────────────────────────────────

/// Runs the 6 cite-verify sub-checks (R7) over every non-retired `Cites`
/// clause in the graph, in the mandated order:
/// `unknown_target` → `missing_lock` → `unknown_prefix` →
/// `stale_pin` → `needs_reack` → `dangling_pin`.
///
/// IO-touching: loads the lockfile from `root`'s mast.toml config.
/// A config load failure or an absent/unreadable lockfile is treated as
/// "no lockfile" — `missing_lock` fires for every cite entry.
///
/// Retired rules are silently skipped; their cites remain in the AST for
/// archival readability but produce no findings.
fn verify_cite_checks(graph: &SpecGraph, root: &std::path::Path) -> Vec<LinkError> {
    let root_str = root.to_str().unwrap_or("");
    let mut findings: Vec<LinkError> = Vec::new();
    // Tri-state: parsed lockfile, no lockfile present, or load failure.
    // On load failure we surface a single graph-level error and skip the
    // lockfile-dependent sub-checks (`missing_lock`, `unknown_prefix`,
    // `stale_pin`, `needs_reack`, `dangling_pin`) so the user sees one
    // actionable error instead of a flood of `cite-missing-lock` findings.
    let (lockfile, lockfile_unusable): (Option<cite::LockFile>, bool) =
        match mast_config::load(root_str) {
            Err(_) => {
                // Config load failures are surfaced by check.rs at the top
                // of the pipeline; don't double-emit here. Treat as no
                // lockfile to keep cite verification best-effort.
                (None, false)
            }
            Ok(cfg) => {
                let lf_path = cite::lockfile_path(&cfg);
                match cite::load_lockfile(&lf_path) {
                    Ok(opt) => (opt, false),
                    Err(e) => {
                        findings.push(LinkError {
                            spec_id: SpecId::default(),
                            line: 0,
                            severity: Severity::Error,
                            code: FindingCode::FileIo,
                            message: format!("{}: {}", lf_path.display(), e),
                            range: Range::default(),
                            hint: None,
                        });
                        (None, true)
                    }
                }
            }
        };
    // Collect all active (from, to) cite keys for the dangling_pin sweep.
    let mut active_cites: HashSet<(String, String)> = HashSet::new();

    // Iterate in topo order for deterministic output.
    for spec_id in &graph.order {
        // Cite-verify is L7-only — `.march` and `.mtypes` files do not
        // carry `Cites` clauses. The homogeneous `specs` registry
        // refuses non-L7 entries by typing.
        let Some(spec) = graph.specs.get(spec_id.as_str()) else {
            continue;
        };
        let sf = &spec.sf;
        for rule in &sf.rules {
            if rule.cites.is_empty() {
                continue;
            }
            // Retired-rule skip: cites stay in AST but emit no findings.
            if matches!(rule.rule_status, Lifecycle::Retired) {
                continue;
            }
            let from_key = format!("{}.R{}", spec_id, rule.rule_id.get());
            for entry in &rule.cites {
                // F12: an invariant cite (`spec.I<n>`) MUST carry a `.name`.
                // A bare `spec.I<n>` is rejected here — auto-assigned numbers
                // get renumbered by the formatter, so the bare number is a
                // fragile pin. We still register a synthetic `to_key` so the
                // dangling-pin sweep does not flag a matching lockfile row.
                if matches!(
                    entry.target,
                    mast_lang_ast::CiteTarget::Invariant { name: None }
                ) {
                    let to_key = format!("{}.I{}", entry.spec_id, entry.rule_id);
                    active_cites.insert((from_key.clone(), to_key.clone()));
                    findings.push(LinkError {
                        spec_id: spec_id.clone(),
                        line: entry.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::CiteInvariantNeedsName,
                        message: format!(
                            "{}: invariant cite '{}.I{}' must name the invariant ('{}.I{}.<name>')",
                            from_key, entry.spec_id, entry.rule_id, entry.spec_id, entry.rule_id
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                    continue;
                }
                // `to_key` is the content-pin handle: `spec.R<n>` for rule cites,
                // `spec.I<n>.name` for invariant cites.
                let inv_name = match &entry.target {
                    mast_lang_ast::CiteTarget::Invariant { name: Some(n) } => Some(n.clone()),
                    _ => None,
                };
                let to_key = match &inv_name {
                    Some(n) => format!("{}.I{}.{}", entry.spec_id, entry.rule_id, n),
                    None => format!("{}.R{}", entry.spec_id, entry.rule_id),
                };
                active_cites.insert((from_key.clone(), to_key.clone()));

                // 1. unknown_target. Cites target either an `.mspec` rule or a
                // rules-section invariant; both live in the L7 `specs` registry.
                let target_spec = graph.specs.get(entry.spec_id.as_str());
                // Resolve to a hashable target body: a rule's `cite_hash` or an
                // invariant's `invariant_cite_hash`.
                let target_hash: Option<String> = match &inv_name {
                    Some(name) => target_spec.and_then(|m| {
                        m.sf.invariant_entries
                            .iter()
                            .find(|i| {
                                i.id.n == entry.rule_id
                                    && i.id.name.as_deref() == Some(name.as_str())
                            })
                            .map(cite::invariant_cite_hash)
                    }),
                    None => target_spec.and_then(|m| {
                        m.sf.rules
                            .iter()
                            .find(|r| r.rule_id.get() == entry.rule_id)
                            .map(cite::cite_hash)
                    }),
                };
                let target_missing = target_spec.is_none() || target_hash.is_none();
                if target_missing {
                    findings.push(LinkError {
                        spec_id: spec_id.clone(),
                        line: entry.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::CiteUnknownTarget,
                        message: if target_spec.is_none() {
                            format!(
                                "{}: cited spec '{}' not found in corpus",
                                from_key, entry.spec_id
                            )
                        } else if let Some(name) = &inv_name {
                            format!(
                                "{}: cited invariant '{}.I{}.{}' not found in target spec",
                                from_key, entry.spec_id, entry.rule_id, name
                            )
                        } else {
                            format!(
                                "{}: cited rule '{}.R{}' not found in target spec",
                                from_key, entry.spec_id, entry.rule_id
                            )
                        },
                        range: Range::default(),
                        hint: None,
                    });
                    continue; // hash checks below require a resolved target
                }
                let target_hash = target_hash.unwrap();

                // Skip lockfile-dependent sub-checks when the lockfile failed to
                // load — the single graph-level error emitted above is the
                // actionable signal; flooding `missing-lock` for every cite
                // would obscure it.
                if lockfile_unusable {
                    continue;
                }

                // 3. missing_lock
                let lock_row = lockfile.as_ref().and_then(|lf| {
                    lf.rows
                        .iter()
                        .find(|r| r.from == from_key && r.to == to_key)
                });
                if lock_row.is_none() {
                    findings.push(LinkError {
                        spec_id: spec_id.clone(),
                        line: entry.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::CiteMissingLock,
                        message: format!("{}: no lockfile row for cite to '{}'", from_key, to_key),
                        range: Range::default(),
                        // Foreign-blind eval P4: the error itself must carry
                        // the remedy with the real IDs — the ack argument is
                        // the *citing* rule (`from_key`), not the cited one.
                        hint: Some(format!(
                            "run 'mast cite ack {}' (or 'mast cite ack --all') to hash the cited rule and add the mast.lock row",
                            from_key
                        )),
                    });
                    continue; // no row to run prefix/stale checks against
                }
                let row = lock_row.unwrap();

                // 4. unknown_prefix
                // The lockfile parser only enforces the `<prefix>:<64hex>`
                // shape, so any non-current prefix lands here for classification.
                let is_current = row.hash.starts_with(cite::CITE_HASH_PREFIX);
                let is_older_known = row.hash.starts_with(cite::CITE_HASH_PREFIX_V1)
                    || row.hash.starts_with(cite::CITE_HASH_PREFIX_V2);
                if !is_current && !is_older_known {
                    findings.push(LinkError {
                        spec_id: spec_id.clone(),
                        line: entry.pos.line,
                        severity: Severity::Error,
                        code: FindingCode::CiteUnknownPrefix,
                        message: format!(
                            "{}: lockfile row for '{}' has unrecognized hash prefix",
                            from_key, to_key
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                    continue; // prefix unrecognized; can't compute stale check
                }

                // 5. stale_pin (current prefix only)
                if is_current {
                    let current_hash = &target_hash;
                    if &row.hash != current_hash {
                        findings.push(LinkError {
                            spec_id: spec_id.clone(),
                            line: entry.pos.line,
                            severity: Severity::Warning,
                            code: FindingCode::CiteStalePin,
                            message: format!(
                                "{}: hash mismatch for '{}' — rule has changed since last ack",
                                from_key, to_key
                            ),
                            range: Range::default(),
                            hint: None,
                        });
                    }
                }

                // 6. needs_reack (known older prefix only — currently unreachable)
                if is_older_known {
                    findings.push(LinkError {
                        spec_id: spec_id.clone(),
                        line: entry.pos.line,
                        severity: Severity::Warning,
                        code: FindingCode::CiteNeedsReack,
                        message: format!(
                            "{}: lockfile row for '{}' uses an outdated hash prefix; run 'mast cite ack' to re-acknowledge",
                            from_key, to_key
                        ),
                        range: Range::default(),
                        hint: None,
                    });
                }
            }
        }
    }

    // 7. dangling_pin: lockfile rows with no corresponding cite entry.
    // Attributed to the cited spec (extracted from the `to` field).
    if let Some(lf) = &lockfile {
        for row in &lf.rows {
            let key = (row.from.clone(), row.to.clone());
            if !active_cites.contains(&key) {
                // The cited spec is the segment before the `.R<n>` (rule cite)
                // or `.I<n>` (invariant cite) handle.
                let cited_spec_id = row
                    .to
                    .rfind(".R")
                    .or_else(|| row.to.rfind(".I"))
                    .map(|i| row.to[..i].to_string())
                    .unwrap_or_else(|| row.to.clone());
                findings.push(LinkError {
                    spec_id: SpecId::from(cited_spec_id),
                    line: 0,
                    severity: Severity::Warning,
                    code: FindingCode::CiteDanglingPin,
                    message: format!(
                        "dangling lockfile row: '{}' -> '{}' has no matching cite entry",
                        row.from, row.to
                    ),
                    range: Range::default(),
                    hint: None,
                });
            }
        }
    }

    findings
}

// ── placeholder helpers ────────────────────────────────────────────────────────

fn collect_all_placeholders_with_line(sf: &SpecFile) -> HashMap<String, usize> {
    let mut lines: HashMap<String, usize> = HashMap::new();
    let record = |lines: &mut HashMap<String, usize>, name: &str, line: usize| {
        lines.entry(name.to_string()).or_insert(line);
    };
    for rule in &sf.rules {
        let clauses = [
            (&rule.given, rule.given_pos.line),
            (&rule.when, rule.when_pos.line),
            (&rule.then, rule.then_pos.line),
        ];
        for (segs, line) in &clauses {
            for seg in *segs {
                if let RuleSegment::Placeholder { name, .. } = seg {
                    if !name.is_empty() {
                        record(&mut lines, name, *line);
                    }
                }
            }
        }
    }
    lines
}

// ── lint helpers ───────────────────────────────────────────────────────────────

/// Range-aware sibling of [`error_at_range`]: takes an AST-supplied [`Range`] (the
/// token extent the validator wants to anchor) and projects its
/// `pos: Pos` from `range.start`. Used by emit sites whose AST node has
/// a real `*_range` companion field, per `diagnostic-surface` R1
/// `range_threading`. Falls back to a zero-extent `Range::point` if the
/// caller hands in a default range (e.g. a hand-built AST node).
fn error_at_range(code: FindingCode, range: Range, message: String) -> Result {
    let hint = code.hint().map(String::from);
    let example = code.example().map(String::from);
    let pos = range.start.clone();
    Result {
        severity: Severity::Error,
        code,
        message,
        pos,
        hint,
        example,
        span: Some(range),
        ..Result::default()
    }
}

/// Warning-severity counterpart of [`error_at_range`]. See [`error_at_range`].
fn warning_at_range(code: FindingCode, range: Range, message: String) -> Result {
    let hint = code.hint().map(String::from);
    let example = code.example().map(String::from);
    let pos = range.start.clone();
    Result {
        severity: Severity::Warning,
        code,
        message,
        pos,
        hint,
        example,
        span: Some(range),
        ..Result::default()
    }
}

fn from_schema(r: schema::Result) -> Result {
    let sev = match r.severity {
        schema::Severity::Error => Severity::Error,
        schema::Severity::Warning | schema::Severity::Info => Severity::Warning,
    };
    let span = Some(Range::point(r.pos.clone()));
    Result {
        severity: sev,
        code: FindingCode::Schema(r.code),
        message: r.message,
        pos: r.pos,
        span,
        ..Result::default()
    }
}

// ── validator 1: header fields ─────────────────────────────────────────────────

fn check_header_fields(spec: &SpecFile, s: &schema::Schema) -> Vec<Result> {
    let mut results = Vec::new();

    let mut first_seen: HashMap<&str, Pos> = HashMap::new();
    for hf in &spec.header_fields {
        if first_seen.contains_key(hf.key.as_str()) {
            results.push(error_at_range(
                FindingCode::DuplicateHeaderField,
                Range::point(hf.pos.clone()),
                format!("duplicate header field: {}", hf.key),
            ));
            continue;
        }
        first_seen.insert(&hf.key, hf.pos.clone());
    }

    for def in &s.core {
        if !def.required {
            continue;
        }
        if !first_seen.contains_key(def.name.as_str()) {
            results.push(error_at_range(
                FindingCode::MissingRequiredField,
                Range::point(Pos::default()),
                format!("missing required field: {}", def.name),
            ));
        }
    }

    for def in &s.extension {
        if !def.required {
            continue;
        }
        if !first_seen.contains_key(def.name.as_str()) {
            results.push(error_at_range(
                FindingCode::MissingRequiredExtensionField,
                Range::point(Pos::default()),
                format!("missing required extension field: {}", def.name),
            ));
        }
    }

    let mut validated: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let upper_re_check = |k: &str| k.chars().any(|c| c.is_ascii_uppercase());

    for hf in &spec.header_fields {
        if validated.contains(hf.key.as_str()) {
            continue;
        }
        validated.insert(&hf.key);

        if let Some((def, is_core)) = s.lookup(&hf.key) {
            if !is_core && upper_re_check(&hf.key) {
                results.push(error_at_range(
                    FindingCode::ExtensionKeyNotLowercase,
                    Range::point(hf.pos.clone()),
                    format!("extension field key {:?} MUST be lowercase", hf.key),
                ));
                continue;
            }
            for r in schema::validate(&hf.key, &hf.value, hf.pos.clone(), def) {
                results.push(from_schema(r));
            }
        } else {
            if upper_re_check(&hf.key) {
                results.push(error_at_range(
                    FindingCode::ExtensionKeyNotLowercase,
                    Range::point(hf.pos.clone()),
                    format!("extension field key {:?} MUST be lowercase", hf.key),
                ));
                continue;
            }
            if s.extension.is_empty() {
                continue;
            }
            // Compliance headers (gov-compliance): `certify-<id>`, `pending-<id>`,
            // and `waive-<id>` are dynamic keys encoding the constitution ID as a
            // suffix. They are accepted without a schema entry — registering a
            // fixed field per constitution would create churn as constitutions are
            // added or retired. Any lowercase key matching one of these three
            // prefixes is silently recognised and no `UnknownExtensionField`
            // warning is emitted.
            if hf.key.starts_with("certify-")
                || hf.key.starts_with("pending-")
                || hf.key.starts_with("waive-")
            {
                continue;
            }
            results.push(warning_at_range(
                FindingCode::UnknownExtensionField,
                Range::point(hf.pos.clone()),
                format!("unknown extension field: {}", hf.key),
            ));
        }
    }

    results
}

// ── validator 2: non-empty blocks ─────────────────────────────────────────────

// M5: typed projection of a block's "declared but empty" state. Pre-fix the
// validator gated on `pos.line > 0`, dropping the finding for blocks that the
// parser tracked via a `_set` flag but where the `_pos` was zero (e.g.
// programmatically constructed `SpecFile` values). Wrapping the (`pos`, `set`)
// pair in `BlockDeclaration` lets the validator dispatch on the typed enum
// rather than re-checking flag combinations per block kind.
enum BlockDeclaration {
    /// Parser saw the block keyword and recorded its position. `Declared` is
    /// emitted with the parser's full `Pos` so the diagnostic points at the
    /// keyword with accurate line and column.
    Declared { pos: Pos },
    /// Block keyword absent from the source. No diagnostic.
    Absent,
}

impl BlockDeclaration {
    /// Constructor for blocks tracked solely by `*_pos.line > 0`. The parser
    /// only sets `*_pos` after consuming the keyword, so a non-zero line is
    /// the canonical "declared" signal.
    fn from_pos(pos: &Pos) -> Self {
        if pos.line > 0 {
            BlockDeclaration::Declared { pos: pos.clone() }
        } else {
            BlockDeclaration::Absent
        }
    }

    /// Constructor for blocks tracked via `Option<Pos>` (today the Exports
    /// block: `SpecFile.exports_pos`). `Some(_)` is always Declared — line
    /// `0` is acceptable for programmatically constructed `SpecFile` values
    /// where the parser never ran. `None` means the block was never declared.
    fn from_optional_pos(pos: Option<&Pos>) -> Self {
        match pos {
            Some(p) => BlockDeclaration::Declared { pos: p.clone() },
            None => BlockDeclaration::Absent,
        }
    }
}

fn check_non_empty_blocks(spec: &SpecFile) -> Vec<Result> {
    // M13: dispatch via the typed `VALIDATOR_ORDER` constant from
    // `mast_lang_ast`. **VALIDATOR_ORDER diverges from PARSE_ORDER and
    // FORMAT_ORDER** — `Exports` lands after `Defines`+`Boundary` here.
    // The wire output of this validator (and Go's matching one) lists block
    // findings in this exact order; byte-parity depends on it.
    //
    // The "name" string still uses a hand-coded label rather than
    // `BlockKind::keyword()` because `BlockKind::Depends.keyword()` returns
    // `"Depends"` whereas this validator reports `"Depends on"` (the
    // two-word header). The match-arm bodies below produce the canonical
    // legacy labels.
    //
    // M5: the `(pos, set)` → `BlockDeclaration` projection collapses the
    // pre-fix `pos.line > 0 && len == 0` test into a typed two-arm match —
    // declared-but-empty always fires, regardless of whether the parser
    // recorded a line number.
    let mut results = Vec::new();
    for kind in VALIDATOR_ORDER {
        let (decl, len, name) = match kind {
            BlockKind::References => (
                BlockDeclaration::from_pos(&spec.references_pos),
                spec.references.len(),
                "References",
            ),
            BlockKind::Targets => (
                BlockDeclaration::from_pos(&spec.targets_pos),
                spec.targets.len(),
                "Targets",
            ),
            BlockKind::Depends => (
                BlockDeclaration::from_pos(&spec.depends_pos),
                spec.deps.len(),
                "Depends on",
            ),
            BlockKind::Defines => (
                BlockDeclaration::from_pos(&spec.define_pos),
                spec.defines.len(),
                "Define",
            ),
            BlockKind::Boundary => (
                BlockDeclaration::from_pos(&spec.boundary_pos),
                spec.boundary.len(),
                "Boundary",
            ),
            BlockKind::Exports => (
                BlockDeclaration::from_optional_pos(spec.exports_pos.as_ref()),
                spec.exports.len(),
                "Exports",
            ),
            // `gov-constitution` R7: Tiers block — not yet in SpecFile;
            // skip the emptiness check until the AST supports it.
            BlockKind::Tiers => continue,
        };
        if let BlockDeclaration::Declared { pos } = decl {
            if len == 0 {
                results.push(error_at_range(
                    FindingCode::EmptyBlock,
                    Range::point(pos),
                    format!("block {:?} requires at least one entry", name),
                ));
            }
        }
    }
    results
}

// ── validator 3: boundary directions ──────────────────────────────────────────

fn check_boundary_directions(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    for b in &spec.boundary {
        // `Direction::Unknown(literal)` is the parser's escape hatch for
        // anything other than `in`/`out`; flag it with a message matching Go's
        // `lint.go:229` (`invalid boundary direction %q; valid: in, out`).
        if let Direction::Unknown(literal) = &b.direction {
            // R1 range_threading: BoundaryEntry now carries `entry_range`
            // covering the direction token. Use it when the parser populated
            // the field; fall back to point anchor for hand-built nodes.
            let msg = format!("invalid boundary direction {:?}; valid: in, out", literal);
            if !b.entry_range.is_zero() {
                results.push(error_at_range(
                    FindingCode::InvalidBoundaryDirection,
                    b.entry_range.clone(),
                    msg,
                ));
            } else {
                results.push(error_at_range(
                    FindingCode::InvalidBoundaryDirection,
                    Range::point(b.pos.clone()),
                    msg,
                ));
            }
        }
    }
    results
}

// ── validator 4: duplicate defines ────────────────────────────────────────────

fn check_duplicate_defines(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    // Track first-seen line + name_range so the second occurrence can
    // populate `related` with the original entry's extent (R1
    // related_default_empty). Falls back to line-only when name_range is
    // a zero-extent (hand-built AST nodes).
    let mut seen: HashMap<&str, (usize, Range)> = HashMap::new();
    for d in &spec.defines {
        if let Some((first_line, first_range)) = seen.get(d.name.as_str()).cloned() {
            let msg = format!(
                "duplicate Define entry {:?} (first defined on line {})",
                d.name, first_line
            );
            let mut r = if !d.name_range.is_zero() {
                error_at_range(FindingCode::DuplicateDefine, d.name_range.clone(), msg)
            } else {
                error_at_range(
                    FindingCode::DuplicateDefine,
                    Range::point(d.pos.clone()),
                    msg,
                )
            };
            if !first_range.is_zero() {
                r.related.push(first_range);
            }
            results.push(r);
        } else {
            seen.insert(&d.name, (d.pos.line, d.name_range.clone()));
        }
    }
    results
}

// ── validator 5: weasel words ──────────────────────────────────────────────────

const WEASEL_WORDS: &[&str] = &[
    "approximately",
    "should",
    "reasonably",
    "a few",
    "some",
    "probably",
    "maybe",
    "might",
    "roughly",
    "around",
    "about",
    "fairly",
    "quite",
    "generally",
    "often",
    "usually",
    "sometimes",
];

/// Aho-Corasick automaton compiled once per process from `WEASEL_WORDS`.
///
/// Replaces the previous per-call `text.to_lowercase()` + per-word substring
/// loop. AC scans the input in a single linear pass and yields every
/// pattern hit; we still own the word-boundary check (the byte test for
/// `[A-Za-z0-9_]` on either side of the match) so behavior is preserved.
///
/// Case-insensitivity is delegated to AC's `ascii_case_insensitive` flag,
/// which is correct for the corpus (mast-spec content is ASCII-flat by
/// convention). The trade against the prior `to_lowercase()` call is that
/// non-ASCII case-folding is no longer applied — acceptable because the
/// existing weasel words are themselves ASCII and the project conventions
/// in `lang/AGENTS.md` keep spec text within ASCII.
fn weasel_ac() -> &'static AhoCorasick {
    static AC: OnceLock<AhoCorasick> = OnceLock::new();
    AC.get_or_init(|| {
        AhoCorasick::builder()
            .ascii_case_insensitive(true)
            .build(WEASEL_WORDS)
            .expect("WEASEL_WORDS is a non-empty list of valid literal patterns")
    })
}

/// Returns true if `bytes[abs..end]` is bordered by non-`[A-Za-z0-9_]` on
/// both sides (or by start/end of input). Same byte-level definition the
/// pre-AC `word_boundary_match` used; lifted to a free helper so `scan_weasel`
/// reads as "AC finds candidates → boundary filter → dedup → emit."
fn is_word_boundary(bytes: &[u8], abs: usize, end: usize) -> bool {
    let before_ok = abs == 0 || (!bytes[abs - 1].is_ascii_alphanumeric() && bytes[abs - 1] != b'_');
    let after_ok =
        end >= bytes.len() || (!bytes[end].is_ascii_alphanumeric() && bytes[end] != b'_');
    before_ok && after_ok
}

// ── prose-width validator (prose-width spec) ───────────────────────────────
//
// Errors when an in-scope prose physical line exceeds the configured width and
// could be shortened by wrapping. In scope: Define/Boundary values, constraint
// values, invariant body text, rule clause text (Given/When/Then), and open
// markers. The canonical formatter reflows multi-line continuation prose and
// folds over-budget clauses into `|` blocks; this validator is the enforcement
// half -- an over-budget *one-line* value (never auto-wrapped in steady state)
// is flagged so the author wraps it (or runs `mast lint fmt --wrap`).
//
// A line is NOT flagged when it cannot be shortened by wrapping: it carries a
// path/anchor (`@file=`) -- the user-chosen exemption -- or it is a single
// unbreakable wrap unit (a long word, path, or a `"..."` / `` `...` `` span the
// reflow keeps whole). The column math mirrors the formatter's emit helpers so
// a canonically-formatted corpus produces zero findings.

/// Count quote-aware wrap units in `content`: whitespace splits, but a balanced
/// `"..."` / `` `...` `` span counts as one unit (its interior spaces are not
/// break points). `> 1` means the line has a usable break point. Mirrors
/// `mast_lang_format::wrap_units` (duplicated -- lint must not depend on the
/// formatter crate per build-topology).
fn wrap_unit_count(content: &str) -> usize {
    let mut count = 0usize;
    let mut in_unit = false;
    let mut open: Option<char> = None;
    for ch in content.chars() {
        match open {
            Some(delim) => {
                if ch == delim {
                    open = None;
                }
            }
            None => {
                if ch == '"' || ch == '`' {
                    if !in_unit {
                        count += 1;
                        in_unit = true;
                    }
                    open = Some(ch);
                } else if ch.is_whitespace() {
                    in_unit = false;
                } else if !in_unit {
                    count += 1;
                    in_unit = true;
                }
            }
        }
    }
    count
}

/// A physical line beginning at column `start_col` with body `content` is a
/// width violation iff it exceeds `width` and is breakable (more than one wrap
/// unit -- otherwise wrapping cannot shorten it). Callers are responsible for
/// exempting `@file=` lines before calling this function.
fn prose_line_violation(start_col: usize, content: &str, width: usize) -> bool {
    if start_col + content.len() <= width {
        return false;
    }
    wrap_unit_count(content) > 1
}

/// Returns true iff any segment in `segs` is a `FileRef` — used to exempt
/// lines that are file/anchor references from the width check per R3
/// `exempt_unbreakable`. For plain-string values (Defines, Boundary, pipe
/// block bodies) callers use a `contains("@file=")` substring guard instead.
fn segments_has_file_ref(segs: &[RuleSegment]) -> bool {
    segs.iter()
        .any(|s| matches!(s, RuleSegment::FileRef { .. }))
}

/// Emit one finding (the widest offending line) for a prose value, given the
/// physical lines it formats to as `(start_col, body)` pairs. Lines carrying
/// `@file=` have already been filtered out by the callers; this function only
/// sees non-exempt candidates.
fn prose_width_finding(
    lines: &[(usize, &str)],
    width: usize,
    pos: &Pos,
    what: &str,
) -> Option<Result> {
    let worst = lines
        .iter()
        .filter(|(col, body)| prose_line_violation(*col, body, width))
        .map(|(col, body)| col + body.len())
        .max()?;
    Some(error_at_range(
        FindingCode::ProseLineTooWide,
        Range::point(pos.clone()),
        format!("{what} line is {worst} columns, over the {width}-column line-width budget"),
    ))
}

/// Physical lines for continuation prose: line 0 begins at `first_col`, every
/// continuation line at `cont_col` (the formatter's `with_continuation`).
fn continuation_lines(value: &str, first_col: usize, cont_col: usize) -> Vec<(usize, &str)> {
    value
        .split('\n')
        .enumerate()
        .map(|(i, body)| (if i == 0 { first_col } else { cont_col }, body))
        .collect()
}

/// Physical lines for a pipe block body: every body line appears at `col`
/// (2 chars for `| ` framing already included in the caller's `cont_col`).
/// The `value` string contains the raw body with `\n`-separated lines.
fn pipe_block_lines(value: &str, col: usize) -> Vec<(usize, &str)> {
    value.split('\n').map(|body| (col, body)).collect()
}

/// The normative-prefixed constraint key as the formatter emits it
/// (`MUST foo`, or just `foo`).
fn constraint_key_str(c: &mast_lang_ast::Constraint) -> String {
    if c.normative.is_empty() {
        c.key.clone()
    } else {
        format!("{} {}", c.normative.as_str(), c.key)
    }
}

fn check_prose_width(spec: &SpecFile, width: usize) -> Vec<Result> {
    let mut out = Vec::new();
    // No budget threaded (no mast.toml line_width): the policy does not apply.
    if width == 0 {
        return out;
    }

    // Define: `  name: value` (first col 2 + name + 2), continuation 4.
    // Pipe block (`multiline`) body lines appear at col 4 (`  | body`).
    // `@file=` lines are exempt per R3 `exempt_unbreakable` (substring check
    // since Define values are plain strings, not segmented).
    for d in &spec.defines {
        let lines = if d.multiline {
            // Physical line: `    | body` (CONT_INDENT_BLOCK=4 + "| "=2 = 6).
            pipe_block_lines(&d.value, 6)
        } else {
            continuation_lines(&d.value, 2 + d.name.len() + 2, 4)
        };
        let filtered: Vec<_> = lines
            .iter()
            .filter(|(_, body)| !body.contains("@file="))
            .copied()
            .collect();
        out.extend(prose_width_finding(
            &filtered,
            width,
            &d.pos,
            "Define value",
        ));
    }

    // Boundary: `  <dir>: text`, continuation 4.
    // Pipe block body lines appear at col 4 (`  | body`).
    for b in &spec.boundary {
        let dir = b.direction.as_str();
        let lines = if b.multiline {
            // Physical line: `    | body` (CONT_INDENT_BLOCK=4 + "| "=2 = 6).
            pipe_block_lines(&b.text, 6)
        } else {
            continuation_lines(&b.text, 2 + dir.len() + 2, 4)
        };
        let filtered: Vec<_> = lines
            .iter()
            .filter(|(_, body)| !body.contains("@file="))
            .copied()
            .collect();
        out.extend(prose_width_finding(
            &filtered,
            width,
            &b.pos,
            "Boundary value",
        ));
    }

    // Rule clauses (Given/When/Then) are NOT checked here: a clause has no
    // inline-continuation form, so the formatter folds an over-budget clause
    // into a `|` block (width-based, in steady state and migration alike) and
    // `mast lint fmt --check` enforces that canonical shape. Measuring clauses
    // here would also false-positive on a single-body-line `|` block, which
    // re-parses indistinguishably from inline.
    for r in &spec.rules {
        for c in &r.constraints {
            out.extend(constraint_width_finding(c, width));
        }
        for m in &r.open_markers {
            // `    open: value` -> first col 4 + len("open: ") = 10, cont 6.
            // OpenMarker has no pipe-block form; always inline.
            let lines = continuation_lines(&m.value, 4 + "open: ".len(), 6);
            let filtered: Vec<_> = lines
                .iter()
                .filter(|(_, body)| !body.contains("@file="))
                .copied()
                .collect();
            out.extend(prose_width_finding(&filtered, width, &m.pos, "open marker"));
        }
    }

    for inv in &spec.invariant_entries {
        let body = mast_lang_ast::render_segments(&inv.text);
        // Invariant body sits at 2 cols and continues at 2 cols.
        let lines = continuation_lines(&body, 2, 2);
        let filtered: Vec<_> = lines
            .iter()
            .filter(|(_, body)| !body.contains("@file="))
            .copied()
            .collect();
        out.extend(prose_width_finding(
            &filtered,
            width,
            &inv.pos,
            "Invariant text",
        ));
        for c in &inv.constraints {
            out.extend(constraint_width_finding(c, width));
        }
    }

    out
}

/// Width finding for a single constraint (rule- or invariant-level).
/// For inline constraints: `4 + key + 2` first col, 6-space continuation.
/// For pipe block constraints: body lines at col 6 (`    | body`).
/// `@file=` exemption uses segment-kind check for inline values;
/// substring check for pipe block body text.
fn constraint_width_finding(c: &mast_lang_ast::Constraint, width: usize) -> Option<Result> {
    if c.multiline {
        // Pipe block body: `      | body` (CONT_INDENT_CONSTRAINT=6 + "| "=2 = 8).
        // Exempt lines whose raw body text carries an `@file=` reference
        // (substring check, since pipe block bodies are not segmented).
        let value = c.value_text();
        let lines = pipe_block_lines(&value, 8);
        let filtered: Vec<_> = lines
            .iter()
            .filter(|(_, body)| !body.contains("@file="))
            .copied()
            .collect();
        return prose_width_finding(&filtered, width, &c.pos, "Constraint value");
    }
    // Inline constraint: exempt the whole line if any segment is a FileRef
    // (by node kind per R3 `exempt_unbreakable`).
    if segments_has_file_ref(&c.value) {
        return None;
    }
    let value = c.value_text();
    let lines = continuation_lines(&value, 4 + constraint_key_str(c).len() + 2, 6);
    prose_width_finding(&lines, width, &c.pos, "Constraint value")
}

fn scan_weasel(text: &str, location: &str, pos: Pos) -> Vec<Result> {
    let bytes = text.as_bytes();
    // Dedup by pattern_id: if the same word appears twice in `text`, the
    // legacy loop emitted exactly one finding; preserve that.
    let mut hit_ids: BTreeSet<usize> = BTreeSet::new();
    for m in weasel_ac().find_iter(text) {
        if is_word_boundary(bytes, m.start(), m.end()) {
            hit_ids.insert(m.pattern().as_usize());
        }
    }
    hit_ids
        .into_iter()
        .map(|i| {
            error_at_range(
                FindingCode::WeaselWord,
                Range::point(pos.clone()),
                format!("weasel word {:?} in {}", WEASEL_WORDS[i], location),
            )
        })
        .collect()
}

/// Weasel-word findings for a single constraint, read through the
/// [`ConstraintItem`] view (Prep 1: decoupled from the concrete `Constraint`).
///
/// Phase B (1B): walks `RuleSegment::Text` segments only — hedges inside
/// placeholder/symbol/fileref/quoted-string content are not English prose and
/// shouldn't be flagged. Triple-quote bodies arrive as a single Text segment
/// so multi-line bodies still scan as before. Behaviour is byte-identical to
/// the prior inline loop.
fn constraint_weasel_findings(c: &dyn ConstraintItem) -> Vec<Result> {
    let mut results = Vec::new();
    let loc = format!("constraint {:?}", c.key());
    for seg in c.value_segments() {
        if let RuleSegment::Text { value, .. } = seg {
            results.extend(scan_weasel(value, &loc, c.pos()));
        }
    }
    results
}

fn check_weasel_words(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    for rule in &spec.rules {
        for seg in &rule.given {
            if let RuleSegment::Text { value, .. } = seg {
                results.extend(scan_weasel(value, "Given text", rule.given_pos.clone()));
            }
        }
        for seg in &rule.then {
            if let RuleSegment::Text { value, .. } = seg {
                results.extend(scan_weasel(value, "Then text", rule.then_pos.clone()));
            }
        }
        for seg in &rule.when {
            if let RuleSegment::Text { value, .. } = seg {
                results.extend(scan_weasel(value, "When text", rule.when_pos.clone()));
            }
        }
        for c in &rule.constraints {
            results.extend(constraint_weasel_findings(c));
        }
        for m in &rule.open_markers {
            results.extend(scan_weasel(&m.value, "open marker", m.pos.clone()));
        }
    }
    for d in &spec.defines {
        if d.value.starts_with("@file=") {
            continue;
        }
        results.extend(scan_weasel(
            &d.value,
            &format!("definition {:?}", d.name),
            d.pos.clone(),
        ));
    }
    results
}

// ── validator 6: open markers ──────────────────────────────────────────────────

fn check_open_markers(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    for rule in &spec.rules {
        for m in &rule.open_markers {
            results.push(warning_at_range(
                FindingCode::OpenMarker,
                Range::point(m.pos.clone()),
                format!("open marker: {}", m.value),
            ));
        }
    }
    results
}

// ── validator 7: completeness ──────────────────────────────────────────────────

fn check_completeness(spec: &SpecFile) -> Vec<Result> {
    // R3: `queued` aliases `pending` for per-file validators — both are exempt
    // from the active/amended rule-count requirement. Matching on the
    // active/amended arm only (rather than enumerating exemptions) keeps the
    // alias implicit, but it's worth noting that Lifecycle::{New, Queued}
    // both fall through the wildcard.
    match spec.status {
        Lifecycle::Active | Lifecycle::Amended if spec.rules.is_empty() => {
            vec![error_at_range(
                FindingCode::MissingRule,
                Range::point(Pos::default()),
                format!("{} spec must have at least 1 rule", spec.status.as_str()),
            )]
        }
        _ => vec![],
    }
}

// ── validator 8: placeholders ──────────────────────────────────────────────────

// L2: typed projection of placeholder names so per-file lint dispatches
// structurally instead of substring-checking for `.`. `Local(name)` is what
// per-file lint can verify; `CrossSpec { spec, term }` is the linker's
// concern (`verify_unresolved_refs` resolves through `Depends on`); `Malformed`
// is reserved for shapes per-file lint cannot interpret (today none — kept as
// the §8.1 escape hatch so a future malformed name routes here without
// reshuffling control flow).
//
// Per task constraint "types over conditionals": parsing the placeholder name
// once at the boundary makes per-file lint's "skip dotted" behavior a one-line
// match arm rather than an `if name.contains('.')` test scattered across
// every consumer.
#[derive(Debug, Clone, PartialEq, Eq)]
enum PlaceholderRef {
    /// `{foo}` — resolves against the spec's own `Define` block.
    Local(String),
    /// `{spec.term}` — cross-spec; per-file lint cannot resolve, the linker's
    /// `verify_unresolved_refs` handles it.
    #[allow(dead_code)] // fields read via `match` arms; no direct accessor today.
    CrossSpec { spec: String, term: String },
    /// Reserved for shapes per-file lint cannot interpret. Today none —
    /// every parsed placeholder name is either dotted (CrossSpec) or not
    /// (Local). Kept as the §8.1 escape hatch so a future malformed name
    /// can route here without reshaping control flow.
    #[allow(dead_code)]
    Malformed(String),
}

impl PlaceholderRef {
    fn from_name(name: &str) -> Self {
        match name.split_once('.') {
            Some((spec, term)) => PlaceholderRef::CrossSpec {
                spec: spec.to_string(),
                term: term.to_string(),
            },
            None => PlaceholderRef::Local(name.to_string()),
        }
    }
}

/// Collects placeholders along with the position of their containing clause
/// (`given_pos` / `when_pos` / `then_pos`). De-duplicates by raw name; the
/// first-seen position wins so the finding points at the first occurrence.
fn collect_placeholders_with_line(spec: &SpecFile) -> Vec<(String, Pos)> {
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out: Vec<(String, Pos)> = Vec::new();
    for rule in &spec.rules {
        let clauses = [
            (&rule.given, rule.given_pos.clone()),
            (&rule.when, rule.when_pos.clone()),
            (&rule.then, rule.then_pos.clone()),
        ];
        for (segs, pos) in &clauses {
            for seg in *segs {
                if let RuleSegment::Placeholder { name, .. } = seg {
                    if !name.is_empty() && seen.insert(name.clone()) {
                        out.push((name.clone(), pos.clone()));
                    }
                }
            }
        }
    }
    out
}

fn check_placeholders(spec: &SpecFile) -> Vec<Result> {
    if spec.extends.is_some() {
        return vec![];
    }
    let defined: std::collections::HashSet<&str> =
        spec.defines.iter().map(|d| d.name.as_str()).collect();
    // `lang-march` R24: a `uses { kind:Name, ... } from <id>` statement
    // makes `Name` a directly-resolvable cross-layer reference, so
    // `{Name}` in rule text is NOT an unresolved-placeholder. The linker
    // handles the cross-layer side of the lookup; this per-file pass
    // just acknowledges the name to avoid double-reporting.
    let used_names: std::collections::HashSet<&str> = spec
        .uses
        .iter()
        .flat_map(|u| u.entries.iter().map(|e| e.name.as_str()))
        .collect();
    let mut results = Vec::new();
    for (raw_name, pos) in collect_placeholders_with_line(spec) {
        // L2: typed dispatch — per-file lint only validates `Local` refs.
        // `CrossSpec` is the linker's concern; `Malformed` is the §8.1
        // escape hatch (today unreachable, since `from_name` only returns
        // Local or CrossSpec).
        match PlaceholderRef::from_name(&raw_name) {
            PlaceholderRef::Local(name) => {
                if !defined.contains(name.as_str()) && !used_names.contains(name.as_str()) {
                    // L3: report the position of the containing clause, not default.
                    let mut finding = error_at_range(
                        FindingCode::UnresolvedPlaceholder,
                        Range::point(pos),
                        format!("unresolved placeholder: {{{}}}", name),
                    );
                    if let Some(hint) = regex_quantifier_hint(&name) {
                        finding.hint = Some(hint);
                    }
                    results.push(finding);
                }
            }
            PlaceholderRef::CrossSpec { .. } | PlaceholderRef::Malformed(_) => {
                // Linker handles cross-spec refs via `verify_unresolved_refs`.
            }
        }
    }
    results
}

/// Teaching hint for the regex-brace-quantifier trap (foreign-blind eval P6):
/// `{3}`, `{3,}`, `{,32}`, or `{3,32}` inside prose — even inside a backticked
/// literal — parses as a placeholder, and the placeholder grammar has no
/// escape. Returns `Some(hint)` when the unresolved name looks like a
/// quantifier (digits with at most one comma), so the finding teaches the
/// workaround instead of leaving the author to weaken a pinned regex.
fn regex_quantifier_hint(name: &str) -> Option<String> {
    let trimmed = name.trim();
    let quantifier_shaped = !trimmed.is_empty()
        && trimmed.chars().any(|c| c.is_ascii_digit())
        && trimmed.chars().all(|c| c.is_ascii_digit() || c == ',')
        && trimmed.matches(',').count() <= 1;
    if !quantifier_shaped {
        return None;
    }
    Some(format!(
        "`{{{name}}}` looks like a regex brace quantifier, not a placeholder reference; \
         `{{...}}` always parses as a placeholder (even inside backticks) and has no escape — \
         move the exact regex into a Define entry value (Define values are not \
         placeholder-parsed) and reference it as `{{term}}`, or spell the repetition out in \
         prose",
    ))
}

// ── validator 9: rationale keys ────────────────────────────────────────────────

/// Rationale-key finding for a single constraint, read through the
/// [`ConstraintItem`] view (Prep 1). Returns `Some` when the key is one of the
/// motivation keys (`rationale` / `reason`).
fn rationale_key_finding(c: &dyn ConstraintItem) -> Option<Result> {
    if matches!(c.key(), "rationale" | "reason") {
        Some(warning_at_range(
            FindingCode::RationaleKey,
            Range::point(c.pos()),
            format!(
                "constraint key {:?} expresses rationale, not behavior; \
                 consider moving to a design doc or converting to open:",
                c.key()
            ),
        ))
    } else {
        None
    }
}

fn check_rationale_keys(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    for rule in &spec.rules {
        for c in &rule.constraints {
            results.extend(rationale_key_finding(c));
        }
    }
    results
}

// ── validator 10: new-spec open markers ────────────────────────────────────────

fn check_new_spec_open_markers(spec: &SpecFile) -> Vec<Result> {
    // R3: `queued` aliases `pending` — the open-marker advisory applies to both
    // statuses since neither has implementation yet.
    if !matches!(spec.status, Lifecycle::Pending | Lifecycle::Queued) || spec.rules.is_empty() {
        return vec![];
    }
    if spec.rules.iter().any(|r| !r.open_markers.is_empty()) {
        return vec![];
    }
    vec![warning_at_range(
        FindingCode::NewSpecMissingOpenMarkers,
        Range::point(Pos::default()),
        "pending spec has rules but no open: markers; review constraints for undecided values"
            .to_string(),
    )]
}

// ── validator 11: rule status ──────────────────────────────────────────────────

/// Closed set of valid rule-chip status words, in canonical order.
/// Mirrors Go's `validRuleStatuses` and is the target named by spec
/// `lint-per-file-chips` (`$chip_valid_set`). Note this is distinct from
/// the spec-level status set (which adds `draft` and `queued`).
pub fn valid_rule_statuses() -> &'static [&'static str] {
    &["pending", "active", "amended", "retired"]
}

fn check_rule_status(spec: &SpecFile) -> Vec<Result> {
    let symbol_table: std::collections::HashSet<&str> = spec
        .references
        .iter()
        .map(|r| r.symbol.as_str())
        .chain(spec.targets.iter().map(|r| r.symbol.as_str()))
        .collect();

    let mut results = Vec::new();
    for rule in &spec.rules {
        if matches!(rule.rule_status, Lifecycle::Unset) {
            let range = if !rule.rule_id_range.is_zero() {
                rule.rule_id_range.clone()
            } else if rule.rule_id_pos.line > 0 {
                Range::point(rule.rule_id_pos.clone())
            } else {
                Range::point(rule.given_pos.clone())
            };
            results.push(error_at_range(
                FindingCode::MissingRuleStatusChip,
                range,
                "rule is missing a status chip; add [pending], [active term], [amended term], or [retired]"
                    .to_string(),
            ));
            continue;
        }
        let chip_pos = Range::point(rule.rule_stat_pos.clone());
        // Rule [draft] is NOT a valid rule chip (only spec status accepts
        // draft); per §8.1 the parser preserves the literal in
        // `Lifecycle::Unknown(...)`, but `Lifecycle::Draft` itself is also
        // invalid here because Go's `validRuleStatuses` excludes it.
        match &rule.rule_status {
            Lifecycle::Pending | Lifecycle::Active | Lifecycle::Amended | Lifecycle::Retired => {}
            Lifecycle::Unset => unreachable!("Unset handled above"),
            other => {
                results.push(error_at_range(
                    FindingCode::InvalidRuleStatus,
                    chip_pos.clone(),
                    format!(
                        "invalid rule status {:?}; valid: pending, active, amended, retired",
                        other.as_str()
                    ),
                ));
                continue;
            }
        }
        match &rule.rule_status {
            Lifecycle::Pending if !rule.anchors.is_empty() => {
                results.push(error_at_range(
                    FindingCode::NewRuleHasAnchors,
                    chip_pos.clone(),
                    "rule status [pending] must not have code anchors".to_string(),
                ));
            }
            Lifecycle::Pending => {}
            Lifecycle::Active | Lifecycle::Amended => {
                if rule.anchors.is_empty() {
                    results.push(error_at_range(
                        FindingCode::ImplementedRuleMissingAnchor,
                        chip_pos.clone(),
                        format!(
                            "rule status [{}] requires at least one code anchor",
                            rule.rule_status.as_str()
                        ),
                    ));
                }
                for anchor in &rule.anchors {
                    if !symbol_table.contains(anchor.as_str()) {
                        results.push(error_at_range(
                            FindingCode::UndeclaredRuleAnchor,
                            chip_pos.clone(),
                            format!(
                                "anchor ${} is not declared in References or Targets",
                                anchor
                            ),
                        ));
                    }
                }
            }
            _ => {}
        }
        // R3: `queued` aliases `pending` here — a queued spec cannot have
        // implemented rules for the same reason a new spec cannot.
        if matches!(spec.status, Lifecycle::Pending | Lifecycle::Queued)
            && rule.rule_status == Lifecycle::Active
        {
            results.push(error_at_range(
                FindingCode::NewSpecHasActiveRule,
                chip_pos.clone(),
                format!(
                    "spec status is {:?} but rule status is [active]; \
                     a {} spec cannot have implemented rules",
                    spec.status.as_str(),
                    spec.status.as_str(),
                ),
            ));
        }
    }
    results
}

// ── validator 12: symbol table ─────────────────────────────────────────────────

fn check_symbol_table(spec: &SpecFile) -> Vec<Result> {
    // R12 `within_block`: duplication is detected *within a single block*.
    // The same symbol appearing once in References and once in Targets is
    // NOT a duplicate. Each block therefore gets its own `seen` set so a
    // cross-block declaration can never poison the within-block check — a
    // single shared map previously let a `$foo` in References swallow a
    // genuine within-Targets duplicate. R1 range_threading: track the
    // first-seen range so the emit site can thread the first occurrence
    // into `related`.
    fn scan_block<'a>(
        entries: impl Iterator<Item = (&'a str, &'a Range, &'a Pos)>,
        block_label: &str,
        results: &mut Vec<Result>,
    ) {
        let mut seen: HashMap<&'a str, Range> = HashMap::new();
        for (symbol, symbol_range, pos) in entries {
            if let Some(first_range) = seen.get(symbol) {
                let msg = format!("duplicate symbol ${symbol} in {block_label} block");
                let mut finding = if !symbol_range.is_zero() {
                    error_at_range(FindingCode::DuplicateSymbol, symbol_range.clone(), msg)
                } else {
                    error_at_range(FindingCode::DuplicateSymbol, Range::point(pos.clone()), msg)
                };
                if !first_range.is_zero() {
                    finding.related.push(first_range.clone());
                }
                results.push(finding);
                continue;
            }
            seen.insert(symbol, symbol_range.clone());
        }
    }

    let mut results = Vec::new();
    scan_block(
        spec.references
            .iter()
            .map(|r| (r.symbol.as_str(), &r.symbol_range, &r.pos)),
        "References",
        &mut results,
    );
    scan_block(
        spec.targets
            .iter()
            .map(|r| (r.symbol.as_str(), &r.symbol_range, &r.pos)),
        "Targets",
        &mut results,
    );
    results
}

// ── validator 13: define no file refs ─────────────────────────────────────────

fn check_define_no_file_refs(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    for d in &spec.defines {
        if d.value.starts_with("@file=") {
            let msg = format!(
                "Define entry {:?} uses @file= value; move file references to \
                 References or Targets with a $symbol declaration",
                d.name
            );
            // R1 range_threading: anchor at the define name token when
            // the parser populated `name_range`.
            if !d.name_range.is_zero() {
                results.push(error_at_range(
                    FindingCode::DefineUsesFileRef,
                    d.name_range.clone(),
                    msg,
                ));
            } else {
                results.push(error_at_range(
                    FindingCode::DefineUsesFileRef,
                    Range::point(d.pos.clone()),
                    msg,
                ));
            }
        }
    }
    results
}

// ── validator 14: exports valid ────────────────────────────────────────────────

fn check_exports_valid(spec: &SpecFile) -> Vec<Result> {
    if spec.exports.is_empty() {
        return vec![];
    }
    let defined: std::collections::HashSet<&str> =
        spec.defines.iter().map(|d| d.name.as_str()).collect();
    let mut results = Vec::new();
    // Within-block duplicate detection: the same name listed twice in an
    // Exports block is an Error, mirroring how duplicate Define entries are
    // rejected (DuplicateDefine, Error severity). `seen` tracks the first
    // occurrence's range so the second emit can thread it into `related`.
    let mut seen: HashMap<&str, Range> = HashMap::new();
    for e in &spec.exports {
        if let Some(first_range) = seen.get(e.name.as_str()) {
            let msg = format!("duplicate export {:?} in Exports block", e.name);
            let mut finding = if !e.name_range.is_zero() {
                error_at_range(FindingCode::DuplicateExport, e.name_range.clone(), msg)
            } else {
                error_at_range(
                    FindingCode::DuplicateExport,
                    Range::point(e.pos.clone()),
                    msg,
                )
            };
            if !first_range.is_zero() {
                finding.related.push(first_range.clone());
            }
            results.push(finding);
            // A duplicate is still subject to the not-defined check below, so
            // don't `continue` — fall through to report both issues if both
            // apply, matching the per-entry independence of other validators.
        } else {
            seen.insert(e.name.as_str(), e.name_range.clone());
        }
        if !defined.contains(e.name.as_str()) {
            let msg = format!("exported name {:?} is not defined in Define block", e.name);
            // R1 range_threading: anchor at the export name token when the
            // parser populated `name_range`.
            if !e.name_range.is_zero() {
                results.push(error_at_range(
                    FindingCode::ExportNotDefined,
                    e.name_range.clone(),
                    msg,
                ));
            } else {
                results.push(error_at_range(
                    FindingCode::ExportNotDefined,
                    Range::point(e.pos.clone()),
                    msg,
                ));
            }
        }
    }
    results
}

// ── validator 15: rule IDs ─────────────────────────────────────────────────────

fn check_rule_ids(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    // R1 range_threading: track first-seen line + range so DuplicateRuleId
    // can anchor at the second occurrence's rule_id_range and surface the
    // first occurrence in `related`.
    let mut seen: HashMap<RuleId, (usize, Range)> = HashMap::new();
    for rule in &spec.rules {
        // No `rule_id_pos.line == 0` skip: every entry in `spec.rules` is a
        // real rule that must be validated, regardless of whether it came
        // from the parser or was constructed programmatically (e.g. by
        // `mast spec patch`). Position is purely diagnostic — the finding's
        // `line` field below tolerates zero.
        if rule.rule_id.get() == 0 {
            let msg = format!("rule ID R{} must be positive", rule.rule_id);
            if !rule.rule_id_range.is_zero() {
                results.push(error_at_range(
                    FindingCode::NonPositiveRuleId,
                    rule.rule_id_range.clone(),
                    msg,
                ));
            } else {
                results.push(error_at_range(
                    FindingCode::NonPositiveRuleId,
                    Range::point(rule.rule_id_pos.clone()),
                    msg,
                ));
            }
        }
        if let Some((first_line, first_range)) = seen.get(&rule.rule_id).cloned() {
            let msg = format!(
                "duplicate rule ID R{} (first on line {})",
                rule.rule_id, first_line
            );
            let mut finding = if !rule.rule_id_range.is_zero() {
                error_at_range(
                    FindingCode::DuplicateRuleId,
                    rule.rule_id_range.clone(),
                    msg,
                )
            } else {
                error_at_range(
                    FindingCode::DuplicateRuleId,
                    Range::point(rule.rule_id_pos.clone()),
                    msg,
                )
            };
            if !first_range.is_zero() {
                finding.related.push(first_range);
            }
            results.push(finding);
        } else {
            seen.insert(
                rule.rule_id,
                (rule.rule_id_pos.line, rule.rule_id_range.clone()),
            );
        }
    }
    results
}

// ── validator: rules-section invariant IDs (mast/3 `Invariant I<n>`) ───────────
//
// Mirrors `check_rule_ids` (positivity + uniqueness) and `check_rule_status`
// (chip-value validity) but over `SpecFile.invariant_entries` — the mast/3
// rules-section `Invariant I<n>[.name] [status]` entries, distinct from the
// legacy preamble `Invariants` block (validated separately).
//
// IDCONSIST: invariant IDs are validated by exactly the same contract as rule
// IDs — within-spec uniqueness, with NO sequential-from-1 / gap / out-of-order
// constraint. The normative tiebreaker is `lint-per-file-rule-ids` (active,
// certified), whose Boundary scopes numeric-ID validation to positivity and
// uniqueness only; deliberate gaps are allowed so retired / graduated entries
// can leave numbering holes (as the live corpus already does for rules — e.g.
// `cli-api-contract`, `data-plane`). The prior `NonSequentialInvariantId`
// enforcement had no governing spec and was the sole divergence between the
// two numeric-ID validators. Two findings remain:
//
//   - DuplicateInvariantId    — same `I<n>` twice in one spec (Error), mirroring
//                               `DuplicateRuleId`.
//   - InvalidInvariantStatus  — chip literal not in {pending, active, amended,
//                               retired} (Error), mirroring `check_rule_status`.
//
// `NonSequentialInvariantId` is retained as a `FindingCode` variant for wire
// `FromStr` round-trips, but is no longer produced by any in-crate emitter.
fn check_invariant_ids(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    // Track first-seen line per I-number so the duplicate finding can name it.
    let mut seen: HashMap<u32, usize> = HashMap::new();
    for inv in &spec.invariant_entries {
        let n = inv.id.n;
        let range = Range::point(inv.pos.clone());

        // Uniqueness (parity with `check_rule_ids`).
        if let Some(first_line) = seen.get(&n).copied() {
            results.push(error_at_range(
                FindingCode::DuplicateInvariantId,
                range.clone(),
                format!("duplicate invariant ID I{n} (first on line {first_line})"),
            ));
        } else {
            seen.insert(n, inv.pos.line);
        }

        // Status chip validity (same valid set as rule chips).
        match &inv.status {
            Lifecycle::Pending | Lifecycle::Active | Lifecycle::Amended | Lifecycle::Retired => {}
            // `Unset` means no chip was written; the formatter always emits a
            // chip, and the parser records a parse error on a malformed chip,
            // so we treat a bare `Unset` as "no opinion" here rather than a
            // spurious Error. Any other literal (Draft, Queued, Unknown) is
            // invalid for an invariant chip, mirroring `check_rule_status`.
            Lifecycle::Unset => {}
            other => {
                results.push(error_at_range(
                    FindingCode::InvalidInvariantStatus,
                    range,
                    format!(
                        "invalid invariant status {:?}; valid: pending, active, amended, retired",
                        other.as_str()
                    ),
                ));
            }
        }
    }
    results
}

// ── validator 16: invariant placeholders ──────────────────────────────────────

fn check_invariant_placeholders(spec: &SpecFile) -> Vec<Result> {
    if spec.invariant_entries.is_empty() || spec.extends.is_some() {
        return vec![];
    }
    let defined: std::collections::HashSet<&str> =
        spec.defines.iter().map(|d| d.name.as_str()).collect();
    // `lang-march` R11: the resolution precedence (reserved prefix, then the
    // `uses` name table, then local Define) applies to placeholders "in rule
    // text, invariants, or a cross-layer position" — invariant bodies resolve
    // `uses`-imported names exactly like rule bodies do. Mirror
    // `check_placeholders`' acknowledgment so `{Component}` from a
    // `uses { component:Component } from <domain>` import is not a per-file
    // error in an invariant while being accepted one line down in a rule.
    let used_names: std::collections::HashSet<&str> = spec
        .uses
        .iter()
        .flat_map(|u| u.entries.iter().map(|e| e.name.as_str()))
        .collect();
    let mut results = Vec::new();
    for inv in &spec.invariant_entries {
        for seg in &inv.text {
            let name = match seg {
                RuleSegment::Placeholder { name, .. } => name,
                // Phase B (1B): non-Placeholder variants (Text, Symbol,
                // FileRef, QuotedString) are not placeholder references
                // and are skipped — those are separate concerns the
                // linter does not flag as unresolved placeholders.
                _ => continue,
            };
            // L2: typed dispatch — invariant lint, like check_placeholders,
            // can only resolve `Local` refs. `CrossSpec` is the linker's job.
            match PlaceholderRef::from_name(name) {
                PlaceholderRef::Local(local) => {
                    if !defined.contains(local.as_str()) && !used_names.contains(local.as_str()) {
                        let mut finding = error_at_range(
                            FindingCode::UnresolvedInvariantPlaceholder,
                            Range::point(inv.pos.clone()),
                            format!("unresolved placeholder {{{}}} in invariant", local),
                        );
                        if let Some(hint) = regex_quantifier_hint(&local) {
                            finding.hint = Some(hint);
                        }
                        results.push(finding);
                    }
                }
                PlaceholderRef::CrossSpec { .. } | PlaceholderRef::Malformed(_) => {
                    // Linker resolves cross-spec refs; malformed reserved.
                }
            }
        }
    }
    results
}

// ── validator 17: extends constraints ─────────────────────────────────────────

fn check_extends_constraints(spec: &SpecFile) -> Vec<Result> {
    let Some(clause) = spec.extends.as_ref() else {
        return vec![];
    };
    let mut results = Vec::new();
    if clause.spec_id == spec.spec_id {
        results.push(error_at_range(
            FindingCode::ExtendsSelfReference,
            Range::point(clause.pos.clone()),
            "extends cannot reference own spec ID".to_string(),
        ));
    }
    for d in &spec.deps {
        if d.spec_id == clause.spec_id {
            results.push(error_at_range(
                FindingCode::ExtendsDuplicatesDepends,
                Range::point(clause.pos.clone()),
                format!("extends and Depends on both reference {}", clause.spec_id),
            ));
        }
    }
    results
}

// ── validator 18: reserved constraint prefixes ────────────────────────────────

fn is_valid_suffix(s: &str) -> bool {
    mast_lang_ast::ident::is_reserved_suffix(s)
}

/// Reserved-prefix findings for a single constraint, read through the
/// [`ConstraintItem`] view (Prep 1). `seen` tracks already-observed reserved
/// keys within the current rule (for the duplicate-key check); it borrows the
/// constraint's key, so its lifetime is tied to the constraint slice the caller
/// iterates. Behaviour is byte-identical to the prior inline loop body.
fn reserved_prefix_findings<'a>(
    c: &'a dyn ConstraintItem,
    seen: &mut HashMap<&'a str, usize>,
) -> Vec<Result> {
    let mut results = Vec::new();
    let key = c.key();
    let Some((prefix, suffix)) = key.split_once('.') else {
        return results;
    };
    if !matches!(prefix, "success" | "invariant") {
        return results;
    }
    if !is_valid_suffix(suffix) {
        results.push(error_at_range(
            FindingCode::ReservedKeyBadSuffix,
            Range::point(c.pos()),
            format!(
                "reserved key {:?}: suffix must start with a lowercase letter \
                 and contain only lowercase letters, digits, and underscores",
                key
            ),
        ));
    }
    if let Some(first_line) = seen.get(key).copied() {
        results.push(error_at_range(
            FindingCode::DuplicateReservedKey,
            Range::point(c.pos()),
            format!(
                "duplicate reserved key {:?} in same rule (first on line {})",
                key, first_line
            ),
        ));
    } else {
        seen.insert(key, c.pos().line);
    }
    results
}

fn check_reserved_constraint_prefixes(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    for rule in &spec.rules {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        for c in &rule.constraints {
            results.extend(reserved_prefix_findings(c, &mut seen));
        }
    }
    results
}

// ── validator 18b: when-clause suggestion ─────────────────────────────────────
//
// Stylistic warning: when a rule's Given text contains a conditional connective
// (`if`, `once`, `unless`, `when`, `whenever`, `while`) and the rule has no
// explicit `When` clause, suggest lifting the condition out for clearer
// precondition scoping. Closed vocabulary, word-boundary match, one finding
// per rule (dedup over connective hits).

const CONDITIONAL_CONNECTIVES: &[&str] = &["if", "once", "unless", "when", "whenever", "while"];

/// Aho-Corasick automaton compiled once per process from
/// `CONDITIONAL_CONNECTIVES`. Mirrors `weasel_ac` — separate automaton because
/// the pattern set and the resulting `pattern().as_usize()` indices are
/// scoped to this vocabulary.
fn conditional_ac() -> &'static AhoCorasick {
    static AC: OnceLock<AhoCorasick> = OnceLock::new();
    AC.get_or_init(|| {
        AhoCorasick::builder()
            .ascii_case_insensitive(true)
            .build(CONDITIONAL_CONNECTIVES)
            .expect("CONDITIONAL_CONNECTIVES is a non-empty list of valid literal patterns")
    })
}

fn check_when_suggestion(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    for rule in &spec.rules {
        // Already has an explicit When clause — no suggestion needed.
        if !rule.when.is_empty() {
            continue;
        }
        // Concatenate Given text segments only; placeholders are excluded so
        // a conditional connective inside `{name}` does not trigger.
        let mut given_text = String::new();
        for seg in &rule.given {
            if let RuleSegment::Text { value, .. } = seg {
                given_text.push_str(value);
                given_text.push(' ');
            }
        }
        let bytes = given_text.as_bytes();
        let mut first_hit: Option<usize> = None;
        for m in conditional_ac().find_iter(&given_text) {
            if is_word_boundary(bytes, m.start(), m.end()) {
                first_hit = Some(m.pattern().as_usize());
                break;
            }
        }
        if let Some(idx) = first_hit {
            results.push(warning_at_range(
                FindingCode::ConditionalGivenSuggestWhen,
                Range::point(rule.given_pos.clone()),
                format!(
                    "Given contains conditional connective {:?}; consider lifting to a \
                     When clause for explicit scoping",
                    &CONDITIONAL_CONNECTIVES[idx]
                ),
            ));
        }
    }
    results
}

// ── validator 18c: success-oracle shape ───────────────────────────────────────
//
// Warning: a `success.<name>` constraint body that lacks a falsifiable anchor
// (pipe block body, backtick code span, $symbol, quoted string, @file=
// reference, or numeric comparator) reads as prose paraphrase rather than a
// mechanically-checkable predicate. Per `lang-sci` R1, reserved
// `success.<name>` constraints are intended as falsifiable test oracles —
// pure prose defeats the contract. `invariant.<name>` is intentionally
// skipped: it carries spec-wide architectural assertions whose falsifiability
// idiom differs.

/// Returns true when `value` contains a backtick-delimited code span
/// (two backticks). The lexer does not tokenize backticks today — they
/// remain inside [`RuleSegment::Text`] runs — so this byte scan stays.
fn has_backtick_pair(value: &str) -> bool {
    let bytes = value.as_bytes();
    if let Some(first) = bytes.iter().position(|&b| b == b'`') {
        return bytes[first + 1..].contains(&b'`');
    }
    false
}

/// Returns true when `value` contains a numeric comparator (`<=`, `>=`,
/// `==`, `!=`, `<`, `>`, `=`) followed (after optional spaces) by an
/// ASCII digit. The lexer does not tokenize comparators, so this byte
/// scan stays inside [`RuleSegment::Text`] runs.
fn has_numeric_comparator(value: &str) -> bool {
    let bytes = value.as_bytes();
    let n = bytes.len();
    let mut i = 0;
    while i < n {
        let b = bytes[i];
        let op_end = match b {
            b'<' | b'>' | b'!' | b'=' => {
                if i + 1 < n && bytes[i + 1] == b'=' {
                    Some(i + 2)
                } else if b == b'<' || b == b'>' || b == b'=' {
                    // Single-char `<`, `>`, `=` are valid comparators
                    // too. `!` alone is not — it requires `=`.
                    Some(i + 1)
                } else {
                    None
                }
            }
            _ => None,
        };
        if let Some(mut j) = op_end {
            while j < n && bytes[j] == b' ' {
                j += 1;
            }
            if j < n && bytes[j].is_ascii_digit() {
                return true;
            }
            i = op_end.unwrap();
        } else {
            i += 1;
        }
    }
    false
}

/// Returns true when the structured constraint value carries at least
/// one falsifiable-anchor marker. Phase B (1B) replaces the legacy
/// byte-scan dispatch with a 5-arm `match` over segment variants:
///
/// - [`RuleSegment::Placeholder`] — Define reference; falsifiable because
///   it resolves to a concrete entity at link time.
/// - [`RuleSegment::Symbol`] — `$<ident>` symbol reference.
/// - [`RuleSegment::FileRef`] — `@file=...` atomic literal.
/// - [`RuleSegment::QuotedString`] — `"..."` literal.
/// - [`RuleSegment::Text`] — falls back to two byte scans
///   ([`has_backtick_pair`], [`has_numeric_comparator`]) for the two
///   patterns the lexer does NOT tokenize today.
fn has_falsifiable_anchor(value: &[RuleSegment]) -> bool {
    for seg in value {
        match seg {
            RuleSegment::Placeholder { .. }
            | RuleSegment::Symbol { .. }
            | RuleSegment::FileRef { .. }
            | RuleSegment::QuotedString { .. } => return true,
            RuleSegment::Text { value, .. } => {
                if has_backtick_pair(value) || has_numeric_comparator(value) {
                    return true;
                }
            }
        }
    }
    false
}

/// Success-oracle-shape finding for a single constraint, read through the
/// [`ConstraintItem`] view (Prep 1). Returns `Some` for a `success.*`
/// constraint whose value carries no falsifiable anchor.
fn success_oracle_finding(c: &dyn ConstraintItem) -> Option<Result> {
    if !c.key().starts_with("success.") {
        return None;
    }
    // Triple-quote body is always falsifiable enough — skip.
    if c.multiline() {
        return None;
    }
    // Phase B (1B): structural match over `RuleSegment` variants.
    // Placeholder / Symbol / FileRef / QuotedString are immediate
    // "yes"; `Text` segments fall back to the two byte scans
    // (backticks, numeric comparators) the lexer doesn't tokenize.
    if has_falsifiable_anchor(c.value_segments()) {
        return None;
    }
    Some(warning_at_range(
        FindingCode::SuccessCriterionNotFalsifiable,
        Range::point(c.pos()),
        format!(
            "success criterion {:?} reads as prose; add a falsifiable anchor \
             (`| block`, `code span`, $symbol, \"literal\", @file=, \
             or numeric comparator)",
            c.key()
        ),
    ))
}

fn check_success_oracle_shape(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    for rule in &spec.rules {
        for c in &rule.constraints {
            results.extend(success_oracle_finding(c));
        }
    }
    results
}

// ── validator 18d: normative-style mismatch (MUST + recommendation language) ──
//
// Warning: a constraint with a `MUST` normative prefix whose body contains
// stylistic recommendation language (e.g. "prefer", "ideally", "where
// possible") reads as style guidance rather than a hard contract. Per
// `lang-sci` and the deontological-keyword research summarised in the project
// brief (Salzmann et al. 2025, arXiv:2506.11068), `MUST` and `SHOULD` are not
// interchangeable: a binary MUST/unmarked vocabulary collapses contract-vs-
// style signal that LLMs and humans both rely on. Closed recommendation-word
// vocabulary, case-insensitive word-boundary match, one finding per constraint
// (first hit only). Only plain `MUST` is policed — `MUST NOT` is its own
// category; `SHOULD` / `SHOULD NOT` / `MAY` already express style/permission.

const RECOMMENDATION_WORDS: &[&str] = &[
    "encourage",
    "favor",
    "ideally",
    "preferable",
    "preferably",
    "prefer",
    "recommend",
    "where appropriate",
    "where feasible",
    "where possible",
];

/// Aho-Corasick automaton compiled once per process from
/// `RECOMMENDATION_WORDS`. Mirrors `weasel_ac` / `conditional_ac` but uses
/// `MatchKind::LeftmostLongest` so that overlapping prefixes (e.g. `prefer`
/// vs. `preferable` / `preferably`) yield exactly one hit per occurrence —
/// the longest match wins regardless of declaration order. Without this, the
/// default `LeftmostFirst` would pick `prefer` at position 0 inside
/// `preferably`, fail the word-boundary check (next byte `a` is alphanumeric),
/// and then advance past the longer match — silently dropping the finding.
fn recommendation_ac() -> &'static AhoCorasick {
    static AC: OnceLock<AhoCorasick> = OnceLock::new();
    AC.get_or_init(|| {
        AhoCorasick::builder()
            .ascii_case_insensitive(true)
            .match_kind(MatchKind::LeftmostLongest)
            .build(RECOMMENDATION_WORDS)
            .expect("RECOMMENDATION_WORDS is a non-empty list of valid literal patterns")
    })
}

/// Normative-style-mismatch finding for a single constraint, read through the
/// [`ConstraintItem`] view (Prep 1). Returns `Some` for a plain-`MUST`
/// constraint whose body uses recommendation language.
fn normative_style_finding(c: &dyn ConstraintItem) -> Option<Result> {
    // Only plain `MUST` is policed. `MUST NOT` is its own category;
    // `SHOULD`, `SHOULD NOT`, `MAY`, and unmarked constraints are not
    // candidates for downgrade.
    if c.normative() != Normative::Must {
        return None;
    }
    // Phase B (1B): walk `RuleSegment::Text` segments only —
    // recommendation language inside placeholder/symbol/file-
    // ref/quoted-string content is not prose hedge. First hit
    // across all Text segments wins (mirrors the legacy
    // single-finding-per-constraint behaviour).
    let mut first_hit: Option<usize> = None;
    'segs: for seg in c.value_segments() {
        let RuleSegment::Text { value, .. } = seg else {
            continue;
        };
        let bytes = value.as_bytes();
        for m in recommendation_ac().find_iter(value) {
            if is_word_boundary(bytes, m.start(), m.end()) {
                first_hit = Some(m.pattern().as_usize());
                break 'segs;
            }
        }
    }
    let idx = first_hit?;
    let msg = format!(
        "MUST constraint {:?} uses recommendation language {:?}; consider \
         downgrading to SHOULD for style guidance",
        c.key(),
        RECOMMENDATION_WORDS[idx]
    );
    // R1 range_threading: anchor at the constraint key (including the leading
    // normative prefix) when the parser populated `key_range`.
    let key_range = c.key_range();
    let anchor = if !key_range.is_zero() {
        key_range
    } else {
        Range::point(c.pos())
    };
    Some(warning_at_range(
        FindingCode::MustWithStyleLanguage,
        anchor,
        msg,
    ))
}

fn check_normative_style_mismatch(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    for rule in &spec.rules {
        for c in &rule.constraints {
            results.extend(normative_style_finding(c));
        }
    }
    results
}

// ── validator 19: cite findings ───────────────────────────────────────────────

fn check_cite_findings(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    for rule in &spec.rules {
        let Some(cites_pos) = rule.cites_pos.as_ref() else {
            continue;
        };
        // empty_cite: Cites clause present but contains no entries.
        if rule.cites.is_empty() {
            results.push(error_at_range(
                FindingCode::EmptyCite,
                Range::point(cites_pos.clone()),
                "Cites clause must contain at least one entry".to_string(),
            ));
        }
        // unnamed_cite: Cites clause on a rule with rule_id == 0 (R0, non-named).
        if rule.rule_id.get() == 0 {
            results.push(error_at_range(
                FindingCode::UnnamedCite,
                Range::point(cites_pos.clone()),
                "Cites clause may only appear on a named rule (Rule R<n> where n >= 1)".to_string(),
            ));
        }
        // Per-entry: self_cite and duplicate_cite.
        let mut seen: HashMap<(String, u32), usize> = HashMap::new();
        for entry in &rule.cites {
            if entry.spec_id == spec.spec_id.as_str() && entry.rule_id == rule.rule_id.get() {
                results.push(error_at_range(
                    FindingCode::SelfCite,
                    Range::point(entry.pos.clone()),
                    format!(
                        "self-citation: {}.R{} cites itself",
                        entry.spec_id, entry.rule_id
                    ),
                ));
            }
            let key = (entry.spec_id.clone(), entry.rule_id);
            if let Some(&first_line) = seen.get(&key) {
                results.push(error_at_range(
                    FindingCode::DuplicateCite,
                    Range::point(entry.pos.clone()),
                    format!(
                        "duplicate cite entry {}.R{} (first on line {})",
                        entry.spec_id, entry.rule_id, first_line
                    ),
                ));
            } else {
                seen.insert(key, entry.pos.line);
            }
        }
    }
    results
}

fn check_spec_file_not_allowed(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    for r in &spec.references {
        let path = mast_lang_ast::file_ref_path(&r.file_ref);
        if path.ends_with(".mspec") {
            results.push(error_at_range(
                FindingCode::SpecFileNotAllowed,
                Range::point(r.pos.clone()),
                format!(
                    "References entry {:?} points at a .mspec file; use `Depends on` for \
                     spec-to-spec linkage, `Cites` for rule-to-rule pinning, or a \
                     {{spec.name}} placeholder for cross-spec defines",
                    r.symbol
                ),
            ));
        }
    }
    results
}

// ── validator 24: graduation readiness ──────────────────────────────────────

fn check_graduation_ready(spec: &SpecFile) -> Vec<Result> {
    if spec.status != Lifecycle::Pending {
        return vec![];
    }

    let numbered: Vec<_> = spec.rules.iter().filter(|r| r.rule_id.get() != 0).collect();
    if numbered.is_empty() {
        return vec![];
    }

    let all_implemented = numbered.iter().all(|r| r.rule_status != Lifecycle::Pending);

    if !all_implemented {
        return vec![];
    }

    vec![warning_at_range(
        FindingCode::GraduationReady,
        Range::point(Pos::default()),
        format!(
            "spec status is pending but all {} rules are implemented; consider graduating to active",
            numbered.len()
        ),
    )]
}

fn check_stale_design_header(spec: &SpecFile) -> Vec<Result> {
    if spec.status != Lifecycle::Active {
        return vec![];
    }
    let mut results = Vec::new();
    for hf in &spec.header_fields {
        if (hf.key == "design" || hf.key == "plan") && !hf.value.is_empty() {
            results.push(warning_at_range(
                FindingCode::StaleDesignHeader,
                Range::point(hf.pos.clone()),
                format!(
                    "active spec still carries {}: header; consider archiving the doc or removing the header",
                    hf.key
                ),
            ));
        }
    }
    results
}

fn check_design_plan_suffix(spec: &SpecFile) -> Vec<Result> {
    let mut results = Vec::new();
    for hf in &spec.header_fields {
        if hf.value.is_empty() {
            continue;
        }
        match hf.key.as_str() {
            "design" if !hf.value.ends_with("-design.md") => {
                results.push(error_at_range(
                    FindingCode::DesignHeaderBadSuffix,
                    Range::point(hf.pos.clone()),
                    format!("design: value {:?} must end in -design.md", hf.value),
                ));
            }
            "plan" if !hf.value.ends_with("-plan.md") => {
                results.push(error_at_range(
                    FindingCode::PlanHeaderBadSuffix,
                    Range::point(hf.pos.clone()),
                    format!("plan: value {:?} must end in -plan.md", hf.value),
                ));
            }
            _ => {}
        }
    }
    results
}

fn verify_header_paths(g: &SpecGraph, root: &std::path::Path) -> Vec<LinkError> {
    let mut errs = Vec::new();
    let mut ids: Vec<&SpecId> = g.specs.keys().collect();
    ids.sort();
    for id in ids {
        let sf = &g.specs[id].sf;
        for hf in &sf.header_fields {
            if (hf.key != "design" && hf.key != "plan") || hf.value.is_empty() {
                continue;
            }
            let path = std::path::Path::new(&hf.value);
            if path.is_absolute() || hf.value.contains("..") {
                errs.push(LinkError {
                    spec_id: id.clone(),
                    line: hf.pos.line,
                    severity: Severity::Error,
                    code: FindingCode::HeaderPathNotFound,
                    message: format!(
                        "{}: value must be a relative path without traversal: {}",
                        hf.key, hf.value
                    ),
                    range: Range::default(),
                    hint: None,
                });
                continue;
            }
            let abs = root.join(&hf.value);
            if std::fs::metadata(&abs).is_err() {
                errs.push(LinkError {
                    spec_id: id.clone(),
                    line: hf.pos.line,
                    severity: Severity::Error,
                    code: FindingCode::HeaderPathNotFound,
                    message: format!("{}: path does not exist: {}", hf.key, hf.value),
                    range: Range::default(),
                    hint: None,
                });
            }
        }
    }
    errs
}
