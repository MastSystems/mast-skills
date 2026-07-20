#![forbid(unsafe_code)]

use mast_lang_ast::{DefineEntry, FileKind, MarchFile, MtypesFile, SpecFile};
use mast_lint_schema as schema;
use serde::Serialize;
use std::collections::HashMap;
use std::fmt::{self, Display};
use std::marker::PhantomData;
use std::str::FromStr;

pub use mast_lang_ast::{Pos, Range, SpecId};
pub use schema::{Barrier, SchemaCode, Severity, UnknownSchemaCode};

/// In-memory override map per `lsp-adapter` R2 `lint_entry_in_memory_override`.
///
/// Maps absolute canonical paths to in-memory byte content. When [`check_with_overrides`]
/// (or any other entry that accepts overrides) reads a `.mspec` / `.march` /
/// `.mtypes` file, the lookup consults this map first and falls back to
/// disk only on a miss. The map lets the LSP adapter lint editor-buffered
/// content without violating
/// `lsp-adapter.invariant.no_writes_on_didchange`.
///
/// Keys MUST be the canonical absolute path that `mast_index::discover`
/// emits — non-canonical keys will miss the lookup at the read site and
/// the lint pass will silently fall through to disk content.
pub type Overrides = HashMap<String, String>;

// ── FindingCode (M10 / synthesis-notes.md §1.2 + §2 Move 4 + §8.1) ─────────
//
// Closed vocabulary of lint finding "kinds" replacing the old `code: String`
// shape on `Result`. The hazard fixed by this milestone (per §1.2) was
// substring-of-`message` identification of `target-conflict` and
// `ref/target-overlap` findings for one-hop dependency-aware suppression —
// any change to the message format would silently break suppression. The
// enum makes the suppression path structurally type-checked.
//
// **§8.1 escape hatch:** `Unknown(String)` preserves any wire-string `code`
// we haven't enumerated, so byte-parity with Go holds during incremental
// migration. Today every emit site in this crate constructs a typed variant
// (closed by construction at the producer); `Unknown` exists for forward
// compatibility with extension validators that may emit codes outside the
// closed vocab, and for round-tripping wire input via `FromStr`.
//
// **Wire-shape contract (R13/R14 corpus-parity):** Go's `cli/lint.go:32-37`
// `jsonResult` does NOT emit a `code` field. The Rust CLI's `JsonResult` at
// `rust/cli/src/lint.rs:206-213` mirrors that — `code` is producer-internal,
// stripped at the wire boundary. M10 therefore changes only the producer
// representation; the CLI's JSON output is unchanged. The schema codes
// (`Schema(SchemaCode)`) emit identical wire bytes (`"schema/empty-element"`
// etc.) when serialized via `Display`.
//
// **Severity is orthogonal.** Go does not have a 1:1 correspondence between
// finding code and severity; `target-conflict` is a Warning while `cycle` is
// an Error, but both are emitted by the linker. The enum captures *kind*
// (what the finding is about), not severity (which is set per-emit-site).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FindingCode {
    // ── Schema validation (forwarded from `mast_lint_schema::SchemaCode`) ──
    /// `schema/...` codes from the core/extension validator pipeline.
    Schema(SchemaCode),

    // ── Per-file validators (lint.rs check_* fns) ─────────────────────────
    /// `check_header_fields`: duplicate `key:` line in the header.
    DuplicateHeaderField,
    /// `check_header_fields`: required core field missing.
    MissingRequiredField,
    /// `check_header_fields`: required extension field missing.
    MissingRequiredExtensionField,
    /// `check_header_fields`: extension field key contains uppercase chars.
    ExtensionKeyNotLowercase,
    /// `check_header_fields`: extension field name not declared in schema.
    UnknownExtensionField,
    /// `check_non_empty_blocks`: declared block has zero entries.
    EmptyBlock,
    /// `check_boundary_directions`: invalid `Direction` literal.
    InvalidBoundaryDirection,
    /// `check_duplicate_defines`: same Define name listed twice.
    DuplicateDefine,
    /// `check_weasel_words`: weasel word found in clause text or constraint.
    WeaselWord,
    /// `check_prose_width`: an in-scope prose line exceeds the configured
    /// line-width budget and could be wrapped (`prose-width` spec).
    ProseLineTooWide,
    /// `check_open_markers`: an `open:` marker is present (Warning).
    OpenMarker,
    /// `check_completeness`: active/amended spec has no rules.
    MissingRule,
    /// `check_placeholders`: per-file placeholder doesn't resolve to any
    /// local Define entry. Cross-spec placeholders are surfaced by the
    /// linker as [`FindingCode::UnresolvedReference`].
    UnresolvedPlaceholder,
    /// `check_rationale_keys`: constraint key is `rationale` or `reason`
    /// (Warning to nudge the author toward `open:` or a design doc).
    RationaleKey,
    /// `check_new_spec_open_markers`: `status: pending` spec has rules but no
    /// `open:` markers (Warning).
    NewSpecMissingOpenMarkers,
    /// `check_rule_status`: rule has no `[status ...]` chip.
    MissingRuleStatusChip,
    /// `check_rule_status`: rule chip status literal is not in
    /// `{new, active, amended, retired}`.
    InvalidRuleStatus,
    /// `check_rule_status`: `[pending]` rule has code anchors.
    NewRuleHasAnchors,
    /// `check_rule_status`: `[active]`/`[amended]` rule has no anchor.
    ImplementedRuleMissingAnchor,
    /// `check_rule_status`: rule anchor `$sym` is not in References or Targets.
    UndeclaredRuleAnchor,
    /// `check_rule_status`: `status: pending` spec has an `[active]` rule.
    NewSpecHasActiveRule,
    /// `check_symbol_table`: duplicate `$symbol` within References or Targets.
    DuplicateSymbol,
    /// `check_define_no_file_refs`: a Define entry has an `@file=` value.
    DefineUsesFileRef,
    /// `check_exports_valid`: an exported name is not defined locally.
    ExportNotDefined,
    /// `check_rule_ids`: rule ID is non-positive (`R0`).
    NonPositiveRuleId,
    /// `check_rule_ids`: duplicate `R<n>` within a single spec.
    DuplicateRuleId,
    /// `check_invariant_ids`: duplicate `I<n>` within a single spec's
    /// rules-section `Invariant` entries (mast/3). Error.
    DuplicateInvariantId,
    /// `check_invariant_ids`: rules-section `Invariant I<n>` numbering is not
    /// sequential starting at 1 in document order (gap or out-of-order). Error.
    NonSequentialInvariantId,
    /// `check_invariant_ids`: a rules-section `Invariant I<n>` status chip
    /// literal is not in `{new, active, amended, retired}`. Error.
    InvalidInvariantStatus,
    /// `check_invariant_placeholders`: invariant placeholder doesn't resolve
    /// to any local Define entry. Dotted placeholders are skipped (linker).
    UnresolvedInvariantPlaceholder,
    /// `check_extends_constraints`: spec extends its own ID.
    ExtendsSelfReference,
    /// `check_extends_constraints`: same spec is in `extends` and `Depends on`.
    ExtendsDuplicatesDepends,
    /// `check_reserved_constraint_prefixes`: dotted reserved-prefix key has
    /// a malformed suffix.
    ReservedKeyBadSuffix,
    /// `check_reserved_constraint_prefixes`: duplicate reserved key in a rule.
    DuplicateReservedKey,
    /// `check_success_oracle_shape`: `success.<name>` constraint body looks
    /// like prose paraphrase rather than a falsifiable predicate (no literal
    /// anchor: `| block`, code span, $symbol, quoted string, @file=, or
    /// numeric comparator). Warning.
    SuccessCriterionNotFalsifiable,
    /// `check_when_suggestion`: rule has conditional language in Given but no
    /// When clause (Warning, stylistic).
    ConditionalGivenSuggestWhen,
    /// `check_normative_style_mismatch`: a MUST-prefixed constraint contains
    /// recommendation language (e.g. "prefer", "ideally", "where possible")
    /// that's better expressed with SHOULD. Warning.
    MustWithStyleLanguage,
    /// `check_graduation_ready`: spec status is `new` but every numbered rule
    /// is `active` or `amended` — the spec is ready to graduate. Warning.
    GraduationReady,
    /// `check_cite_findings`: `Cites` clause present but has zero entries.
    EmptyCite,
    /// `check_cite_findings`: cite entry targets the containing spec+rule.
    SelfCite,
    /// `check_cite_findings`: same `(spec_id, rule_id)` pair appears more than
    /// once in a single `Cites` clause (second and subsequent occurrences).
    DuplicateCite,
    /// `check_cite_findings`: `Cites` clause on a rule whose ID is zero
    /// (unnamed / non-positive rule, e.g. `Rule R0`).
    UnnamedCite,
    /// `check_spec_file_not_allowed`: a `References` entry's `@file=` path
    /// ends with `.mspec`; use `Depends on`, `Cites`, or `{spec.name}`.
    SpecFileNotAllowed,
    /// Catch-all for filesystem I/O errors during per-file lint
    /// (read failure, parse failure, collect failure).
    FileIo,
    /// `AsciiBuffer::parse` rejected the file contents because at least one
    /// byte lies outside the corpus-wide ASCII-only allowed set
    /// (`[0x09, 0x0A, 0x0D, 0x20..=0x7E]`). The file is not parsed; this is
    /// the only finding emitted for that file in the affected lint
    /// invocation. Error severity. See `specs/lsp-adapter.mspec` and the
    /// diagnostic-surface Boundary `out` clause documenting the ASCII-flat
    /// convention.
    NonAsciiContent,

    // ── Linker cite verify (R7) ────────────────────────────────────────────
    /// `verify_cite_checks` (F12): a `Cites` entry targets an invariant
    /// (`spec.I<n>`) but omits the required `.name` handle. Error: auto-assigned
    /// `I<n>` numbers get renumbered by the formatter during migration, so a
    /// bare number is a fragile pin — the `.name` content-pins to a stable
    /// handle.
    CiteInvariantNeedsName,
    /// `verify_cite_checks`: a `Cites` entry names a spec absent from the
    /// corpus, or a rule ID absent from the resolved target spec. Error.
    CiteUnknownTarget,
    /// `verify_cite_checks`: no matching lockfile row exists for a `Cites`
    /// entry. Error.
    CiteMissingLock,
    /// `verify_cite_checks`: a lockfile row's hash prefix is not registered
    /// in the current binary's prefix registry. Error.
    CiteUnknownPrefix,
    /// `verify_cite_checks`: the lockfile row hash differs from the current
    /// recomputed hash of the cited rule. Warning; NOT suppressed by
    /// `Depends on` edges per the suppress_stale invariant.
    CiteStalePin,
    /// `verify_cite_checks`: a lockfile row's hash prefix is a known but
    /// older version; re-ack required. Warning.
    CiteNeedsReack,
    /// `verify_cite_checks`: a lockfile row's `(from, to)` pair has no
    /// corresponding `Cites` entry in any spec. Attributed to the cited
    /// spec. Warning.
    CiteDanglingPin,

    // ── Linker (linker.go / verify_graph) ─────────────────────────────────
    /// `verify_missing_deps`: `Depends on` references an unknown spec.
    UndeclaredImport,
    /// `verify_missing_deps`: `extends` references an unknown spec.
    ExtendsUnknownSpec,
    /// `verify_spec_ref_resolution`: typed `spec-ref` extension field
    /// references an unknown spec ID.
    UnresolvedSpecRef,
    /// `verify_spec_constraint_resolution`: typed `spec-constraint`
    /// extension field references an unknown spec ID.
    UnresolvedSpecConstraint,
    /// `verify_spec_constraint_resolution`: typed `spec-constraint` requires
    /// a min version that the target spec doesn't satisfy.
    SpecConstraintVersionMismatch,
    /// `verify_unresolved_refs`: cross-spec placeholder didn't resolve.
    UnresolvedReference,
    /// `verify_target_conflicts`: a file is targeted by ≥2 specs and no
    /// `Depends on` edge connects them. **One-hop suppression checked here.**
    TargetConflict,
    /// `verify_ref_target_overlap`: a file is referenced by one spec and
    /// targeted by a different spec, with no `Depends on` edge between
    /// them. **One-hop suppression checked here.**
    RefTargetOverlap,
    /// `verify_shadowing`: local Define name equals an imported spec ID.
    DefineShadowsImport,
    /// `verify_file_ref_paths`: `@file=` path does not exist.
    FileRefPathMissing,
    /// `verify_file_ref_paths`: active spec has a design anchor; must
    /// graduate to code anchor before activation (design-lifecycle R5).
    DesignAnchorOnActiveRule,
    /// `check_stale_design_header`: active spec still carries a `design:`
    /// or `plan:` extension header (design-lifecycle R9). Warning.
    StaleDesignHeader,
    /// `check_design_plan_suffix`: `design:` header value does not end in
    /// `-design.md` (design-lifecycle R7). Error.
    DesignHeaderBadSuffix,
    /// `check_design_plan_suffix`: `plan:` header value does not end in
    /// `-plan.md` (design-lifecycle R8). Error.
    PlanHeaderBadSuffix,
    /// `verify_header_paths`: `design:` or `plan:` header path does not
    /// exist on disk (design-lifecycle R7/R8). Error.
    HeaderPathNotFound,
    /// `verify_file_ref_paths`: `@file=` path exists but `Method` substring
    /// not found in the file (Warning).
    FileRefMethodNotFound,
    /// `verify_file_ref_paths`: a non-`NotFound` IO error reading the
    /// `@file=` target.
    FileRefIoError,
    /// `link_from_unlinked_pure`: cycle detected by Kahn's algorithm
    /// (graph-level).
    CycleDetected,
    /// `link_from_unlinked_pure`: same `spec:` ID declared in two files.
    DuplicateSpecId,

    /// Resolver: an edge declaration naming an edge-type name not declared by
    /// any `.mtypes` file in the project, or using empty brackets when no
    /// `default_edge_type` is declared (R12 `edge_type_undeclared_warning`).
    /// Warning severity; v1 keeps the registry open, v2 mast.toml may promote.
    EdgeTypeUndeclared,
    /// `resolve_arch`: component declaration uses a non-generic kind keyword
    /// not declared by any `.mtypes` `ComponentTypes` entry. Warning severity.
    ComponentTypeUndeclared,
    /// `resolve_arch`: component `composes:` entry names neither a local
    /// component nor a `uses { component:... }` import. Error severity.
    ComposesUnresolved,
    /// `resolve_arch`: component `composes:` entry names the containing
    /// component. Error severity.
    ComposesSelfReference,
    /// `resolve_arch`: per-domain local `composes:` graph contains a cycle.
    /// Error severity.
    ComposesCycle,
    /// `verify_unproven_edges`: an L6 `Edges` declaration carries neither a
    /// `@file=...` source-link proof nor a `note:` justification. Warning
    /// severity in v1; may be promoted to error once the corpus is fully
    /// annotated (lang-march R23).
    EdgeUnproven,
    /// `verify_unproven_edges`: an edge `@file=` proof path does not exist
    /// on disk. Mirrors `FileRefPathMissing` for L7 References/Targets.
    /// Warning severity.
    EdgeProofPathMissing,
    /// `verify_unproven_edges`: an edge `@file=path#Symbol` proof exists but
    /// the trailing `#Symbol` / `:Method` substring is not found in the
    /// file. Mirrors `FileRefMethodNotFound`; the same comments-can-false-
    /// positive caveat applies. Warning severity.
    EdgeProofMethodNotFound,
    /// `check_march_edge_debt` (mast/3 PR13): an `.march` edge debt token
    /// `!<type>` uses a type word outside the closed five (`bypass`,
    /// `dep-inversion`, `dup-path`, `overreach`, `debt`), or a status outside
    /// `{ack, pending, resolved}`. Error severity — the vocabulary is closed.
    EdgeDebtUnknownType,
    /// `check_march_edge_debt` (mast/3 PR13): an `.march` edge carries a
    /// `!debt` annotation but no `reason:` continuation. The generic
    /// catch-all `!debt` MUST carry prose. Error severity.
    EdgeDebtNeedsReason,
    /// `scan_uses_statements`: an entry's kind is not in the closed set
    /// (component, edge, edge-type, rule, define, spec). Warning severity.
    UsesUnknownKind,
    /// `scan_uses_statements`: an entry's name equals a reserved
    /// constraint-key prefix (success / invariant). Error severity.
    UsesReservedPrefixCollision,
    /// `scan_uses_statements`: two uses entries declare the same name.
    /// First occurrence wins. Error severity.
    UsesNameCollision,
    /// `verify_component_bindings` (mast/3 Phase 4b): a rule status chip
    /// binds to a `.march` component/port/edge (`domain.Component[.port]`
    /// or `domain.edge_id`) that the spec does not import via
    /// `uses { component:X } from <domain>` (or `edge:X` for an edge ref).
    /// `uses` is the scope declaration — every chip component ref must be a
    /// subset of the `uses` imports. Error severity.
    BindingOutsideUses,

    // ── L6 (`.march`) cross-layer / structural verifiers ──────────────────
    //
    /// `resolve_arch`: a `.mspec` `uses { component:X } from <domain>` import
    /// (or an arch-side import) names a component/entity that does not exist
    /// in the target `.march`/domain's exported entity set. lang-march R19
    /// `dotted_path_lookup` / `cross_layer_link_emission`. Error severity.
    UnresolvedCrossLayerImport,
    /// `resolve_arch`: two `edge <id>:` declarations in one `.march` file
    /// share the same edge ID. lang-march R7 `edge_id_uniqueness_local`
    /// (enforced by the linker, NOT the parser). Error severity.
    DuplicateEdgeId,
    /// `resolve_arch`: two component declarations in one `.march` file share
    /// the same name, so the corpus vertex set is ill-defined and downstream
    /// resolution silently picks the first match. Error severity.
    DuplicateComponentName,
    /// `resolve_arch`: a `.march` `edge` connects a component to itself
    /// (same component on both endpoints). Parallel to `composes/self-reference`.
    /// Error severity.
    ConnectsSelfReference,
    /// `check_march_spec_id_matches_filename`: a `.march` `spec:` value does
    /// not equal the file basename, so the domain ID silently diverges from
    /// the filename. Mirrors the L7 `.mspec` spec-id/filename coherence rule.
    /// lang-march R20. Error severity.
    MarchSpecIdMismatch,
    /// `check_exports_valid`: the same name is listed twice in an `Exports`
    /// block. Mirrors `DuplicateDefine` (within-block uniqueness). Error severity.
    DuplicateExport,

    // ── Per-extension lang validator (lang-march per-extension lang check) ─
    //
    /// `check_lang_extension_match`: the `lang:` header value does not match
    /// the expected value for the file's extension — `mast/2` for `.mspec`,
    /// `march/1` for `.march`, `march-types/1` for `.mtypes`. Error severity.
    LangExtensionMismatch,

    // ── Governance domain-enforcement validators (`gov-domain-enforcement`) ──
    //
    /// `check_march_roots_trailing_slash` (`gov-domain-enforcement` R5):
    /// a `roots:` header field value does not end with a trailing slash.
    /// Every `roots:` path value MUST end with `/` per R5. Error severity.
    RootsTrailingSlash,
    /// `check_march_enforces_syntax` (`gov-domain-enforcement` R6 / R7):
    /// an `enforces:` header field value is syntactically invalid — missing
    /// brackets, empty tier name, or whitespace before `[`. Error severity.
    EnforcesTargetValid,

    // ── Governance compliance validators (`gov-compliance` R1–R5, R7) ────────
    //
    /// `gov-compliance` R7 / R14: a waive declaration is present but has no
    /// quoted justification string following the rule IDs. Every waive entry
    /// MUST include a double-quoted justification explaining why the domain
    /// does not comply. Error severity.
    ///
    /// The legacy per-file `waive-<C>:` header validator that emitted this code
    /// was removed when `.march`/`.mspec` migrated fully to `Compliance` blocks;
    /// the block parser now rejects a justification-less `waive:` as a
    /// ParseError. The variant is retained for `FromStr` wire round-trips.
    EnforcesWaiveReasonRequired,

    // ── mast/3 Compliance block validators (`gov-compliance` R13, PR6b) ──────
    //
    /// `check_compliance_block` / `compliance_binding_check` (`gov-compliance`
    /// R13 `enforces/compliance-valid`): a rule ID listed in a `Compliance <C>`
    /// block's `certified:` / `pending:` / `waive:` entry does not exist —
    /// either it is not a `Rule R<n>` declared in the certifying `.mspec`
    /// (per-file `MspecCertification` form), or it is not present in the
    /// enforced constitution tier's resolved rule set (linker
    /// `MarchEnforcement` binding-chain form). Error severity.
    ComplianceUnknownRule,
    /// `check_compliance_block` (`gov-compliance` R1 PR6b): a `Compliance`
    /// block has an empty constitution identifier after the `Compliance`
    /// keyword. Error severity.
    ComplianceConstitutionMissing,
    /// `check_compliance_block` (`gov-compliance` R1 PR6b): a `MarchEnforcement`
    /// `Compliance` block (one that carries an `enforces:` entry) has an empty
    /// tier name. Error severity.
    ComplianceTierMissing,

    // ── Constitution per-file validators (`gov-constitution` R12–R20) ─────────
    //
    /// `TierCountValidator` (`gov-constitution` R19 `at_least_one_entry`):
    /// a spec with `kind: constitution` has a `Tiers` block with zero entries.
    /// Error severity.
    TierCountZero,
    /// `TierSyntaxValidator` (`gov-constitution` R12 `tier_value_mini_grammar`):
    /// a tier entry's value string does not conform to the three-form grammar —
    /// `R*`, `tier_ref + rule_list`, or `rule_list`. Error severity.
    TierSyntaxInvalid,
    /// `TierMonotonicityValidator` (`gov-constitution` R14 `strict_superset`):
    /// a tier's resolved rule set is not a strict superset of the preceding
    /// tier's set, violating the monotonic-chain invariant. Error severity.
    TierNotMonotonic,
    /// `TierMonotonicityValidator` (`gov-constitution` R15 `terminal_only`):
    /// `R*` appears on a non-final tier entry. Error severity.
    RStarNotInFinalTier,

    // ── Governance linker verify (`gov-linker-verify` R7, R8, R9–R16, R20) ──
    //
    /// `verify_governance` / `roots_overlap_check` (`gov-linker-verify` R7,
    /// `gov-domain-enforcement` R14): two `.march` files declare `roots:`
    /// values where one is a string prefix of the other (or they are equal),
    /// violating the disjoint-ownership invariant. Error severity.
    RootsOverlap,
    /// `verify_governance` / `enforces_target_valid_check`
    /// (`gov-linker-verify` R8, `gov-domain-enforcement` R9): an `enforces:`
    /// header references a constitution that does not exist in the corpus, is
    /// not `kind: constitution`, or names a tier not declared in the
    /// constitution's Tiers block. Error severity.
    EnforcesUnknownConstitution,
    /// `verify_governance` / `compliance_check` (`gov-linker-verify` R9–R16,
    /// `gov-compliance` R16): a governed spec violates a constitutional rule.
    /// Severity is modulated by `compliance_severity_fn` based on the rule's
    /// compliance state (certified → Error, pending → Warning, waived → Info)
    /// and the constitution's lifecycle status (draft caps at Info).
    ComplianceViolation,
    /// `verify_governance` / `coverage_check` (`gov-linker-verify` R13):
    /// a domain does not enforce an active constitution. Opt-in warning,
    /// not part of default `mast lint ci .`. Warning severity.
    CoverageGap,
    /// `verify_governance` / `structural_constraint_check`
    /// (`gov-linker-verify` R11): a governed spec fails a structural check
    /// required by a constitutional rule — e.g. it is missing a required
    /// block, header, or Targets entry. Severity is modulated by
    /// `compliance_severity_fn` based on the rule's compliance state and
    /// the constitution's lifecycle status.
    ///
    /// # Design note (TODO gov-linker-verify R11)
    /// The full per-rule structural evaluation engine (interpreting what each
    /// constitutional rule *demands* of governed specs) is deferred. This
    /// variant is the landing zone for those future findings. Current
    /// implementation in `structural_constraint_check` returns an empty vec.
    StructuralConstraintViolation,

    /// §8.1 escape hatch: any wire `code` string we haven't enumerated.
    /// Preserved verbatim through `Display` and `Serialize` so byte-parity
    /// holds during incremental migration. Producers in this crate never
    /// construct `Unknown(_)` — it exists for `FromStr` round-trips.
    Unknown(String),
}

impl FindingCode {
    /// Returns the wire-string representation. Schema codes pass through to
    /// `SchemaCode::as_str`; per-file and linker codes return their kebab-case
    /// shorthand (e.g. `"target-conflict"`); `Unknown(s)` returns `s`.
    pub fn as_str(&self) -> &str {
        match self {
            FindingCode::Schema(c) => c.as_str(),
            FindingCode::DuplicateHeaderField => "duplicate-header-field",
            FindingCode::MissingRequiredField => "missing-required-field",
            FindingCode::MissingRequiredExtensionField => "missing-required-extension-field",
            FindingCode::ExtensionKeyNotLowercase => "extension-key-not-lowercase",
            FindingCode::UnknownExtensionField => "unknown-extension-field",
            FindingCode::EmptyBlock => "empty-block",
            FindingCode::InvalidBoundaryDirection => "invalid-boundary-direction",
            FindingCode::DuplicateDefine => "duplicate-define",
            FindingCode::WeaselWord => "weasel-word",
            FindingCode::ProseLineTooWide => "prose-line-too-wide",
            FindingCode::OpenMarker => "open-marker",
            FindingCode::MissingRule => "missing-rule",
            FindingCode::UnresolvedPlaceholder => "unresolved-placeholder",
            FindingCode::RationaleKey => "rationale-key",
            FindingCode::NewSpecMissingOpenMarkers => "new-spec-missing-open-markers",
            FindingCode::MissingRuleStatusChip => "missing-rule-status-chip",
            FindingCode::InvalidRuleStatus => "invalid-rule-status",
            FindingCode::NewRuleHasAnchors => "new-rule-has-anchors",
            FindingCode::ImplementedRuleMissingAnchor => "implemented-rule-missing-anchor",
            FindingCode::UndeclaredRuleAnchor => "undeclared-rule-anchor",
            FindingCode::NewSpecHasActiveRule => "new-spec-has-active-rule",
            FindingCode::DuplicateSymbol => "duplicate-symbol",
            FindingCode::DefineUsesFileRef => "define-uses-file-ref",
            FindingCode::ExportNotDefined => "export-not-defined",
            FindingCode::NonPositiveRuleId => "non-positive-rule-id",
            FindingCode::DuplicateRuleId => "duplicate-rule-id",
            FindingCode::DuplicateInvariantId => "duplicate-invariant-id",
            FindingCode::NonSequentialInvariantId => "non-sequential-invariant-id",
            FindingCode::InvalidInvariantStatus => "invalid-invariant-status",
            FindingCode::UnresolvedInvariantPlaceholder => "unresolved-invariant-placeholder",
            FindingCode::ExtendsSelfReference => "extends-self-reference",
            FindingCode::ExtendsDuplicatesDepends => "extends-duplicates-depends",
            FindingCode::ReservedKeyBadSuffix => "reserved-key-bad-suffix",
            FindingCode::DuplicateReservedKey => "duplicate-reserved-key",
            FindingCode::SuccessCriterionNotFalsifiable => "success-criterion-not-falsifiable",
            FindingCode::ConditionalGivenSuggestWhen => "conditional-given-suggest-when",
            FindingCode::MustWithStyleLanguage => "must-with-style-language",
            FindingCode::GraduationReady => "graduation-ready",
            FindingCode::EmptyCite => "empty-cite",
            FindingCode::SelfCite => "self-cite",
            FindingCode::DuplicateCite => "duplicate-cite",
            FindingCode::UnnamedCite => "unnamed-cite",
            FindingCode::SpecFileNotAllowed => "spec-file-not-allowed",
            FindingCode::FileIo => "file-io",
            FindingCode::NonAsciiContent => "non-ascii-content",
            FindingCode::CiteInvariantNeedsName => "cite/invariant-needs-name",
            FindingCode::CiteUnknownTarget => "cite-unknown-target",
            FindingCode::CiteMissingLock => "cite-missing-lock",
            FindingCode::CiteUnknownPrefix => "cite-unknown-prefix",
            FindingCode::CiteStalePin => "cite-stale-pin",
            FindingCode::CiteNeedsReack => "cite-needs-reack",
            FindingCode::CiteDanglingPin => "cite-dangling-pin",
            FindingCode::UndeclaredImport => "undeclared-import",
            FindingCode::ExtendsUnknownSpec => "extends-unknown-spec",
            FindingCode::UnresolvedSpecRef => "unresolved-spec-ref",
            FindingCode::UnresolvedSpecConstraint => "unresolved-spec-constraint",
            FindingCode::SpecConstraintVersionMismatch => "spec-constraint-version-mismatch",
            FindingCode::UnresolvedReference => "unresolved-reference",
            FindingCode::TargetConflict => "target-conflict",
            FindingCode::RefTargetOverlap => "ref-target-overlap",
            FindingCode::DefineShadowsImport => "define-shadows-import",
            FindingCode::FileRefPathMissing => "file-ref-path-missing",
            FindingCode::DesignAnchorOnActiveRule => "design-anchor-on-active-rule",
            FindingCode::StaleDesignHeader => "stale-design-header",
            FindingCode::DesignHeaderBadSuffix => "design-header-bad-suffix",
            FindingCode::PlanHeaderBadSuffix => "plan-header-bad-suffix",
            FindingCode::HeaderPathNotFound => "header-path-not-found",
            FindingCode::FileRefMethodNotFound => "file-ref-method-not-found",
            FindingCode::FileRefIoError => "file-ref-io-error",
            FindingCode::CycleDetected => "cycle-detected",
            FindingCode::DuplicateSpecId => "duplicate-spec-id",
            FindingCode::EdgeTypeUndeclared => "edge-type-undeclared",
            FindingCode::ComponentTypeUndeclared => "component-type-undeclared",
            FindingCode::ComposesUnresolved => "composes/unresolved",
            FindingCode::ComposesSelfReference => "composes/self-reference",
            FindingCode::ComposesCycle => "composes/cycle",
            FindingCode::EdgeUnproven => "edge-unproven",
            FindingCode::EdgeProofPathMissing => "edge-proof-path-missing",
            FindingCode::EdgeProofMethodNotFound => "edge-proof-method-not-found",
            FindingCode::EdgeDebtUnknownType => "edge-debt/unknown-type",
            FindingCode::EdgeDebtNeedsReason => "edge-debt/needs-reason",
            FindingCode::UsesUnknownKind => "uses/unknown-kind",
            FindingCode::UsesReservedPrefixCollision => "uses/reserved-prefix-collision",
            FindingCode::UsesNameCollision => "uses/name-collision",
            FindingCode::BindingOutsideUses => "ref/binding-outside-uses",
            FindingCode::UnresolvedCrossLayerImport => "import/unresolved-component",
            FindingCode::DuplicateEdgeId => "edge/duplicate-id",
            FindingCode::DuplicateComponentName => "component/duplicate-name",
            FindingCode::ConnectsSelfReference => "connects/self-reference",
            FindingCode::MarchSpecIdMismatch => "march/spec-id-mismatch",
            FindingCode::DuplicateExport => "duplicate-export",
            FindingCode::LangExtensionMismatch => "lang-extension-mismatch",
            FindingCode::TierCountZero => "constitution/tiers-required",
            FindingCode::TierSyntaxInvalid => "constitution/tier-syntax-invalid",
            FindingCode::TierNotMonotonic => "constitution/tiers-monotonic",
            FindingCode::RStarNotInFinalTier => "constitution/rstar-not-final",
            FindingCode::RootsTrailingSlash => "roots/trailing-slash",
            FindingCode::EnforcesTargetValid => "enforces/target-valid",
            FindingCode::EnforcesWaiveReasonRequired => "enforces/waive-reason-required",
            FindingCode::ComplianceUnknownRule => "enforces/compliance-valid",
            FindingCode::ComplianceConstitutionMissing => "compliance/constitution-missing",
            FindingCode::ComplianceTierMissing => "compliance/tier-missing",
            FindingCode::RootsOverlap => "roots/overlap",
            FindingCode::EnforcesUnknownConstitution => "enforces/unknown-constitution",
            FindingCode::ComplianceViolation => "enforces/compliance-severity",
            FindingCode::CoverageGap => "enforces/coverage-gap",
            FindingCode::StructuralConstraintViolation => "enforces/structural-constraint",
            FindingCode::Unknown(s) => s.as_str(),
        }
    }

    /// The gate this finding code holds (ADR-014 D5 `barrier`) — the static,
    /// per-code second axis orthogonal to severity. See [`Barrier`].
    ///
    /// Values default by EMIT ORIGIN: a code emitted by a per-file validator
    /// (or the parser, or schema validation, or a per-file `.march`/
    /// constitution/governance validator) gates the write, so it defaults to
    /// [`Barrier::Write`]; a code emitted by the cross-spec linker (collect /
    /// resolve / verify / cite-verify / governance linker-verify) does not
    /// block the in-process write, so it defaults to [`Barrier::Link`]. This
    /// mechanically reproduces the original write gate. Codes that are never
    /// emitted in-crate (`Unknown`, `EnforcesWaiveReasonRequired`) and
    /// genuinely multi-origin codes (`FileIo`, `ComplianceUnknownRule`) take
    /// the fail-safe STRICT end ([`Barrier::Write`]) — over-blocking is
    /// recoverable; under-blocking corrupts.
    ///
    /// **Phase 4 (P4-T1) reclassification:** four Warning-tier linker codes
    /// that hold no meaningful gate are now [`Barrier::Report`]:
    /// `TargetConflict`, `RefTargetOverlap`, `DefineShadowsImport`, and
    /// `FileRefMethodNotFound`. Their `Severity` is unchanged (I2 invariant —
    /// severities are never rewritten). The write gate flip from
    /// `severity == Error` to `∃ barrier == Write` is Phase 4, task P4-T2.
    ///
    /// The exhaustive `match` is the totality guarantee: a new [`FindingCode`]
    /// variant without a barrier arm fails to compile (mirrors the
    /// `register_catalog_entries!` parity discipline).
    pub fn barrier(&self) -> Barrier {
        match self {
            // ── WRITE: parser / per-file lint / schema — gates the write ──────
            // Per-file validators (CORE_VALIDATORS), schema validation, and
            // the per-file parse/IO/ascii failures all run on the candidate
            // file before it lands, so each holds the write gate today.
            FindingCode::Schema(_)
            | FindingCode::DuplicateHeaderField
            | FindingCode::MissingRequiredField
            | FindingCode::MissingRequiredExtensionField
            | FindingCode::ExtensionKeyNotLowercase
            | FindingCode::UnknownExtensionField
            | FindingCode::EmptyBlock
            | FindingCode::InvalidBoundaryDirection
            | FindingCode::DuplicateDefine
            | FindingCode::WeaselWord
            | FindingCode::ProseLineTooWide
            | FindingCode::OpenMarker
            | FindingCode::MissingRule
            | FindingCode::UnresolvedPlaceholder
            | FindingCode::RationaleKey
            | FindingCode::NewSpecMissingOpenMarkers
            | FindingCode::MissingRuleStatusChip
            | FindingCode::InvalidRuleStatus
            | FindingCode::NewRuleHasAnchors
            | FindingCode::ImplementedRuleMissingAnchor
            | FindingCode::UndeclaredRuleAnchor
            | FindingCode::NewSpecHasActiveRule
            | FindingCode::DuplicateSymbol
            | FindingCode::DefineUsesFileRef
            | FindingCode::ExportNotDefined
            | FindingCode::NonPositiveRuleId
            | FindingCode::DuplicateRuleId
            | FindingCode::DuplicateInvariantId
            | FindingCode::NonSequentialInvariantId
            | FindingCode::InvalidInvariantStatus
            | FindingCode::UnresolvedInvariantPlaceholder
            | FindingCode::ExtendsSelfReference
            | FindingCode::ExtendsDuplicatesDepends
            | FindingCode::ReservedKeyBadSuffix
            | FindingCode::DuplicateReservedKey
            | FindingCode::SuccessCriterionNotFalsifiable
            | FindingCode::ConditionalGivenSuggestWhen
            | FindingCode::MustWithStyleLanguage
            | FindingCode::GraduationReady
            | FindingCode::EmptyCite
            | FindingCode::SelfCite
            | FindingCode::DuplicateCite
            | FindingCode::UnnamedCite
            | FindingCode::SpecFileNotAllowed
            | FindingCode::NonAsciiContent
            // Per-file `.mspec` validators that sit under a "Linker" section
            // comment in the enum but are emitted by per-file checks reachable
            // from `lint(sf)` (CORE / kind-dispatched CONSTITUTION validators +
            // the compliance-block check): design/plan header shape, Exports,
            // lang/extension, and the constitution/compliance per-file checks.
            | FindingCode::StaleDesignHeader
            | FindingCode::DesignHeaderBadSuffix
            | FindingCode::PlanHeaderBadSuffix
            | FindingCode::DuplicateExport
            | FindingCode::LangExtensionMismatch
            | FindingCode::TierCountZero
            | FindingCode::TierSyntaxInvalid
            | FindingCode::TierNotMonotonic
            | FindingCode::RStarNotInFinalTier
            | FindingCode::ComplianceConstitutionMissing
            | FindingCode::ComplianceTierMissing
            // Per-file `.march` STRUCTURAL validators. They are per-file by
            // nature (single-file structural checks, no cross-spec data) but are
            // invoked inside `load_from_config` rather than via the per-file
            // `lint_ast` dispatch (`.march` has no COMPONENT_VALIDATORS entry
            // yet — dispatch fires lint_ast which routes to per-kind validators).
            // `Write` is the correct barrier: P5-T2 wired the `.march` write
            // path through `pipeline_tail`, so these validators now gate any
            // `.march` write. A `Link` classification would under-block a
            // malformed `.march` (wrong spec-id, missing `/`, bad edge-debt).
            // (RT-P correction: not linker-verify findings; per-file by origin.)
            | FindingCode::MarchSpecIdMismatch
            | FindingCode::EdgeDebtUnknownType
            | FindingCode::EdgeDebtNeedsReason
            | FindingCode::RootsTrailingSlash
            | FindingCode::EnforcesTargetValid
            // Fail-safe STRICT: multi-origin or never-emitted codes.
            | FindingCode::FileIo
            | FindingCode::ComplianceUnknownRule
            | FindingCode::EnforcesWaiveReasonRequired
            | FindingCode::Unknown(_) => Barrier::Write,

            // ── REPORT: Phase 4 reclassification (D5) ─────────────────────────
            // These four Warning-tier linker codes hold no gate — neither the
            // write gate nor the corpus CI gate should fail on them. They are
            // surfaced for maintainer attention; how much they matter is carried
            // by their `Severity` (all `Warning`), NOT by this barrier.
            //
            // Severity is NOT changed (I2: severities are never rewritten).
            // `mast lint check .` still reports them; they just no longer block
            // any gate. Phase 4 table: target_conflict / ref_target_overlap /
            // shadowing (define-shadows-import) / symbol-not-found
            // (file-ref-method-not-found).
            FindingCode::TargetConflict
            | FindingCode::RefTargetOverlap
            | FindingCode::DefineShadowsImport
            | FindingCode::FileRefMethodNotFound => Barrier::Report,

            // ── LINK: cross-spec linker — gates the corpus, not the write ─────
            // Collect / resolve / verify / cite-verify / governance linker
            // findings. A transiently-unlinked corpus is visible and
            // recoverable because text is the source of truth (ADR-013).
            FindingCode::CiteInvariantNeedsName
            | FindingCode::CiteUnknownTarget
            | FindingCode::CiteMissingLock
            | FindingCode::CiteUnknownPrefix
            | FindingCode::CiteStalePin
            | FindingCode::CiteNeedsReack
            | FindingCode::CiteDanglingPin
            | FindingCode::UndeclaredImport
            | FindingCode::ExtendsUnknownSpec
            | FindingCode::UnresolvedSpecRef
            | FindingCode::UnresolvedSpecConstraint
            | FindingCode::SpecConstraintVersionMismatch
            | FindingCode::UnresolvedReference
            | FindingCode::FileRefPathMissing
            | FindingCode::DesignAnchorOnActiveRule
            | FindingCode::HeaderPathNotFound
            | FindingCode::FileRefIoError
            | FindingCode::CycleDetected
            | FindingCode::DuplicateSpecId
            | FindingCode::EdgeTypeUndeclared
            | FindingCode::ComponentTypeUndeclared
            | FindingCode::ComposesUnresolved
            | FindingCode::ComposesSelfReference
            | FindingCode::ComposesCycle
            | FindingCode::EdgeUnproven
            | FindingCode::EdgeProofPathMissing
            | FindingCode::EdgeProofMethodNotFound
            | FindingCode::UsesUnknownKind
            | FindingCode::UsesReservedPrefixCollision
            | FindingCode::UsesNameCollision
            | FindingCode::BindingOutsideUses
            | FindingCode::UnresolvedCrossLayerImport
            | FindingCode::DuplicateEdgeId
            | FindingCode::DuplicateComponentName
            | FindingCode::ConnectsSelfReference
            | FindingCode::RootsOverlap
            | FindingCode::EnforcesUnknownConstitution
            | FindingCode::ComplianceViolation
            | FindingCode::CoverageGap
            | FindingCode::StructuralConstraintViolation => Barrier::Link,
        }
    }

    /// True when this is one of the codes whose suppression rule depends on
    /// a `Depends on` edge between the spec set involved in the finding.
    /// Used by `verify_target_conflicts` and `verify_ref_target_overlap`.
    /// Today the suppression is decided pre-emit (the verifier short-circuits
    /// before constructing the `LinkError`); this method exists so future
    /// code can match on the kind structurally instead of the message text.
    pub fn is_dependency_suppressible(&self) -> bool {
        matches!(
            self,
            FindingCode::TargetConflict | FindingCode::RefTargetOverlap
        )
    }

    /// `diagnostic-surface` R1 `hint_present` + R7 `quality_gate`: returns the
    /// quality-gate state for this finding code. `Backfilled` carries a
    /// non-empty `Hint` and `Example` (enforced by the newtype constructors);
    /// `Pending` is the migration-permitted state (R1 explicitly allows empty
    /// hints during the burndown). The exhaustive `match` makes adding a new
    /// variant a compile-time forcing function — both arms must list it.
    ///
    /// `Schema(_)` is currently `Pending` (deferred to the schema sub-crate);
    /// `Unknown(_)` is the §8.1 escape hatch and stays `Pending` by design.
    pub fn diagnostic_text(&self) -> DiagnosticText {
        match self {
            // ── Seeded per `diagnostic-surface` R1 success.shape ──
            //
            // Constructors are wrapped in `const { ... }` inline-const blocks
            // so the non-empty assertion in `Hint::new` / `Example::new` is
            // evaluated at compile time. An empty seed is a build failure,
            // not a runtime panic at first call.
            FindingCode::EmptyBlock => DiagnosticText::Backfilled {
                hint: const { Hint::new("the block was declared but has zero entries") },
                example: const { Example::new("Define\n  term_a: a brief description") },
            },
            FindingCode::MissingRequiredField => DiagnosticText::Backfilled {
                hint: const { Hint::new("a required header field is missing from the file") },
                example: const {
                    Example::new(
                        "lang: mast/2\nspec: my-spec\ntitle: My spec\nstatus: pending\nversion: 1",
                    )
                },
            },
            FindingCode::DuplicateRuleId => DiagnosticText::Backfilled {
                hint: const { Hint::new("two rules in the same spec share the same numeric ID") },
                // Example shows the actual error: two `Rule R1` blocks. The
                // second occurrence is what trips DuplicateRuleId.
                example: const {
                    Example::new("Rule R1 [pending]\n  Given ...\n\nRule R1 [pending]\n  Given ...")
                },
            },
            FindingCode::NonPositiveRuleId => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("rule IDs must be positive integers (R1, R2, ...); R0 is reserved")
                },
                example: const { Example::new("Rule R1 [pending]\n  Given ...") },
            },
            FindingCode::DuplicateInvariantId => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("two Invariant entries in the same spec share the same numeric ID")
                },
                example: const {
                    Example::new("Invariant I1.a [active]\n  ...\n\nInvariant I2.b [active]\n  ...")
                },
            },
            FindingCode::NonSequentialInvariantId => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "Invariant IDs must be sequential starting at 1 (I1, I2, ...) in document order",
                    )
                },
                example: const {
                    Example::new("Invariant I1.a [active]\n  ...\n\nInvariant I2.b [active]\n  ...")
                },
            },
            FindingCode::InvalidInvariantStatus => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "Invariant status chip literal must be one of new, active, amended, retired",
                    )
                },
                example: const { Example::new("Invariant I1.a [active]\n  ...") },
            },
            FindingCode::DuplicateDefine => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "two Define entries share the same name; names must be unique within a Define block",
                    )
                },
                // Example shows the actual error: two `term_a:` entries. The
                // second occurrence is what trips DuplicateDefine.
                example: const {
                    Example::new(
                        "Define\n  term_a: first description\n  term_a: second description",
                    )
                },
            },
            FindingCode::DuplicateHeaderField => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the same header key appears more than once; each header field may only be declared once",
                    )
                },
                // Example shows the actual error: two `title:` lines.
                example: const { Example::new("title: First title\ntitle: Second title") },
            },
            FindingCode::InvalidBoundaryDirection => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("Boundary entries must use `in:` or `out:` as the direction prefix")
                },
                // Example shows the actual error: `sideways:` is not a valid
                // boundary direction.
                example: const { Example::new("Boundary\n  sideways: misuse of direction") },
            },
            FindingCode::WeaselWord => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a hedging word appears in spec prose; the normative prefix (MUST/SHOULD/MAY) already carries the obligation level, so state the behavior declaratively and measurably -- write `SHOULD fast: checkout completes within 2s`, not `SHOULD fast: checkout should complete quickly`",
                    )
                },
                // Example shows the actual error: the constraint body repeats
                // the obligation ("should") that the SHOULD prefix already
                // states, instead of declaring the observable behavior.
                example: const { Example::new("    SHOULD fast: checkout should complete quickly") },
            },
            FindingCode::ProseLineTooWide => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a prose line exceeds the line-width budget; wrap it across continuation lines (or a `|` block for a rule clause), or run `mast lint fmt --wrap`",
                    )
                },
                example: const {
                    Example::new("    MUST k: a very long constraint value that runs past the configured width budget without any line breaks")
                },
            },
            FindingCode::OpenMarker => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "an `open:` marker flags an undecided value; resolve and remove before graduating the rule",
                    )
                },
                // Open markers are themselves the trigger; the example shows
                // one in situ so authors can see the shape the lint catches.
                example: const {
                    Example::new("Rule R1 [pending]\n  Given ...\n  Then ...\n    open: pick a value for {limit}")
                },
            },
            FindingCode::MissingRule => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "active and amended specs must declare at least one `Rule R<n>` block",
                    )
                },
                // Example shows the corrective shape: the minimal rule that
                // unblocks an active spec.
                example: const { Example::new("Rule R1 [active $impl]\n  Given ...\n  Then ...") },
            },
            FindingCode::RationaleKey => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "constraint keys `rationale` and `reason` describe motivation, not behavior; move to a design doc or an open: marker",
                    )
                },
                // Example shows the actual error: a constraint named
                // `rationale` under a Then clause.
                example: const { Example::new("  Then ...\n    rationale: keeps the loop short") },
            },
            FindingCode::NewSpecMissingOpenMarkers => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "new specs with rules should mark every undecided value with `open:` so reviewers can spot them",
                    )
                },
                // Example shows the corrective shape: a rule with at least one
                // open marker, which silences the warning.
                example: const {
                    Example::new(
                        "Rule R1 [pending]\n  Given ...\n  Then ...\n    open: pick the threshold",
                    )
                },
            },
            FindingCode::MissingRuleStatusChip => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("every rule needs a status chip in square brackets after the rule ID")
                },
                // Example shows the corrective shape: a chip is required.
                example: const { Example::new("Rule R1 [pending]\n  Given ...\n  Then ...") },
            },
            FindingCode::InvalidRuleStatus => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("rule status must be one of: pending, active, amended, retired")
                },
                // Example shows the actual error: `draft` is a spec-level
                // status but is not a valid rule chip status.
                example: const { Example::new("Rule R1 [draft]\n  Given ...\n  Then ...") },
            },
            FindingCode::NewRuleHasAnchors => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "rules with status [pending] have no implementation yet, so they must not carry $symbol anchors",
                    )
                },
                // Example shows the actual error: a [pending] chip with an anchor.
                example: const { Example::new("Rule R1 [new $impl]\n  Given ...\n  Then ...") },
            },
            FindingCode::ImplementedRuleMissingAnchor => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "rules with status [active] or [amended] must carry at least one $symbol anchor pointing to the implementing code",
                    )
                },
                // Example shows the corrective shape: the anchor goes inside
                // the chip after the status word.
                example: const { Example::new("Rule R1 [active $impl]\n  Given ...\n  Then ...") },
            },
            FindingCode::UndeclaredRuleAnchor => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the rule's $symbol anchor must also be declared in References or Targets",
                    )
                },
                // Example shows the corrective shape: declare $impl in
                // Targets so the chip's anchor resolves.
                example: const {
                    Example::new(
                        "Targets\n  $impl @file=src/lib.rs#run\n\nRule R1 [active $impl]\n  Given ...\n  Then ...",
                    )
                },
            },
            FindingCode::DefineUsesFileRef => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "Define entries hold conceptual names; `@file=` belongs in References or Targets with a $symbol declaration",
                    )
                },
                // Example shows the actual error: a Define value starting
                // with `@file=`.
                example: const { Example::new("Define\n  module: @file=src/lib.rs") },
            },
            FindingCode::DuplicateSymbol => DiagnosticText::Backfilled {
                hint: const { Hint::new("$symbol names must be unique within References and Targets") },
                // Example shows the actual error: two `$impl` lines in the
                // same block.
                example: const {
                    Example::new(
                        "Targets\n  $impl @file=src/lib.rs#first\n  $impl @file=src/lib.rs#second",
                    )
                },
            },
            FindingCode::ExtendsSelfReference => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("a spec cannot extend itself; remove the extends line or point it at a parent spec")
                },
                // Example shows the actual error: the spec id and the
                // extends target are identical.
                example: const { Example::new("spec: my-spec\nextends: my-spec") },
            },

            // ── Header extension validators ────────────────────────────────
            FindingCode::MissingRequiredExtensionField => DiagnosticText::Backfilled {
                hint: const { Hint::new("a required extension field is missing from the header") },
                // Example shows the corrective shape: a project schema that
                // declares `archetype` as required must have it present.
                example: const {
                    Example::new(
                        "lang: mast/2\nspec: my-spec\ntitle: My spec\nstatus: pending\nversion: 1\narchetype: protocol",
                    )
                },
            },
            FindingCode::ExtensionKeyNotLowercase => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("extension field keys MUST be lowercase; uppercase characters are not permitted")
                },
                // Example shows the actual error: `Owner:` has an uppercase
                // initial letter.
                example: const { Example::new("Owner: someone") },
            },
            FindingCode::UnknownExtensionField => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("extension field name is not declared in the project's mspec.schema extension list")
                },
                // Example shows the actual error: the key is not in any
                // schema.
                example: const { Example::new("undeclared_field: some value") },
            },
            FindingCode::LangExtensionMismatch => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the optional `lang:` header must match the file extension when present (`mast/2` for .mspec, `march/1` for .march, `march-types/1` for .mtypes); current scaffolds omit the header, so deleting the `lang:` line is also a valid fix",
                    )
                },
                // Example shows the actual error: a .mspec file declaring
                // the L6 `march/1` lang.
                example: const { Example::new("lang: march/1\nspec: my-spec") },
            },

            // ── Constitution per-file validators ───────────────────────────
            FindingCode::TierCountZero => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a spec with `kind: constitution` must declare at least one tier in a Tiers block",
                    )
                },
                example: const { Example::new("Tiers\n  baseline: R1, R2, R3") },
            },
            FindingCode::TierSyntaxInvalid => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "tier values must use one of: `R*` (wildcard), `tier_ref + R1, R2` (composition), or `R1, R2` (explicit list)",
                    )
                },
                example: const {
                    Example::new(
                        "Tiers\n  baseline: R1, R2, R3\n  standard: baseline + R4, R5\n  full: R*",
                    )
                },
            },
            FindingCode::TierNotMonotonic => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "each tier must be a strict superset of the previous tier; add the missing rules or reorder the tiers",
                    )
                },
                example: const {
                    Example::new("Tiers\n  baseline: R1, R2\n  standard: baseline + R3, R4")
                },
            },
            FindingCode::RStarNotInFinalTier => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "`R*` (all rules) may only appear on the last tier; move it to the final tier entry",
                    )
                },
                example: const { Example::new("Tiers\n  baseline: R1, R2\n  full: R*") },
            },

            // ── Governance domain-enforcement validators ────────────────────
            FindingCode::RootsTrailingSlash => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "roots: values MUST end with a trailing slash (e.g. `lang/` not `lang`) to denote a directory scope",
                    )
                },
                example: const { Example::new("roots: lang/") },
            },
            FindingCode::EnforcesTargetValid => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "enforces: values MUST use bracket syntax `<id>[<tier>]` with no space before `[` and a non-empty tier name",
                    )
                },
                example: const { Example::new("enforces: gov-constitution[baseline]") },
            },

            // ── Governance compliance validators ────────────────────────────
            FindingCode::EnforcesWaiveReasonRequired => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "waive-<C>: entries MUST include a quoted justification string after the rule IDs explaining why the domain does not comply",
                    )
                },
                // Example shows the actual error: rule IDs without justification.
                example: const {
                    Example::new(
                        "waive-ci-gates: R3 \"not applicable: this domain has no CI pipeline\"",
                    )
                },
            },
            FindingCode::ComplianceUnknownRule => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "every rule ID in a Compliance block's certified/pending/waive entry MUST exist — either as a Rule R<n> in the certifying spec, or in the enforced constitution tier's resolved rule set",
                    )
                },
                example: const { Example::new("Compliance my-constitution\n  certified: R1, R2") },
            },
            FindingCode::ComplianceConstitutionMissing => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a Compliance block MUST name the constitution it certifies against (the spec ID after the `Compliance` keyword)",
                    )
                },
                example: const { Example::new("Compliance gov-constitution\n  certified: yes") },
            },
            FindingCode::ComplianceTierMissing => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a Compliance block that carries an `enforces:` entry MUST name a non-empty tier",
                    )
                },
                example: const {
                    Example::new(
                        "Compliance gov-constitution\n  enforces: baseline\n  certified: R1",
                    )
                },
            },

            // ── Governance linker verify sub-checks ────────────────────────
            FindingCode::RootsOverlap => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "two .march files declare overlapping roots: prefixes; each source file must map to at most one domain",
                    )
                },
                example: const {
                    Example::new("roots: lang/\n# conflicts with: roots: lang/parser/ in another .march file")
                },
            },
            FindingCode::EnforcesUnknownConstitution => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "enforces: references a constitution ID that does not exist, is not kind: constitution, or names an unknown tier",
                    )
                },
                example: const { Example::new("enforces: gov-constitution[baseline]") },
            },
            FindingCode::ComplianceViolation => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "this spec is governed by a domain that enforces a constitutional rule the spec does not satisfy; severity is modulated by compliance state",
                    )
                },
                example: const { Example::new("certify-gov-constitution: R1, R3") },
            },
            FindingCode::CoverageGap => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "this domain does not enforce an active constitution; add an enforces: header to declare compliance intent",
                    )
                },
                example: const { Example::new("enforces: gov-constitution[baseline]") },
            },
            FindingCode::StructuralConstraintViolation => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "this governed spec is missing a structural element (block, header, or Targets entry) required by a constitutional rule; add the missing element or adjust the compliance declaration",
                    )
                },
                example: const {
                    Example::new("# In the .march file:\ncertify-my-constitution: R5\n# In the governed spec: ensure the structure demanded by R5 is present")
                },
            },

            // ── Per-file placeholders / exports / new-active mismatch ───────
            FindingCode::UnresolvedPlaceholder => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "rule placeholder {name} does not match any local Define entry; add a Define entry or use a dotted cross-spec reference",
                    )
                },
                // Example shows the actual error: {unknown} is referenced
                // but only {known} is declared.
                example: const {
                    Example::new(
                        "Define\n  known: a term\n\nRule R1 [pending]\n  Given {unknown}\n  Then ...",
                    )
                },
            },
            FindingCode::UnresolvedInvariantPlaceholder => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "invariant placeholder {name} does not match any local Define entry or `uses { kind:Name } from <spec>` import; add the Define entry or the uses import, or write the name as plain prose",
                    )
                },
                // Example shows the actual error: the Invariants block
                // references a term that the Define block doesn't declare.
                example: const {
                    Example::new("Define\n  known: a term\n\nInvariants\n  {unknown} must hold")
                },
            },
            FindingCode::NewSpecHasActiveRule => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("a pending/queued spec cannot contain [active] rules; graduate via `mast spec patch <id> rule set-status <n> --status active --anchor <name>` (which auto-flips a pending spec to active in the same write), or set the header to `status: active` in the same write, or keep the rule [pending]")
                },
                // Example shows the actual error: status: pending alongside an
                // [active] rule.
                example: const {
                    Example::new(
                        "status: pending\n\nRule R1 [active $impl]\n  Given ...\n  Then ...",
                    )
                },
            },
            FindingCode::ExportNotDefined => {
                DiagnosticText::Backfilled {
                    hint: const {
                        Hint::new("an entry in the Exports block does not match any name in the Define block")
                    },
                    // Example shows the actual error: `missing` is exported
                    // but never defined.
                    example: const { Example::new("Define\n  declared: a term\n\nExports\n  missing") },
                }
            }

            // ── Extends / reserved-prefix per-file ─────────────────────────
            FindingCode::ExtendsDuplicatesDepends => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the same spec appears in both `extends` and `Depends on`; pick one — extends already implies a hard dependency",
                    )
                },
                // Example shows the actual error: parent-spec listed
                // twice.
                example: const { Example::new("extends: parent-spec\n\nDepends on\n  parent-spec") },
            },
            FindingCode::ReservedKeyBadSuffix => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the suffix after `success.` or `invariant.` must start with a lowercase letter and contain only lowercase letters, digits, and underscores",
                    )
                },
                // Example shows the actual error: `Invalid-Key` has
                // uppercase and a hyphen, both disallowed.
                example: const { Example::new("    success.Invalid-Key: must hold") },
            },
            FindingCode::DuplicateReservedKey => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("the same reserved key (success.* or invariant.*) appears more than once in a single rule")
                },
                // Example shows the actual error: two `success.login_flow`
                // constraints in the same rule.
                example: const {
                    Example::new(
                        "Rule R1 [pending]\n  Given ...\n    success.login_flow: first\n    success.login_flow: second",
                    )
                },
            },

            // ── Style / rationale Warnings ─────────────────────────────────
            FindingCode::SuccessCriterionNotFalsifiable => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "success.<name> constraints must carry a falsifiable anchor (`| block`, `code span`, $symbol, \"literal\", @file=, or numeric comparator), not pure prose",
                    )
                },
                // Example shows the actual error: a success.* constraint
                // that reads as opinion.
                example: const {
                    Example::new("    success.feels_right: the team is comfortable with this")
                },
            },
            FindingCode::ConditionalGivenSuggestWhen => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "Given clause uses conditional language (if/when/unless) but no When clause was declared; lift the condition into a When clause",
                    )
                },
                // Example shows the actual error: "when authenticated"
                // hidden inside Given.
                example: const {
                    Example::new(
                        "Rule R1 [pending]\n  Given a request when authenticated\n  Then ...",
                    )
                },
            },
            FindingCode::MustWithStyleLanguage => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "MUST constraint contains recommendation language (prefer, ideally, where feasible); downgrade to SHOULD or remove the hedge",
                    )
                },
                // Example shows the actual error: a MUST-prefixed
                // constraint softened with "ideally where feasible".
                example: const {
                    Example::new(
                        "Rule R1 [pending]\n  Given ...\n  Then ...\n    read_only: MUST ideally where feasible avoid mutation",
                    )
                },
            },

            FindingCode::GraduationReady => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "all numbered rules are implemented but the spec status is still new; run `mast describe graduate` to check readiness",
                    )
                },
                example: const {
                    Example::new(
                        "status: pending\n\nRule R1 [active $anchor]\n  Given ...\n  Then ...",
                    )
                },
            },

            // ── References misuse + per-file IO catch-all ──────────────────
            FindingCode::SpecFileNotAllowed => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "References cannot target a .mspec file; use `Depends on` for spec relationships, `Cites` for rule pinning, or `{spec.term}` for cross-spec references",
                    )
                },
                // Example shows the actual error: a References entry
                // pointing at another .mspec.
                example: const { Example::new("References\n  $other @file=other.mspec") },
            },
            FindingCode::FileIo => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a filesystem operation failed during per-file lint: read failure, parse failure, or collect failure",
                    )
                },
                // Example shows the actual error-message shape, not a
                // .mspec snippet — FileIo wraps an IO cause.
                example: const { Example::new("cannot read specs/broken.mspec: permission denied") },
            },
            FindingCode::NonAsciiContent => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the file contains a byte outside the ASCII-only corpus convention; rewrite smart quotes, em-dashes, arrows, and other non-ASCII characters to their ASCII equivalents",
                    )
                },
                // Example shows the position-attributed error message a
                // user sees when an editor saves a smart quote into a
                // .mspec file. The byte 0xE2 is the UTF-8 lead for the
                // smart-quote glyphs (U+2018, U+2019, U+201C, U+201D).
                example: const { Example::new("non-ASCII byte 0xe2 at offset 142 (line 7, col 23)") },
            },

            // ── Per-rule Cites validators ──────────────────────────────────
            FindingCode::EmptyCite => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("Cites clause is declared but has no entries; add at least one citation or remove the clause")
                },
                // Example shows the actual error: a Cites: line with
                // nothing after it.
                example: const { Example::new("Rule R1 [pending]\n  Cites:\n  Given ...\n  Then ...") },
            },
            FindingCode::SelfCite => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("a rule cannot cite itself; remove the self-reference or cite a different rule")
                },
                // Example shows the actual error: my-spec R1 cited inside
                // my-spec R1 itself.
                example: const {
                    Example::new(
                        "spec: my-spec\n\nRule R1 [pending]\n  Cites: my-spec R1\n  Given ...",
                    )
                },
            },
            FindingCode::DuplicateCite => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("the same (spec, rule) pair appears more than once in a single Cites clause; remove the duplicate")
                },
                // Example shows the actual error: other-spec R5 listed
                // twice.
                example: const {
                    Example::new(
                        "Rule R1 [pending]\n  Cites: other-spec R5, other-spec R5\n  Given ...",
                    )
                },
            },
            FindingCode::UnnamedCite => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("Cites clauses are only valid on named rules (R1 and higher); rule R0 cannot carry citations")
                },
                // Example shows the actual error: Cites attached to a
                // Rule R0.
                example: const { Example::new("Rule R0\n  Cites: other-spec R1\n  Given ...") },
            },

            // ── Cite-verify linker codes ───────────────────────────────────
            FindingCode::CiteInvariantNeedsName => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "an invariant citation must name the invariant (`spec.I<n>.name`); a bare `spec.I<n>` is a fragile pin because I<n> numbers get renumbered during migration",
                    )
                },
                // Example shows the actual error: a bare invariant cite with
                // no `.name` handle.
                example: const { Example::new("Rule R1 [pending]\n  Cites other-spec.I3\n  Given ...") },
            },
            FindingCode::CiteUnknownTarget => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the cited spec or rule does not exist in the corpus; check the spec ID and rule ID",
                    )
                },
                // Example shows the actual error: citing R99 in a spec
                // that has no rule R99.
                example: const {
                    Example::new("Rule R1 [pending]\n  Cites: other-spec R99\n  Given ...")
                },
            },
            FindingCode::CiteMissingLock => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("no row in mast.lock matches this Cites entry; run `mast cite ack <spec>.R<n>` (or `mast cite ack --all`) to hash the cited rule and add the mast.lock row")
                },
                // Example shows the actual error: a Cites entry that has
                // never been acknowledged into the lockfile.
                example: const { Example::new("Rule R1 [pending]\n  Cites: other-spec R5\n  Given ...") },
            },
            FindingCode::CiteUnknownPrefix => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the lockfile row's hash uses a prefix the current binary does not recognize; the lockfile may have been written by a newer mast",
                    )
                },
                // Example shows the actual error: a lockfile row whose
                // hash uses an unregistered prefix.
                example: const {
                    Example::new(
                        "[[entry]]\nfrom = \"my-spec:R1\"\nto = \"other-spec:R5\"\nhash = \"future-prefix-v9:abcd1234\"",
                    )
                },
            },
            FindingCode::CiteStalePin => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the cited rule's content has changed since the lockfile row was acknowledged; review the diff and re-ack with `mast cite ack`",
                    )
                },
                // Example shows the actual error: a lockfile row whose
                // hash no longer matches the cited rule.
                example: const {
                    Example::new(
                        "[[entry]]\nfrom = \"my-spec:R1\"\nto = \"other-spec:R5\"\nhash = \"blake3-v1+fmt-v1:stale___\"",
                    )
                },
            },
            FindingCode::CiteNeedsReack => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the lockfile row uses a known-but-older hash-prefix version; run `mast cite ack` to migrate to the current prefix",
                    )
                },
                // Example shows the actual error: a lockfile row whose
                // prefix is registered but flagged as superseded.
                example: const {
                    Example::new(
                        "[[entry]]\nfrom = \"my-spec:R1\"\nto = \"other-spec:R5\"\nhash = \"blake3-v0:abcd1234\"",
                    )
                },
            },
            FindingCode::CiteDanglingPin => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a row in mast.lock has no corresponding Cites entry; remove the stale row with `mast cite ack` after deleting the cite, or restore the cite",
                    )
                },
                // Example shows the actual error: a lockfile row whose
                // (from, to) pair is no longer cited.
                example: const {
                    Example::new(
                        "[[entry]]\nfrom = \"my-spec:R1\"\nto = \"orphaned-spec:R5\"\nhash = \"blake3-v1+fmt-v1:abcd1234\"",
                    )
                },
            },

            // ── Cross-spec resolver linker codes ───────────────────────────
            FindingCode::UndeclaredImport => {
                DiagnosticText::Backfilled {
                    hint: const {
                        Hint::new("the `Depends on` line references a spec that does not exist in the corpus")
                    },
                    // Example shows the actual error: a Depends on entry for
                    // an unknown spec ID.
                    example: const { Example::new("Depends on\n  unknown-spec") },
                }
            }
            FindingCode::ExtendsUnknownSpec => {
                DiagnosticText::Backfilled {
                    hint: const {
                        Hint::new("the `extends` line references a spec that does not exist in the corpus")
                    },
                    // Example shows the actual error: extends pointing at a
                    // spec that's not in the workspace.
                    example: const { Example::new("extends: nonexistent-parent") },
                }
            }
            FindingCode::UnresolvedSpecRef => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a typed spec-ref extension field references a spec ID that does not exist in the corpus",
                    )
                },
                // Example shows the actual error: an extension field
                // declared in mspec.schema as a spec-ref points at an
                // unknown spec.
                example: const { Example::new("my-spec-ref-field: nonexistent-spec") },
            },
            FindingCode::UnresolvedSpecConstraint => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a typed spec-constraint extension field references a spec ID that does not exist in the corpus",
                    )
                },
                // Example shows the actual error: a spec-constraint
                // extension field points at an unknown spec.
                example: const { Example::new("requires: nonexistent-spec >= 1") },
            },
            FindingCode::SpecConstraintVersionMismatch => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a typed spec-constraint requires a minimum version that the target spec does not satisfy",
                    )
                },
                // Example shows the actual error: requires v3 but the
                // target is at v2.
                example: const {
                    Example::new(
                        "# in this spec:\nrequires: other-spec >= 3\n\n# in other-spec.mspec:\nversion: 2",
                    )
                },
            },
            FindingCode::UnresolvedReference => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a cross-spec placeholder {spec.term} did not resolve; check that the spec is in `Depends on` and the term is exported",
                    )
                },
                // Example shows the actual error: {other-spec.missing}
                // where other-spec has no `missing` Define entry.
                example: const {
                    Example::new(
                        "Depends on\n  other-spec\n\nRule R1 [pending]\n  Given {other-spec.missing}\n  Then ...",
                    )
                },
            },
            FindingCode::TargetConflict => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "two specs target overlapping paths; narrow one anchor to a specific symbol (e.g. @file=src/router.ts#createLink) or split the file so each spec governs its own target",
                    )
                },
                // Example shows the actual error: two specs claim
                // ownership of the same file via @file=.
                example: const {
                    Example::new(
                        "# spec-a.mspec\nTargets\n  $impl @file=src/lib.rs\n\n# ---\n\n# spec-b.mspec\nTargets\n  $impl @file=src/lib.rs",
                    )
                },
            },
            FindingCode::RefTargetOverlap => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a path referenced by one spec is targeted by another; narrow one anchor to a specific symbol (e.g. @file=src/router.ts#createLink) or split the file so each spec governs its own target",
                    )
                },
                // Example shows the actual error: spec-a References what
                // spec-b Targets, with no dep edge.
                example: const {
                    Example::new(
                        "# spec-a.mspec\nReferences\n  $r @file=src/lib.rs\n\n# ---\n\n# spec-b.mspec\nTargets\n  $t @file=src/lib.rs",
                    )
                },
            },

            // ── Linker: shadow / cycle / duplicate ─────────────────────────
            FindingCode::DefineShadowsImport => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a local Define entry name is identical to an imported spec ID; rename the Define entry to avoid ambiguity",
                    )
                },
                // Example shows the actual error: a Define entry whose
                // name matches a spec from Depends on.
                example: const {
                    Example::new(
                        "Depends on\n  imported-spec\n\nDefine\n  imported-spec: shadows the dep",
                    )
                },
            },
            FindingCode::DuplicateSpecId => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("two different .mspec files declare the same spec ID; IDs must be globally unique within the corpus")
                },
                // Example shows the actual error: the same `spec:
                // shared-id` line in two files.
                example: const {
                    Example::new(
                        "# specs/a.mspec\nspec: shared-id\n\n# ---\n\n# specs/b.mspec\nspec: shared-id",
                    )
                },
            },
            FindingCode::CycleDetected => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the `Depends on` graph contains a cycle; specs must not transitively depend on each other",
                    )
                },
                // Example shows the actual error: a -> b -> a.
                example: const {
                    Example::new(
                        "# spec-a.mspec\nspec: a\nDepends on\n  b\n\n# ---\n\n# spec-b.mspec\nspec: b\nDepends on\n  a",
                    )
                },
            },

            // ── File-ref verifier (@file= resolution) ──────────────────────
            FindingCode::FileRefPathMissing => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the @file= path does not exist on disk relative to the workspace root",
                    )
                },
                example: const { Example::new("References\n  $impl @file=src/nonexistent.rs") },
            },
            FindingCode::DesignAnchorOnActiveRule => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "active spec has a design anchor; graduate to a code @file= anchor before activating",
                    )
                },
                example: const { Example::new("Targets\n  $design @file=docs/my-feature-design.md") },
            },
            FindingCode::StaleDesignHeader => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "active spec still carries a design: or plan: header; consider archiving the doc or removing the header",
                    )
                },
                example: const { Example::new("design: docs/my-feature-design.md") },
            },
            FindingCode::DesignHeaderBadSuffix => DiagnosticText::Backfilled {
                hint: const { Hint::new("design: header value must end in -design.md") },
                example: const { Example::new("design: docs/my-feature-design.md") },
            },
            FindingCode::PlanHeaderBadSuffix => DiagnosticText::Backfilled {
                hint: const { Hint::new("plan: header value must end in -plan.md") },
                example: const { Example::new("plan: docs/my-feature-plan.md") },
            },
            FindingCode::HeaderPathNotFound => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "design: or plan: header references a file that does not exist on disk",
                    )
                },
                example: const { Example::new("design: docs/my-feature-design.md") },
            },
            FindingCode::FileRefMethodNotFound => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the @file= path exists but the trailing #Symbol or :Method substring was not found in the file (case-sensitive substring match)",
                    )
                },
                // Example shows the actual error: an anchor naming a
                // symbol that isn't present in the file.
                example: const { Example::new("References\n  $impl @file=src/lib.rs#nonexistent_fn") },
            },
            FindingCode::FileRefIoError => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "reading the @file= target failed with a non-NotFound IO error (permission denied, broken symlink, or device error)",
                    )
                },
                // Example shows the actual error: the file exists but is
                // unreadable.
                example: const { Example::new("References\n  $impl @file=secrets/locked.rs#run") },
            },

            // ── L6 .march edges verifier ───────────────────────────────────
            FindingCode::EdgeTypeUndeclared => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "repoint the edge to a declared edge-type if one fits the real transport, or add an `edge-type <Name>` entry to the .mtypes file if the vocabulary is missing it; empty brackets -[]-> require a .mtypes `default-edge-type:` header",
                    )
                },
                // Example shows the actual error: edge typed with
                // [UnknownType] when no .mtypes declares it.
                example: const { Example::new("Edges\n  ComponentA -> ComponentB [UnknownType]") },
            },
            FindingCode::ComponentTypeUndeclared => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "declare the component kind in a .mtypes ComponentTypes block, or use the generic `component` keyword",
                    )
                },
                example: const {
                    Example::new("ComponentTypes\n  component-type service\n    description: handles requests")
                },
            },
            FindingCode::ComposesUnresolved => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "each composes entry must name a local component or a component imported through a uses statement",
                    )
                },
                example: const { Example::new("service Api\n  composes: AuthMiddleware") },
            },
            FindingCode::ComposesSelfReference => DiagnosticText::Backfilled {
                hint: const { Hint::new("a component cannot compose itself; remove the self-reference") },
                example: const { Example::new("service Api\n  composes: Api") },
            },
            FindingCode::ComposesCycle => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the local composes graph must be acyclic; break the cycle by removing one dependency",
                    )
                },
                example: const { Example::new("service A\n  composes: B\n\nservice B\n  composes: A") },
            },
            FindingCode::EdgeUnproven => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the Edges declaration carries neither an @file= proof nor a `note:` justification; one is required",
                    )
                },
                // Example shows the actual error: an edge with neither
                // proof nor note.
                example: const { Example::new("Edges\n  ComponentA -> ComponentB [Imports]") },
            },
            FindingCode::EdgeProofPathMissing => DiagnosticText::Backfilled {
                hint: const { Hint::new("the edge @file= proof path does not exist on disk") },
                // Example shows the actual error: the proof file is
                // missing.
                example: const {
                    Example::new("Edges\n  ComponentA -> ComponentB [Imports] @file=src/missing.rs")
                },
            },
            FindingCode::EdgeProofMethodNotFound => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the edge @file=path#Symbol proof exists but the #Symbol substring is not found in the file",
                    )
                },
                // Example shows the actual error: the proof file exists
                // but the anchor symbol is absent.
                example: const {
                    Example::new(
                        "Edges\n  ComponentA -> ComponentB [Imports] @file=src/lib.rs#missing_call",
                    )
                },
            },

            FindingCode::EdgeDebtUnknownType => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "edge debt `!<type>` must be one of: bypass, dep-inversion, dup-path, overreach, debt; status must be ack, pending, or resolved",
                    )
                },
                example: const {
                    Example::new("Edges\n  edge e1: A -[Imports]-> B !dep-inversion(pending)")
                },
            },
            FindingCode::EdgeDebtNeedsReason => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a `!debt` edge annotation requires a `reason:` continuation line carrying the prose justification",
                    )
                },
                example: const {
                    Example::new(
                        "Edges\n  edge e1: A -[Reads]-> B !debt\n    reason: explains why this edge carries generic debt",
                    )
                },
            },

            // ── L6 `uses { kind:name } from <id>` validators ──────────────
            FindingCode::UsesUnknownKind => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the kind in `uses { kind:Name } from <id>` must be one of: component, edge, edge-type, rule, define, spec",
                    )
                },
                // Example shows the actual error: `widget` is not a
                // valid kind.
                example: const { Example::new("uses { widget:MyName } from other-spec") },
            },
            FindingCode::UsesReservedPrefixCollision => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a `uses` entry's name equals a reserved constraint-key prefix (`success` or `invariant`); rename the imported entity",
                    )
                },
                // Example shows the actual error: importing under the
                // name `success` collides with the success.* prefix.
                example: const { Example::new("uses { define:success } from other-spec") },
            },
            FindingCode::UsesNameCollision => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("two `uses` entries declare the same name; only the first occurrence wins, so the second is shadowed")
                },
                // Example shows the actual error: two entries named
                // `MyName` in the same uses statement.
                example: const { Example::new("uses { component:MyName, edge:MyName } from other-spec") },
            },
            FindingCode::BindingOutsideUses => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new("a rule status chip binds to a `.march` component/port/edge that the spec does not import; add a matching `uses { component:X } from <domain>` (or `edge:X`) import so the binding is in scope")
                },
                example: const { Example::new("uses { component:Corpus } from store") },
            },
            FindingCode::UnresolvedCrossLayerImport => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a `uses { component:X } from <domain>` import names a component that does not exist in the target domain's `.march` exported set; check the spelling or declare the component",
                    )
                },
                example: const { Example::new("uses { component:Corpus } from store") },
            },
            FindingCode::DuplicateEdgeId => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "two `edge <id>:` declarations in one `.march` file share the same edge ID; edge IDs must be unique within a file",
                    )
                },
                example: const {
                    Example::new("Edges\n  edge e1: A -[Reads]-> B\n  edge e2: B -[Reads]-> C")
                },
            },
            FindingCode::DuplicateComponentName => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "two component declarations in one `.march` file share the same name; component names must be unique within a file",
                    )
                },
                example: const { Example::new("component Worker\ncomponent Scheduler") },
            },
            FindingCode::ConnectsSelfReference => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "an edge connects a component to itself; a self-connection is a modeling smell, parallel to a `composes:` self-reference",
                    )
                },
                example: const { Example::new("Edges\n  edge e1: A -[Reads]-> B") },
            },
            FindingCode::MarchSpecIdMismatch => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "a `.march` `spec:` value must equal the file basename; rename the file or the spec id so the domain id matches its filename",
                    )
                },
                example: const { Example::new("spec: accounts   (in accounts.march)") },
            },
            FindingCode::DuplicateExport => DiagnosticText::Backfilled {
                hint: const {
                    Hint::new(
                        "the same name appears twice in an Exports block; each exported name must be listed once",
                    )
                },
                example: const { Example::new("Exports\n  widget\n  gadget") },
            },

            // ── Parameterized: Schema(SchemaCode) ──────────────────────────
            //
            // Forwarded to `mast-lint-schema` where the per-variant
            // hint / example catalog lives. The strings come through
            // method calls (not literals), so we use the runtime
            // `Hint::new` / `Example::new` constructors — they panic on
            // empty input, but `SchemaCode::hint` / `SchemaCode::example`
            // return non-empty `&'static str` for every variant by
            // construction (see the `r7_schema_burndown` test in
            // `mast-lint-schema`).
            FindingCode::Schema(c) => DiagnosticText::Backfilled {
                hint: Hint::new(c.hint()),
                example: Example::new(c.example()),
            },
            // `Unknown(_)` is the §8.1 wire-input escape hatch —
            // producers in this crate never construct it, so there is
            // no canonical hint or example to attach.
            FindingCode::Unknown(_) => DiagnosticText::Pending,
        }
    }

    /// `diagnostic-surface` R1 `hint_present`: convenience accessor returning
    /// the non-empty hint string when the code is `Backfilled`, or `None`
    /// during migration. Used by the `error()` / `warning()` helpers to
    /// auto-populate `Result.hint` at every emit site.
    pub fn hint(&self) -> Option<&'static str> {
        match self.diagnostic_text() {
            DiagnosticText::Backfilled { hint, .. } => Some(hint.as_str()),
            DiagnosticText::Pending => None,
        }
    }

    /// `diagnostic-surface` R1 `example_present`: convenience accessor; see
    /// [`Self::hint`].
    pub fn example(&self) -> Option<&'static str> {
        match self.diagnostic_text() {
            DiagnosticText::Backfilled { example, .. } => Some(example.as_str()),
            DiagnosticText::Pending => None,
        }
    }
}

/// `diagnostic-surface` R7 `exhaustive_variant_enumeration`: every
/// non-parameterized `FindingCode` variant emitted by the lint family. The
/// R7 gate test iterates this slice to assert `diagnostic_text` is
/// `Backfilled` on every variant before any unfreeze of the patch surface.
///
/// `Schema(_)` is parameterized over `SchemaCode` and tracked separately in
/// `mast-lint-schema`; `Unknown(_)` is the §8.1 escape hatch and never
/// emitted by an in-crate producer.
///
/// **Maintenance contract:** adding a new variant to `FindingCode` MUST
/// append it here. The exhaustive `match` in
/// [`FindingCode::diagnostic_text`] forces a compile error if the variant
/// is missing from both arms, and the `named_codes_count_matches_expected`
/// unit test fails on count drift so the omission is caught in CI.
pub const NAMED_CODES: &[FindingCode] = &[
    FindingCode::DuplicateHeaderField,
    FindingCode::MissingRequiredField,
    FindingCode::MissingRequiredExtensionField,
    FindingCode::ExtensionKeyNotLowercase,
    FindingCode::UnknownExtensionField,
    FindingCode::EmptyBlock,
    FindingCode::InvalidBoundaryDirection,
    FindingCode::DuplicateDefine,
    FindingCode::WeaselWord,
    FindingCode::ProseLineTooWide,
    FindingCode::OpenMarker,
    FindingCode::MissingRule,
    FindingCode::UnresolvedPlaceholder,
    FindingCode::RationaleKey,
    FindingCode::NewSpecMissingOpenMarkers,
    FindingCode::MissingRuleStatusChip,
    FindingCode::InvalidRuleStatus,
    FindingCode::NewRuleHasAnchors,
    FindingCode::ImplementedRuleMissingAnchor,
    FindingCode::UndeclaredRuleAnchor,
    FindingCode::NewSpecHasActiveRule,
    FindingCode::DuplicateSymbol,
    FindingCode::DefineUsesFileRef,
    FindingCode::ExportNotDefined,
    FindingCode::NonPositiveRuleId,
    FindingCode::DuplicateRuleId,
    FindingCode::DuplicateInvariantId,
    FindingCode::NonSequentialInvariantId,
    FindingCode::InvalidInvariantStatus,
    FindingCode::UnresolvedInvariantPlaceholder,
    FindingCode::ExtendsSelfReference,
    FindingCode::ExtendsDuplicatesDepends,
    FindingCode::ReservedKeyBadSuffix,
    FindingCode::DuplicateReservedKey,
    FindingCode::SuccessCriterionNotFalsifiable,
    FindingCode::ConditionalGivenSuggestWhen,
    FindingCode::MustWithStyleLanguage,
    FindingCode::EmptyCite,
    FindingCode::SelfCite,
    FindingCode::DuplicateCite,
    FindingCode::UnnamedCite,
    FindingCode::SpecFileNotAllowed,
    FindingCode::FileIo,
    FindingCode::NonAsciiContent,
    FindingCode::CiteUnknownTarget,
    FindingCode::CiteMissingLock,
    FindingCode::CiteUnknownPrefix,
    FindingCode::CiteStalePin,
    FindingCode::CiteNeedsReack,
    FindingCode::CiteDanglingPin,
    FindingCode::UndeclaredImport,
    FindingCode::ExtendsUnknownSpec,
    FindingCode::UnresolvedSpecRef,
    FindingCode::UnresolvedSpecConstraint,
    FindingCode::SpecConstraintVersionMismatch,
    FindingCode::UnresolvedReference,
    FindingCode::TargetConflict,
    FindingCode::RefTargetOverlap,
    FindingCode::DefineShadowsImport,
    FindingCode::FileRefPathMissing,
    FindingCode::FileRefMethodNotFound,
    FindingCode::FileRefIoError,
    FindingCode::CycleDetected,
    FindingCode::DuplicateSpecId,
    FindingCode::EdgeTypeUndeclared,
    FindingCode::ComponentTypeUndeclared,
    FindingCode::ComposesUnresolved,
    FindingCode::ComposesSelfReference,
    FindingCode::ComposesCycle,
    FindingCode::EdgeUnproven,
    FindingCode::EdgeProofPathMissing,
    FindingCode::EdgeProofMethodNotFound,
    FindingCode::EdgeDebtUnknownType,
    FindingCode::EdgeDebtNeedsReason,
    FindingCode::UsesUnknownKind,
    FindingCode::UsesReservedPrefixCollision,
    FindingCode::UsesNameCollision,
    FindingCode::BindingOutsideUses,
    FindingCode::UnresolvedCrossLayerImport,
    FindingCode::DuplicateEdgeId,
    FindingCode::DuplicateComponentName,
    FindingCode::ConnectsSelfReference,
    FindingCode::MarchSpecIdMismatch,
    FindingCode::DuplicateExport,
    FindingCode::LangExtensionMismatch,
    FindingCode::TierCountZero,
    FindingCode::TierSyntaxInvalid,
    FindingCode::TierNotMonotonic,
    FindingCode::RStarNotInFinalTier,
    FindingCode::RootsTrailingSlash,
    FindingCode::EnforcesTargetValid,
    FindingCode::EnforcesWaiveReasonRequired,
    FindingCode::ComplianceUnknownRule,
    FindingCode::ComplianceConstitutionMissing,
    FindingCode::ComplianceTierMissing,
    FindingCode::RootsOverlap,
    FindingCode::EnforcesUnknownConstitution,
    FindingCode::ComplianceViolation,
    FindingCode::CoverageGap,
    FindingCode::StructuralConstraintViolation,
];

/// `diagnostic-surface` R1 `hint_field`: a non-empty one-line corrective
/// text attached to a `FindingCode`. Construction goes through
/// [`Hint::new`]. The seeded entries in [`FindingCode::diagnostic_text`]
/// wrap each call in a `const { ... }` inline-const block, so an empty
/// literal is a compile-time error (the const-eval evaluates the
/// `assert!` and refuses to compile). Making empty hints structurally
/// impossible removes the "Backfilled with empty hint" footgun.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hint(&'static str);

impl Hint {
    /// `const fn` constructor: rejects empty input. The assertion is
    /// const-evaluated when called in a `const` context (including
    /// `const { ... }` inline blocks in match arms), so an empty seed
    /// fails the build. Outside a const context it panics at runtime.
    pub const fn new(s: &'static str) -> Self {
        assert!(
            !s.is_empty(),
            "diagnostic-surface R1 hint_present: hint must be non-empty"
        );
        Hint(s)
    }

    pub const fn as_str(&self) -> &'static str {
        self.0
    }
}

/// `diagnostic-surface` R1 `example_field`: a non-empty short example
/// showing a minimal correct (or correct-and-incorrect) form of the
/// flagged construct. Same non-empty invariant as [`Hint`], enforced the
/// same way via `const { ... }` inline-const blocks at the seed sites.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Example(&'static str);

impl Example {
    /// `const fn` constructor: rejects empty input. See [`Hint::new`].
    pub const fn new(s: &'static str) -> Self {
        assert!(
            !s.is_empty(),
            "diagnostic-surface R1 example_present: example must be non-empty"
        );
        Example(s)
    }

    pub const fn as_str(&self) -> &'static str {
        self.0
    }
}

/// `diagnostic-surface` R1 + R7 quality-gate state for a `FindingCode`.
///
/// `Backfilled` is the post-gate state — it carries both a non-empty
/// [`Hint`] and a non-empty [`Example`] by construction, so the meaningless
/// "backfilled with empty content" state is unrepresentable (ADT reflex,
/// per `docs/TYPE_SYSTEMS_REFLEXES.md` §1). `Pending` is the
/// migration-permitted state (R1 `hint_present` allows empty during
/// migration); R7 `exhaustive_variant_enumeration` gates any patch-surface
/// unfreeze on every variant having moved off `Pending`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticText {
    Backfilled { hint: Hint, example: Example },
    Pending,
}

impl DiagnosticText {
    /// True for `Backfilled` — used by the R7 burndown to count coverage.
    pub fn is_backfilled(&self) -> bool {
        matches!(self, DiagnosticText::Backfilled { .. })
    }
}

impl Default for FindingCode {
    fn default() -> Self {
        // Default to the §8.1 empty-string sentinel so `Result::default()`
        // continues to behave like the pre-M10 `code: String::new()` shape
        // (skipped at serialize time via `is_empty()`). Producers that emit
        // a finding always set a typed variant explicitly.
        FindingCode::Unknown(String::new())
    }
}

impl FindingCode {
    /// True when this is the §8.1 empty-string sentinel — used by the
    /// `skip_serializing_if` predicate so wire bytes match Go's `omitempty`.
    pub fn is_empty(&self) -> bool {
        matches!(self, FindingCode::Unknown(s) if s.is_empty())
    }
}

impl Display for FindingCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for FindingCode {
    /// Always succeeds — unknown wire strings round-trip through
    /// `Unknown(literal)`. §8.1 escape hatch.
    type Err = std::convert::Infallible;
    fn from_str(s: &str) -> std::result::Result<Self, Self::Err> {
        // Schema codes route to `SchemaCode::from_str` first.
        if s.starts_with("schema/") {
            if let Ok(c) = SchemaCode::from_str(s) {
                return Ok(FindingCode::Schema(c));
            }
            // Unknown schema/* prefix — preserve verbatim.
            return Ok(FindingCode::Unknown(s.to_string()));
        }
        Ok(match s {
            "duplicate-header-field" => FindingCode::DuplicateHeaderField,
            "missing-required-field" => FindingCode::MissingRequiredField,
            "missing-required-extension-field" => FindingCode::MissingRequiredExtensionField,
            "extension-key-not-lowercase" => FindingCode::ExtensionKeyNotLowercase,
            "unknown-extension-field" => FindingCode::UnknownExtensionField,
            "empty-block" => FindingCode::EmptyBlock,
            "invalid-boundary-direction" => FindingCode::InvalidBoundaryDirection,
            "duplicate-define" => FindingCode::DuplicateDefine,
            "weasel-word" => FindingCode::WeaselWord,
            "prose-line-too-wide" => FindingCode::ProseLineTooWide,
            "open-marker" => FindingCode::OpenMarker,
            "missing-rule" => FindingCode::MissingRule,
            "unresolved-placeholder" => FindingCode::UnresolvedPlaceholder,
            "rationale-key" => FindingCode::RationaleKey,
            "new-spec-missing-open-markers" => FindingCode::NewSpecMissingOpenMarkers,
            "missing-rule-status-chip" => FindingCode::MissingRuleStatusChip,
            "invalid-rule-status" => FindingCode::InvalidRuleStatus,
            "new-rule-has-anchors" => FindingCode::NewRuleHasAnchors,
            "implemented-rule-missing-anchor" => FindingCode::ImplementedRuleMissingAnchor,
            "undeclared-rule-anchor" => FindingCode::UndeclaredRuleAnchor,
            "new-spec-has-active-rule" => FindingCode::NewSpecHasActiveRule,
            "duplicate-symbol" => FindingCode::DuplicateSymbol,
            "define-uses-file-ref" => FindingCode::DefineUsesFileRef,
            "export-not-defined" => FindingCode::ExportNotDefined,
            "non-positive-rule-id" => FindingCode::NonPositiveRuleId,
            "duplicate-rule-id" => FindingCode::DuplicateRuleId,
            "duplicate-invariant-id" => FindingCode::DuplicateInvariantId,
            "non-sequential-invariant-id" => FindingCode::NonSequentialInvariantId,
            "invalid-invariant-status" => FindingCode::InvalidInvariantStatus,
            "unresolved-invariant-placeholder" => FindingCode::UnresolvedInvariantPlaceholder,
            "extends-self-reference" => FindingCode::ExtendsSelfReference,
            "extends-duplicates-depends" => FindingCode::ExtendsDuplicatesDepends,
            "reserved-key-bad-suffix" => FindingCode::ReservedKeyBadSuffix,
            "duplicate-reserved-key" => FindingCode::DuplicateReservedKey,
            "success-criterion-not-falsifiable" => FindingCode::SuccessCriterionNotFalsifiable,
            "conditional-given-suggest-when" => FindingCode::ConditionalGivenSuggestWhen,
            "must-with-style-language" => FindingCode::MustWithStyleLanguage,
            "graduation-ready" => FindingCode::GraduationReady,
            "empty-cite" => FindingCode::EmptyCite,
            "self-cite" => FindingCode::SelfCite,
            "duplicate-cite" => FindingCode::DuplicateCite,
            "unnamed-cite" => FindingCode::UnnamedCite,
            "spec-file-not-allowed" => FindingCode::SpecFileNotAllowed,
            "file-io" => FindingCode::FileIo,
            "non-ascii-content" => FindingCode::NonAsciiContent,
            "cite/invariant-needs-name" => FindingCode::CiteInvariantNeedsName,
            "cite-unknown-target" => FindingCode::CiteUnknownTarget,
            "cite-missing-lock" => FindingCode::CiteMissingLock,
            "cite-unknown-prefix" => FindingCode::CiteUnknownPrefix,
            "cite-stale-pin" => FindingCode::CiteStalePin,
            "cite-needs-reack" => FindingCode::CiteNeedsReack,
            "cite-dangling-pin" => FindingCode::CiteDanglingPin,
            "undeclared-import" => FindingCode::UndeclaredImport,
            "extends-unknown-spec" => FindingCode::ExtendsUnknownSpec,
            "unresolved-spec-ref" => FindingCode::UnresolvedSpecRef,
            "unresolved-spec-constraint" => FindingCode::UnresolvedSpecConstraint,
            "spec-constraint-version-mismatch" => FindingCode::SpecConstraintVersionMismatch,
            "unresolved-reference" => FindingCode::UnresolvedReference,
            "target-conflict" => FindingCode::TargetConflict,
            "ref-target-overlap" => FindingCode::RefTargetOverlap,
            "define-shadows-import" => FindingCode::DefineShadowsImport,
            "file-ref-path-missing" => FindingCode::FileRefPathMissing,
            "file-ref-method-not-found" => FindingCode::FileRefMethodNotFound,
            "file-ref-io-error" => FindingCode::FileRefIoError,
            "cycle-detected" => FindingCode::CycleDetected,
            "duplicate-spec-id" => FindingCode::DuplicateSpecId,
            "edge-type-undeclared" => FindingCode::EdgeTypeUndeclared,
            "component-type-undeclared" => FindingCode::ComponentTypeUndeclared,
            "composes/unresolved" => FindingCode::ComposesUnresolved,
            "composes/self-reference" => FindingCode::ComposesSelfReference,
            "composes/cycle" => FindingCode::ComposesCycle,
            "edge-unproven" => FindingCode::EdgeUnproven,
            "edge-proof-path-missing" => FindingCode::EdgeProofPathMissing,
            "edge-proof-method-not-found" => FindingCode::EdgeProofMethodNotFound,
            "edge-debt/unknown-type" => FindingCode::EdgeDebtUnknownType,
            "edge-debt/needs-reason" => FindingCode::EdgeDebtNeedsReason,
            "uses/unknown-kind" => FindingCode::UsesUnknownKind,
            "uses/reserved-prefix-collision" => FindingCode::UsesReservedPrefixCollision,
            "uses/name-collision" => FindingCode::UsesNameCollision,
            "ref/binding-outside-uses" => FindingCode::BindingOutsideUses,
            "import/unresolved-component" => FindingCode::UnresolvedCrossLayerImport,
            "edge/duplicate-id" => FindingCode::DuplicateEdgeId,
            "component/duplicate-name" => FindingCode::DuplicateComponentName,
            "connects/self-reference" => FindingCode::ConnectsSelfReference,
            "march/spec-id-mismatch" => FindingCode::MarchSpecIdMismatch,
            "duplicate-export" => FindingCode::DuplicateExport,
            "lang-extension-mismatch" => FindingCode::LangExtensionMismatch,
            "constitution/tiers-required" => FindingCode::TierCountZero,
            "constitution/tier-syntax-invalid" => FindingCode::TierSyntaxInvalid,
            "constitution/tiers-monotonic" => FindingCode::TierNotMonotonic,
            "constitution/rstar-not-final" => FindingCode::RStarNotInFinalTier,
            "roots/trailing-slash" => FindingCode::RootsTrailingSlash,
            "enforces/target-valid" => FindingCode::EnforcesTargetValid,
            "enforces/waive-reason-required" => FindingCode::EnforcesWaiveReasonRequired,
            "enforces/compliance-valid" => FindingCode::ComplianceUnknownRule,
            "compliance/constitution-missing" => FindingCode::ComplianceConstitutionMissing,
            "compliance/tier-missing" => FindingCode::ComplianceTierMissing,
            "roots/overlap" => FindingCode::RootsOverlap,
            "enforces/unknown-constitution" => FindingCode::EnforcesUnknownConstitution,
            "enforces/compliance-severity" => FindingCode::ComplianceViolation,
            "enforces/coverage-gap" => FindingCode::CoverageGap,
            "enforces/structural-constraint" => FindingCode::StructuralConstraintViolation,
            other => FindingCode::Unknown(other.to_string()),
        })
    }
}

impl Serialize for FindingCode {
    fn serialize<S>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(self.as_str())
    }
}

// ── FindingScope (M10 / synthesis-notes.md §1.3 + §2 Move 4) ───────────────
//
// Internal-only structural projection of the mutually-exclusive
// `Result.{file, spec_id}` empty-string sentinel pair. Per-file findings have
// `File(path)`; linker findings have `Spec(id)`. Today this view is computed
// on demand from `Result` (see `Result::scope`); the `(file, spec_id)` pair
// remains the storage shape because:
//
//   * The serde `#[serde(skip_serializing_if = "...is_empty")]` discipline
//     on each field directly yields Go's `omitempty` wire shape (R13 byte
//     parity). Migrating to a tagged enum would force a `tag = "kind"` shape
//     into the JSON — a wire-shape change.
//   * The CLI runner at `rust/cli/src/lint.rs` strips both fields from the
//     wire output entirely (`jsonResult` only emits `severity`, `message`,
//     `line`, `spec`); the storage shape is producer-internal and not
//     observable on the wire. Migrating it to a typed enum buys nothing on
//     the parity axis but costs migration churn.
//
// The view-only `FindingScope` projection therefore lives here as a typed
// projection downstream code may opt into; storage stays put. **§1.3 is
// satisfied by exposing the typed projection AND keeping the wire shape
// frozen**; the conservative-approach flag in the M10 task spec.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindingScope {
    File(std::path::PathBuf),
    Spec(SpecId),
}

impl FindingScope {
    /// Returns the path of a per-file scope, or `None` for a spec scope.
    pub fn file(&self) -> Option<&std::path::Path> {
        match self {
            FindingScope::File(p) => Some(p),
            FindingScope::Spec(_) => None,
        }
    }

    /// Returns the spec ID of a spec scope, or `None` for a per-file scope.
    pub fn spec_id(&self) -> Option<&SpecId> {
        match self {
            FindingScope::Spec(id) => Some(id),
            FindingScope::File(_) => None,
        }
    }
}

// ── Serialize derive policy (M4 / synthesis-notes.md §1.7) ──────────────────
//
// `Result` and `LinkError` derive `Serialize` so downstream consumers (CLI
// `lint.rs` runner today, M19 TextRow trait pair tomorrow) can call
// `serde_json::to_value` instead of hand-shaping JSON.
//
// JSON shape choices, opinionated and documented:
//
//   * **`Result`** mirrors Go's `cli/lint.go:32-37` `jsonResult` struct, which
//     is the established wire shape for `mast lint check --format json`:
//
//         { "severity": "warning", "message": "...", "line": 12,
//           "spec": "custom-headers" }
//
//     - `severity` is the `Severity` enum (lowercase variant string —
//       schema-side derive).
//     - `code` is renamed to camelCase only by convention; Go does not emit
//       this field today, but adding it forward-compatibly is acceptable
//       per §1.7 ("the producer-side derive may include fields Go's wire
//       shape currently lacks; consumers strip them at the boundary").
//     - `pos` is flattened so the JSON object surfaces a top-level `line`
//       integer, matching Go. `col` is also surfaced (Go only emits `line`,
//       but the camelCase Pos struct is already serialized in M3 — adding
//       `col` here is forward-compatible and trivially droppable).
//     - `file` is renamed to `file` and emitted with `skip_serializing_if =
//       "String::is_empty"` to match Go's `omitempty` discipline (Go's struct
//       does not have this field, but per §1.7 producer-side derive may
//       carry it; CLI consumer strips it before emitting).
//     - `spec_id` is renamed to `spec` (the Go JSON key) with
//       `skip_serializing_if = "String::is_empty"` matching `omitempty`.
//
//   * **`LinkError`** has no Go JSON counterpart (it is internal-only;
//     `Check()` projects it into `Result` before any output stage). The
//     derive is therefore convenience-only for tooling and tests; field
//     names use camelCase via a struct-level rename for stylistic
//     consistency with the rest of the rust workspace.
//
// **No JSON output of any existing subcommand changes in M4** — this
// milestone is purely additive. The CLI continues to use the hand-rolled
// `serde_json::json!({...})` block at `rust/cli/src/lint.rs:182-211`. The
// derive only opens the door for M19's `TextRow + Serialize` trait pair.

/// `diagnostic-surface` R1: typed auto-fix payload. `range` is the source
/// extent the fix replaces; `replacement` is the new text. Both
/// `mast lint fix` and the LSP code-action handler consume this verbatim
/// per R8 `shared_apply`.
///
/// **v2 amendment:** `range` now carries a [`Range`] (re-exported from
/// `mast_lang_ast`) — the single positional-extent vocabulary in the
/// workspace per `diagnostic-surface` R1 `range_type` and
/// `invariant.single_positional_vocabulary`. The v1 `Span { line, col, len }`
/// newtype was retired in lockstep with the v2 spec amendment because it
/// conflated point (a position) with extent (a range over positions) and
/// duplicated the shape `lang-ast` already owned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Fix {
    pub range: Range,
    pub replacement: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Result {
    pub severity: Severity,
    /// **M10:** typed `FindingCode` enum (was `String`). Wire shape unchanged
    /// — `Serialize` forwards to the wire string via `Display`, and the
    /// `is_empty` predicate honors the same `omitempty`-style skip on the
    /// §8.1 `Unknown(String::new())` default sentinel.
    #[serde(skip_serializing_if = "FindingCode::is_empty")]
    pub code: FindingCode,
    pub message: String,
    pub pos: Pos,
    /// Absolute path of the source .mspec file (set on per-file findings; empty for linker results).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file: String,
    /// Spec ID of the erroring spec (set on linker findings; empty for per-file results).
    /// SpecId wraps a String permissively (§8.1) — JSON-serializes as a bare string.
    #[serde(rename = "spec", skip_serializing_if = "SpecId::is_empty")]
    pub spec_id: SpecId,
    /// `diagnostic-surface` R1 `hint_present`: short corrective text. Opt-in
    /// per emit site during migration; the R7 `quality_gate` requires every
    /// `FindingCode` variant to populate this before the patch-surface freeze
    /// can lift.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// `diagnostic-surface` R1 `example_present`: a minimal correct (and
    /// optionally incorrect) form of the flagged construct.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub example: Option<String>,
    /// `diagnostic-surface` R1 v2: precise source extent for editors and
    /// structured consumers, typed as a [`Range`]. Falls back to `pos`
    /// when absent. Emit helpers populate this as `Range::point(pos)` so
    /// every finding carries a span (zero-extent today; validators that
    /// learn token-extent info upgrade incrementally as the AST grows
    /// `Range` fields per R1 `range_threading`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub span: Option<Range>,
    /// `diagnostic-surface` R1 `related_default_empty` (v2): supporting
    /// extents (e.g. the `Depends on` line a missing dep refers to).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<Range>,
    /// `diagnostic-surface` R1 `fix_default_none`: opt-in auto-fix payload
    /// consumed by R8 `auto_fixer_surface` and LSP code actions.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<Fix>,
}

impl Result {
    /// Returns the typed `FindingScope` projection of `(file, spec_id)`.
    /// Per-file findings yield `Some(File(path))`; linker findings yield
    /// `Some(Spec(id))`; a result with neither set yields `None` (the
    /// pre-M10 `Default::default()` sentinel; not produced by any current
    /// emit site).
    pub fn scope(&self) -> Option<FindingScope> {
        if !self.file.is_empty() {
            Some(FindingScope::File(std::path::PathBuf::from(&self.file)))
        } else if !self.spec_id.is_empty() {
            Some(FindingScope::Spec(self.spec_id.clone()))
        } else {
            None
        }
    }
}

impl Default for Result {
    fn default() -> Self {
        Result {
            severity: Severity::Error,
            code: FindingCode::default(),
            message: String::new(),
            pos: Pos::default(),
            file: String::new(),
            spec_id: SpecId::default(),
            hint: None,
            example: None,
            span: None,
            related: Vec::new(),
            fix: None,
        }
    }
}

/// A normalized import entry from a Depends on block.
#[derive(Debug, Clone)]
pub struct ImportRequest {
    pub spec_id: SpecId,
    pub min_version: u32,
}

/// A placeholder reference resolved to a concrete Define entry.
#[derive(Debug, Clone)]
pub struct ResolvedSymbol {
    pub origin: SpecId,
    pub entry: DefineEntry,
}

// ── Spec<S> typestate (M23 / synthesis-notes.md §6.3 T3) ───────────────────
//
// **§6.3 T3 closed:** the pre-M23 shape was `LinkedSpec { inner: UnlinkedSpec,
// resolved: HashMap<...> }` — composition where a typestate was wanted. M16
// papered over the boundary at the *read* side via `trait AsSpec`, but the
// shape itself still admitted "verifier accidentally runs on parsed-only
// data" as a structurally representable mistake (verifiers had to *trust*
// they were called only after linking). M23 shifts the invariant from
// trust to type: `Spec<Parsed>` and `Spec<Linked>` are distinct types at
// the call site, so a verifier that needs resolved data writes
// `&Spec<Linked>` and the compiler refuses parsed-only inputs.
//
// **Phase parameter `S`:** zero-sized marker (`Parsed` or `Linked`) carried
// by `PhantomData<S>`. The runtime field layout is identical across phases;
// only the type-level tag distinguishes them. The `resolved` field stays
// a runtime `Option<HashMap<...>>` (because it's serialized, cloned, and
// debug-printed across both phases), but ACCESS is gated by a method that
// only exists on `Spec<Linked>` (`impl Spec<Linked> { fn resolved(&self) }`)
// — the `Some(_)` invariant is enforced by `Spec::<Linked>::new_linked`,
// the only constructor that produces a `Spec<Linked>`.
//
// **Verifier signatures:** today's 8 verifiers (M12 `LINK_VERIFIERS`) all
// run post-link and consume `&SpecGraph` containing `HashMap<SpecId,
// Spec<Linked>>`. The few helpers that work on either phase (e.g. the
// L7-only `is_exported_spec` inside `resolve_spec`, which reads the
// spec's `exports` map and the underlying `SpecFile.exports_pos` Option
// directly off the struct) take `&Spec<Parsed>` directly. The link
// pipeline (`link_pure` / `link_pure_all` / `link_from_unlinked_pure`)
// is the type-level proof of "link happens once per spec": `link_pure`'s
// signature is `Vec<Spec<Parsed>> -> SpecGraph` (where `SpecGraph::specs`
// is `HashMap<SpecId, Spec<Linked>>`); the Wave B1.6 `link_pure_all`
// generalises to also accept `Vec<Arch<Parsed>>` and `Vec<Vocab<Parsed>>`
// for the L6/L5 registries.
//
// Wave B1.5/B1.6 history: the `AsSpec` trait (M16 carryover) and the
// outer `Spec<S>` enum that briefly existed in Wave B1.5 are both gone.
// Spec/Arch/Vocab are now three independent top-level structs each
// holding their per-kind AST as a direct field — no projection panic,
// no enum dispatch. See the "Spec<S> sum-of-products" section below
// for the migration path.

/// Phase marker: spec has been parsed and exports/imports collected, but
/// cross-spec resolution hasn't run. `Spec<Parsed>` has no `resolved()` method.
#[derive(Debug)]
pub struct Parsed;

/// Phase marker: spec has been resolved against a `SpecGraph` —
/// `resolved` carries the placeholder → symbol map. `Spec<Linked>`
/// gains a `resolved()` accessor.
#[derive(Debug)]
pub struct Linked;

// ── Spec<S> sum-of-products (Wave B1.5 / `corpus-graph-unification` R22) ────
//
// Phase 3 Wave B1 (M-prior) embedded an `ast: Ast` field on a flat product
// `Spec<S>` so the spec graph could hold `.march` and `.mtypes` parse
// outputs alongside `.mspec` ones. The flat shape made `as_mspec()` a
// panicking projection and forced every L7-only verifier to either call
// `as_mspec()` (panics) or pattern-match `match &spec.ast { Ast::Mspec(sf)
// => …, _ => continue }`. Both forms hid the kind requirement from the
// type system.
//
// **Wave B1.5** introduced an intermediate outer-enum step (`Spec<S> =
// Mspec(MspecSpec<S>) | March(MarchSpec<S>) | MarchTypes(MtypesSpec<S>)`).
// That replaced the panic projection with structural dispatch but still
// forced every L7-only function to either `match`-and-filter or take the
// outer enum at the cost of inner-AST destructuring.
//
// **Wave B1.6 closes the loop** by promoting the inner kind-typed structs
// to the top-level public types, deleting the outer enum, and splitting
// the linker graph into three per-kind registries. The reflex applied
// here is the standard "when a sum-type discriminates kinds with
// *different operations*, the kinds should be separate top-level types,
// not branches of an outer enum." After B1.6:
//
//   * `Spec<S>`  — L7 (`.mspec`) record. Carries the full L7 metadata
//     (`sf`, `exports`, `imports`, `extends_id`, `extends_min_version`,
//     `resolved`). The name is reclaimed: in all existing terminology
//     "the spec" means the L7 spec.
//   * `Arch<A>`  — L6 (`.march`) record. Carries the parsed `MarchFile`.
//     The phase marker `A` is structurally identical to `S` today but is
//     named distinctly so future L6-only phases (e.g. `Arch<Resolved>`
//     once Wave B2 lands cross-domain resolution) can diverge without
//     forcing every call site to be re-parameterized.
//   * `Vocab<V>` — L5 (`.mtypes`) record. Carries the parsed `MtypesFile`.
//     "Vocab" reflects the file's role: the project's edge-type
//     vocabulary.
//
// L7-only verifiers take `&Spec<S>` and the compiler refuses non-L7
// inputs at the call site. Cross-kind dispatch is now explicit (file
// loading, AST projection); the `as_mspec()` panic path is gone, and the
// outer-enum `let-else` filter sites disappear because each registry is
// already homogeneous.

/// L7 (`.mspec`) spec record. Carries the parsed `SpecFile` directly so
/// `Spec<S>.sf` is a `&SpecFile` field access — no panic projection.
/// Verifiers that operate on L7 data take `&Spec<S>` (or `&Spec<Linked>`
/// if they need `resolved()`).
#[derive(Debug)]
pub struct Spec<S = Parsed> {
    pub spec_id: SpecId,
    pub path: String,
    /// The parsed `.mspec` AST. Direct field access — no projection panic.
    pub sf: SpecFile,
    pub exports: HashMap<String, DefineEntry>,
    pub imports: Vec<ImportRequest>,
    pub extends_id: SpecId,
    pub extends_min_version: u32,
    /// Only `Some(_)` when `S = Linked`. Access via
    /// `impl Spec<Linked>::resolved`.
    pub resolved: Option<HashMap<String, ResolvedSymbol>>,
    _phase: PhantomData<S>,
}

/// L6 (`.march`) spec record. Carries the parsed `MarchFile` directly.
/// `.march` files have no L7 metadata (`imports`/`extends`/`exports`
/// are L7-only) in v1; cross-layer reference resolution lands in Wave B2.
///
/// The phase parameter `A` is structurally identical to `S` on `Spec<S>`
/// today but is named distinctly so future L6-only phases (e.g.
/// `Arch<Resolved>` once Wave B2 lands cross-domain resolution) can
/// diverge without forcing every call site to be re-parameterized.
#[derive(Debug)]
pub struct Arch<A = Parsed> {
    pub spec_id: SpecId,
    pub path: String,
    /// The parsed `.march` AST. Direct field access.
    pub mf: MarchFile,
    _phase: PhantomData<A>,
}

/// L5 (`.mtypes`) spec record — the project's edge-type vocabulary.
/// Carries the parsed `MtypesFile` directly. Per `lang-march` R9
/// `one_per_project` there is at most one `.mtypes` file per project.
///
/// The phase parameter `V` is structurally identical to `S` / `A` today
/// but named distinctly so the per-kind phase markers can diverge later.
#[derive(Debug)]
pub struct Vocab<V = Parsed> {
    pub spec_id: SpecId,
    pub path: String,
    /// The parsed `.mtypes` AST. Direct field access.
    pub mf: MtypesFile,
    _phase: PhantomData<V>,
}

impl<S> Spec<S> {
    /// Returns the `FileKind` discriminant — always `FileKind::Mspec` for
    /// a `Spec<S>` since the kind requirement is now structural.
    pub fn kind(&self) -> FileKind {
        FileKind::Mspec
    }
}

impl<A> Arch<A> {
    /// Returns the `FileKind` discriminant — always `FileKind::March`.
    pub fn kind(&self) -> FileKind {
        FileKind::March
    }
}

impl<V> Vocab<V> {
    /// Returns the `FileKind` discriminant — always `FileKind::MarchTypes`.
    pub fn kind(&self) -> FileKind {
        FileKind::MarchTypes
    }
}

impl Spec<Parsed> {
    /// Construct a freshly-parsed `Spec<Parsed>`. The `resolved` field is
    /// `None` — it can only be populated through `into_linked` (which
    /// produces a `Spec<Linked>`).
    pub fn new_parsed(
        spec_id: SpecId,
        path: String,
        sf: SpecFile,
        exports: HashMap<String, DefineEntry>,
        imports: Vec<ImportRequest>,
        extends_id: SpecId,
        extends_min_version: u32,
    ) -> Self {
        Spec {
            spec_id,
            path,
            sf,
            exports,
            imports,
            extends_id,
            extends_min_version,
            resolved: None,
            _phase: PhantomData,
        }
    }

    /// Promote a `Spec<Parsed>` to `Spec<Linked>` by attaching a resolution
    /// map. The only constructor for `Spec<Linked>` — verifiers see this
    /// as the type-level proof that "link happens once per spec."
    pub fn into_linked(self, resolved: HashMap<String, ResolvedSymbol>) -> Spec<Linked> {
        Spec {
            spec_id: self.spec_id,
            path: self.path,
            sf: self.sf,
            exports: self.exports,
            imports: self.imports,
            extends_id: self.extends_id,
            extends_min_version: self.extends_min_version,
            resolved: Some(resolved),
            _phase: PhantomData,
        }
    }
}

impl Spec<Linked> {
    /// Access the placeholder → symbol resolution map. Only callable on
    /// `Spec<Linked>`; the `Option` is unwrapped because the linked
    /// variant is constructed exclusively via
    /// [`Spec::<Parsed>::into_linked`], which always populates `Some(_)`.
    pub fn resolved(&self) -> &HashMap<String, ResolvedSymbol> {
        self.resolved
            .as_ref()
            .expect("Spec<Linked> invariant: resolved is Some (guarded by into_linked)")
    }
}

impl<A> Arch<A> {
    pub fn new(spec_id: SpecId, path: String, mf: MarchFile) -> Self {
        Arch {
            spec_id,
            path,
            mf,
            _phase: PhantomData,
        }
    }
}

impl Arch<Parsed> {
    /// Phase transition is a no-op for `.march` specs in v1 (no resolution
    /// data is attached). The marker swap is zero-cost.
    pub fn into_linked(self) -> Arch<Linked> {
        Arch {
            spec_id: self.spec_id,
            path: self.path,
            mf: self.mf,
            _phase: PhantomData,
        }
    }
}

impl<V> Vocab<V> {
    pub fn new(spec_id: SpecId, path: String, mf: MtypesFile) -> Self {
        Vocab {
            spec_id,
            path,
            mf,
            _phase: PhantomData,
        }
    }
}

impl Vocab<Parsed> {
    /// Phase transition is a no-op for `.mtypes` specs in v1. The marker
    /// swap is zero-cost.
    pub fn into_linked(self) -> Vocab<Linked> {
        Vocab {
            spec_id: self.spec_id,
            path: self.path,
            mf: self.mf,
            _phase: PhantomData,
        }
    }
}

// ── CrossLayerLink (lang-march R19 `cross_layer_link_emission`) ─────────────
//
// Per `lang-march` R19 `cross_layer_link_emission` and the
// `corpus-graph-unification` R7 cross-layer-edge invariant, resolved
// cross-layer / cross-domain references are NOT primary edges in the
// corpus's edges Vec (those are intra-layer per
// `corpus-graph-unification` `invariant.intra_layer_edges_only`). They
// live in a separate collection — the `CrossLayerLink` Vec — which
// Wave B3 (R13 L6 store ingest) projects into the corpus's
// `CrossLayerLink` Vec (which itself lives in `internal/graph-core/`).
//
// The type lives in `lint` (the resolver crate) because `mast-lint`
// cannot import `mast-internal-graph-core` per R12 / build-topology.
// Wave B3 reads `graph.cross_layer_links` and projects it into the
// corpus's `internal/graph-core/`-owned `CrossLayerLink` Vec at the
// L6-store-ingestion seam.

/// A resolved cross-layer or cross-domain reference. Emitted by the
/// resolver when an `attached_to:` header value or a placeholder
/// resolves to a foreign-layer entity through a `uses` statement
/// (per R19 `cross_layer_link_emission`), OR when a `.march`
/// Component's `expose:` value names a cross-domain target.
///
/// Each link carries enough information for Wave B3 (store ingest per
/// R13) to project it into the corpus's `CrossLayerLink` Vec without
/// further inspection of the AST.
#[derive(Debug, Clone)]
pub struct CrossLayerLink {
    /// The spec that owns the placeholder (L7 importing or L6
    /// cross-domain). For `.mspec` placeholders this is the spec ID of
    /// the importing `.mspec` file; for `.march` cross-domain
    /// `expose:` strings this is the domain ID of the importing
    /// `.march` file.
    pub importing_spec_id: SpecId,
    /// The alias used at the surface (`$arch`, `$billing`, etc.) —
    /// without the leading `$`.
    pub alias: String,
    /// The dotted path after the alias (`["UserService", "list_users"]`
    /// for `{arch.UserService.list_users}`). Empty for bare alias
    /// references.
    pub dotted_path: Vec<String>,
    /// The resolved target — concrete shape via [`CrossLayerTargetKind`].
    pub target_kind: CrossLayerTargetKind,
    /// Source position of the placeholder in the importing file's rule
    /// text, invariants, or `expose:` value.
    pub pos: Pos,
}

/// Concrete target of a [`CrossLayerLink`]. Variants align with the
/// resolvable entities in `.march` (Component, Connection, Domain) and
/// `.mtypes` (EdgeType) files.
#[derive(Debug, Clone)]
pub enum CrossLayerTargetKind {
    /// Component in a `.march` file. `(domain_id, component_name)`.
    Component(SpecId, String),
    /// Connection (edge declaration) in a `.march` file.
    /// `(domain_id, edge_id)`.
    Connection(SpecId, String),
    /// Domain entity itself (the `.march` file's `spec:` header value).
    Domain(SpecId),
    /// EdgeType in a `.mtypes` file. `(vocab_id, edge_type_name)`.
    EdgeType(SpecId, String),
}

/// Output of the linker. Check `errors.is_empty()` for success.
///
/// **Per-kind registries (Wave B1.6).** Each file kind has its own
/// homogeneous map — no outer-enum dispatch needed. L7-only verifiers
/// iterate `graph.specs`; L6-only Wave-B2 consumers will iterate
/// `graph.archs`; L5-only consumers iterate `graph.vocabs`. Cross-kind
/// existence checks ("is this id known at all?") spell out the union
/// explicitly via `contains_key` over the three maps.
///
/// `order` carries the topological iteration order for **L7 only**.
/// `.march` and `.mtypes` files do not participate in L7's `Depends on` /
/// `extends` dep graph in v1; Wave B2's cross-domain ordering is a
/// separate concern.
///
/// `cross_layer_links` (Wave B2): resolved cross-layer / cross-domain
/// references per R19 `cross_layer_link_emission`. These are NOT
/// primary edges (per `corpus-graph-unification` R7); Wave B3 (R13 L6
/// store ingest) projects this Vec into the corpus's `CrossLayerLink`
/// Vec which lives in `internal/graph-core/`.
#[derive(Debug)]
pub struct SpecGraph {
    /// L7 records, keyed by `.mspec` spec id.
    pub specs: HashMap<SpecId, Spec<Linked>>,
    /// L6 records, keyed by the `.march` file's `spec:` (domain) id.
    pub archs: HashMap<SpecId, Arch<Linked>>,
    /// L5 records, keyed by the `.mtypes` file's `spec:` (vocabulary) id.
    pub vocabs: HashMap<SpecId, Vocab<Linked>>,
    /// Topological order over L7 deps (specs only).
    pub order: Vec<SpecId>,
    /// Resolved cross-layer / cross-domain references. Populated by the
    /// resolve phase per R19 `cross_layer_link_emission`. Wave B3
    /// projects this into the corpus.
    pub cross_layer_links: Vec<CrossLayerLink>,
    pub errors: Vec<LinkError>,
}

/// An error attributed to a specific spec. `line` is 1-based; 0 means
/// unknown (graph-level findings like cycle detection or duplicate spec IDs).
///
/// **M10:** added `code: FindingCode` so suppression and downstream filters
/// can match on the typed kind instead of substring-of-message. Wire-shape
/// neutral: `LinkError` has no Go JSON counterpart (it is internal-only;
/// `Check()` projects it into `Result` before emitting). The `code` field
/// rides through the `Result` projection's `code: FindingCode` field.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkError {
    pub spec_id: SpecId,
    pub line: usize,
    pub severity: Severity,
    pub code: FindingCode,
    pub message: String,
    /// `diagnostic-surface` R1 (v2): source extent for the linker finding.
    /// Zero (`Range::default()`) means no extent is available — verifiers
    /// progressively backfill this from AST nodes as token ranges land in
    /// the parser. The `skip_serializing_if = "Range::is_zero"` predicate
    /// preserves byte-identical JSON for callers that haven't migrated.
    #[serde(default, skip_serializing_if = "Range::is_zero")]
    pub range: Range,
    /// `diagnostic-surface` R1 `hint_present` for linker findings: short
    /// corrective text carrying finding-specific dynamic content (real spec
    /// IDs, the declared edge-type vocabulary, exact remedial commands) that
    /// the static [`FindingCode`] `DiagnosticText` registry cannot express.
    /// `check()` projects this into `Result.hint`. `None` (the default)
    /// keeps wire bytes unchanged for emit sites that have not opted in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

impl Default for LinkError {
    fn default() -> Self {
        // `Severity` is not `Default` — pick `Error` as the conservative
        // sentinel; in-crate producers always set this field explicitly
        // and the `..LinkError::default()` shorthand is the only consumer.
        LinkError {
            spec_id: SpecId::default(),
            line: 0,
            severity: Severity::Error,
            code: FindingCode::default(),
            message: String::new(),
            range: Range::default(),
            hint: None,
        }
    }
}

impl std::fmt::Display for LinkError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.spec_id.is_empty() {
            write!(f, "{}", self.message)
        } else {
            write!(f, "spec {}: {}", self.spec_id, self.message)
        }
    }
}

impl std::error::Error for LinkError {}
