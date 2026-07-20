#![forbid(unsafe_code)]

//! Narrow-waist read resolvers for lint + canonical formatting (Card 1.1).
//!
//! Three read-only operations route the CLI's lint/format surface through the
//! GraphQL facade instead of importing `mast_lint` / `mast_lang_format`
//! directly (the narrow-waist violation Wave 2 repoints):
//!
//! * [`QueryRootLintFormat::lint_check`] wraps [`mast_lint::check`] (per-file
//!   lint + cross-spec linker) and projects each [`mast_lint::Result`] into a
//!   typed [`LintFinding`].
//! * [`QueryRootLintFormat::format`] wraps `mast_lang_format::format_spec` for a
//!   single spec, returning canonical formatted text.
//! * [`QueryRootLintFormat::format_rule`] wraps `mast_lang_format::format_rule`
//!   for a single `Rule R<n>` block.
//!
//! ## CQRS fence
//!
//! These are READ-ONLY queries — they live on the `QueryRoot` (read) side, NOT
//! `MutationRoot`. The crate gains `mast-lint` only; it does NOT gain any
//! `mast-manager*` dep (the `schema_read_has_no_manager_deps` archtest stays
//! green).
//!
//! ## Perf (no double corpus load)
//!
//! * `lint_check` defaults the project root to the already-built
//!   [`mast_store::Corpus::root`] when the caller omits it, so the resolver
//!   never re-derives the root or rebuilds the corpus. (`mast_lint::check`
//!   re-parses `.mspec` files for findings — that is intrinsic to linting and
//!   is the same disk read the CLI already performs; the resolver adds no
//!   *additional* corpus build.)
//! * `format` / `format_rule` reach the live `Spec<Linked>` AST through the
//!   already-injected [`crate::GraduateContext`] (the linked-spec map built
//!   once by the executor). They never read disk. The AST is hidden behind the
//!   inspect-owned `format_spec_by_id` / `format_rule_by_id` helpers so the
//!   schema never names a `mast-lint-export` / `mast-lang-ast` type
//!   (`build-topology`).

use std::sync::Arc;

use async_graphql::{Context, Enum, Object, SimpleObject};
use mast_store::Corpus;

/// Severity of a single lint finding, schema-local ADT.
///
/// Intentionally NOT imported from `mast_lint_schema::Severity` — the schema
/// is the published wire contract and must not invert the dep edge (lint
/// consumes schema, not vice-versa). Mapped from `mast_lint::Severity` at the
/// projection boundary in [`LintFinding::from_result`].
#[derive(Enum, Copy, Clone, Eq, PartialEq, Debug)]
pub enum LintSeverity {
    /// A blocking finding.
    Error,
    /// An advisory finding.
    Warning,
    /// An informational finding.
    Info,
}

impl From<mast_lint::Severity> for LintSeverity {
    fn from(s: mast_lint::Severity) -> Self {
        match s {
            mast_lint::Severity::Error => LintSeverity::Error,
            mast_lint::Severity::Warning => LintSeverity::Warning,
            mast_lint::Severity::Info => LintSeverity::Info,
        }
    }
}

/// Which of the three spec layers a `formatText` payload is (Card 1.1b),
/// schema-local ADT.
///
/// Mirrors the inspect-owned `mast_inspect::FormatKind` 1:1 but is declared
/// here so the published wire contract owns the GraphQL enum and the schema
/// never names a `mast-lang-ast` type (`build-topology`: schema-read reaches
/// the lang layer only through inspect). Mapped to `mast_inspect::FormatKind`
/// at the resolver boundary in [`QueryRootLintFormat::format_text`].
#[derive(Enum, Copy, Clone, Eq, PartialEq, Debug)]
pub enum FileKindGql {
    /// `.mspec` — L7 specifications.
    Mspec,
    /// `.march` — L6 architecture.
    March,
    /// `.mtypes` — project-global edge-type vocabulary.
    Mtypes,
}

impl From<FileKindGql> for mast_inspect::FormatKind {
    fn from(k: FileKindGql) -> Self {
        match k {
            FileKindGql::Mspec => mast_inspect::FormatKind::Mspec,
            FileKindGql::March => mast_inspect::FormatKind::March,
            FileKindGql::Mtypes => mast_inspect::FormatKind::Mtypes,
        }
    }
}

/// Source extent of a finding, projected from `mast_lint::Result::span`
/// (Card 1.1b). `startLine` / `startCol` mirror the finding's `pos`; `endLine`
/// / `endCol` carry the closing position of the span when the validator
/// supplied a real token extent. A point finding (zero-extent `Range::point`)
/// reports `end == start`. All four coordinates are 1-based (0 when the source
/// `pos` is not applicable).
///
/// Kept as a sub-object (rather than four flat fields on [`LintFinding`]) so a
/// projection can distinguish "no span recorded" (the field is `null`) from "a
/// zero-extent point span" (`start == end`), matching the `Option<Range>`
/// shape of the source `Result`.
#[derive(SimpleObject, Clone, Debug)]
pub struct LintRange {
    /// 1-based start line.
    pub start_line: i32,
    /// 1-based start column.
    pub start_col: i32,
    /// 1-based end line.
    pub end_line: i32,
    /// 1-based end column.
    pub end_col: i32,
}

/// A single per-file or linker finding projected from [`mast_lint::Result`].
///
/// `file` is set for per-file findings; `spec` for linker findings — the two
/// are mutually exclusive on the source `Result` (`lint-per-file` `result_type`).
/// `line` / `col` are 1-based source coordinates (0 when not applicable).
///
/// **Card 1.1b — output-lossless projection.** `hint`, `example`, and `range`
/// carry the remaining `mast_lint::Result` fields the CLI `lint check` renderer
/// emits (`diagnostic-surface` R1): the `  hint:` line, the multi-line
/// `  example:` block, and the precise source extent. With these present a
/// caller can reconstruct the exact CLI rendering (code + message + hint +
/// example + location) with no loss.
#[derive(SimpleObject, Clone, Debug)]
pub struct LintFinding {
    /// Machine-readable finding code (the `FindingCode` wire string).
    pub code: String,
    /// Finding severity.
    pub severity: LintSeverity,
    /// Human-readable message.
    pub message: String,
    /// Absolute path of the source `.mspec` file (per-file findings; empty for
    /// linker findings).
    pub file: String,
    /// Spec ID of the erroring spec (linker findings; empty for per-file findings).
    pub spec: String,
    /// 1-based source line (0 when not applicable).
    pub line: i32,
    /// 1-based source column (0 when not applicable).
    pub col: i32,
    /// Short corrective text (`diagnostic-surface` R1 `hint_present`); `null`
    /// when the source finding carries no hint. The CLI renders this as the
    /// `  hint: <text>` line.
    pub hint: Option<String>,
    /// A minimal correct (and optionally incorrect) form of the flagged
    /// construct (`diagnostic-surface` R1 `example_present`); `null` when
    /// absent. Interior newlines are preserved verbatim — the CLI renders each
    /// line as a separate `  example: <line>` row.
    pub example: Option<String>,
    /// Precise source extent (`diagnostic-surface` R1 `range`); `null` when the
    /// source finding carries no span.
    pub range: Option<LintRange>,
}

impl LintFinding {
    fn from_result(r: &mast_lint::Result) -> Self {
        Self {
            code: r.code.to_string(),
            severity: r.severity.into(),
            message: r.message.clone(),
            file: r.file.clone(),
            spec: r.spec_id.as_str().to_string(),
            line: r.pos.line as i32,
            col: r.pos.col as i32,
            hint: r.hint.clone(),
            example: r.example.clone(),
            range: r.span.as_ref().map(|rng| LintRange {
                start_line: rng.start.line as i32,
                start_col: rng.start.col as i32,
                end_line: rng.end.line as i32,
                end_col: rng.end.col as i32,
            }),
        }
    }
}

/// Result of a `lintCheck` query: the full finding list plus pre-counted
/// error/warning totals so callers (the CLI summary line, CI gates) need not
/// re-scan the list to compute exit status.
#[derive(SimpleObject, Clone, Debug)]
pub struct LintCheckResult {
    /// Every per-file and linker finding, in `mast_lint::check` emit order.
    pub findings: Vec<LintFinding>,
    /// Count of `Error`-severity findings.
    pub error_count: i32,
    /// Count of `Warning`-severity findings.
    pub warning_count: i32,
}

impl LintCheckResult {
    fn from_results(results: &[mast_lint::Result]) -> Self {
        let findings: Vec<LintFinding> = results.iter().map(LintFinding::from_result).collect();
        let error_count = results
            .iter()
            .filter(|r| r.severity == mast_lint::Severity::Error)
            .count() as i32;
        let warning_count = results
            .iter()
            .filter(|r| r.severity == mast_lint::Severity::Warning)
            .count() as i32;
        Self {
            findings,
            error_count,
            warning_count,
        }
    }
}

/// Hand-written `QueryRoot` sub-object carrying the narrow-waist lint/format
/// read resolvers (Card 1.1). Hand-written rather than catalog-emitted because
/// none of the three is backed by a pure-`Corpus` catalog entry: `lintCheck`
/// re-runs the lint pipeline against disk, and `format` / `formatRule` reach
/// the live `Spec<Linked>` AST through the injected [`crate::GraduateContext`]
/// (the same documented thin-pass-through carve-out as `Query.graduate`).
#[derive(Default)]
pub struct QueryRootLintFormat;

fn corpus<'a>(ctx: &'a Context<'_>) -> &'a Arc<Corpus> {
    ctx.data_unchecked::<Arc<Corpus>>()
}

#[Object]
impl QueryRootLintFormat {
    /// Run the unified lint check (per-file validators + cross-spec linker)
    /// over the project and return every finding.
    ///
    /// `root` selects the project root; when omitted it defaults to the
    /// already-built corpus's root (`Corpus::root`) so the resolver never
    /// re-derives the root or rebuilds the corpus. `scope`, when present,
    /// restricts the per-file lint pass to those paths — the linker always
    /// runs on the full root regardless (`lint-check` `check_entry`).
    ///
    /// Routes through [`mast_lint::check`]; the returned findings preserve the
    /// validator/verifier emit order.
    async fn lint_check(
        &self,
        ctx: &Context<'_>,
        root: Option<String>,
        scope: Option<Vec<String>>,
    ) -> LintCheckResult {
        let corpus = corpus(ctx);
        let root_owned = root.unwrap_or_else(|| corpus.root().to_string());
        let results = mast_lint::check(&root_owned, scope.as_deref());
        LintCheckResult::from_results(&results)
    }

    /// Canonical formatted text of the spec identified by `specId`.
    ///
    /// Routes through `mast_inspect::format_spec_by_id`, which reads the live
    /// `Spec<Linked>` AST from the already-injected [`crate::GraduateContext`]
    /// (no disk reload) and re-formats it via `mast_lang_format`. Returns a
    /// field error when the context is unavailable on this transport, or when
    /// the spec id is unknown / not an `.mspec`.
    async fn format(&self, ctx: &Context<'_>, spec_id: String) -> async_graphql::Result<String> {
        let gctx = ctx.data::<crate::GraduateContext>().map_err(|_| {
            async_graphql::Error::new("format: linked-spec context not available on this transport")
        })?;
        mast_inspect::format_spec_by_id(&gctx.0, &spec_id).ok_or_else(|| {
            async_graphql::Error::new(format!("format: unknown or non-mspec spec {spec_id:?}"))
        })
    }

    /// Canonical formatted text of a single `Rule R<ruleId>` block of the spec
    /// identified by `specId`.
    ///
    /// Routes through `mast_inspect::format_rule_by_id` against the live AST in
    /// [`crate::GraduateContext`] (no disk reload). Returns a field error when
    /// the context is unavailable, the spec is unknown / not an `.mspec`, or no
    /// rule with the given id exists.
    async fn format_rule(
        &self,
        ctx: &Context<'_>,
        spec_id: String,
        rule_id: i32,
    ) -> async_graphql::Result<String> {
        if rule_id < 1 {
            return Err(async_graphql::Error::new(format!(
                "formatRule: invalid rule id {rule_id}: rule ids must be >= 1"
            )));
        }
        let gctx = ctx.data::<crate::GraduateContext>().map_err(|_| {
            async_graphql::Error::new(
                "formatRule: linked-spec context not available on this transport",
            )
        })?;
        mast_inspect::format_rule_by_id(&gctx.0, &spec_id, rule_id as u32).ok_or_else(|| {
            async_graphql::Error::new(format!(
                "formatRule: no rule R{rule_id} in spec {spec_id:?} (or unknown/non-mspec spec)"
            ))
        })
    }

    /// Canonical formatted text of arbitrary raw `text` of the given `kind`,
    /// reflowed to `width` columns (Card 1.1b — stateless narrow-waist
    /// `formatText`).
    ///
    /// Unlike [`Self::format`] / [`Self::format_rule`] (which serve `.mspec`
    /// corpus members out of the live AST), this resolver is **stateless**: it
    /// parses the supplied `text` from scratch, so it covers the CLI's `fmt` /
    /// `lint fmt` / `lint ci` paths that must format arbitrary on-disk paths,
    /// not-yet-persisted DRAFT ASTs, and all three file kinds (`.mspec`,
    /// `.march`, `.mtypes`) at a configurable width. No corpus lookup and no
    /// `GraduateContext` is required, and no filesystem read happens — the text
    /// rides in as an argument.
    ///
    /// `width` is the line-width budget (the `mast.toml` `line_width` the CLI
    /// applies). When omitted (or `0`) the formatter preserves existing line
    /// breaks (no reflow), mirroring the bare `mast_lang_format::format` entry.
    /// A negative width is a field error.
    ///
    /// Routes through `mast_inspect::format_text`, which mirrors the CLI's
    /// `AsciiBuffer::parse` -> `parse_str` -> `format_with_width` pipeline, so
    /// the output is byte-identical to what the CLI writes for the same input.
    /// Returns a field error when the text is non-ASCII or does not parse
    /// cleanly (the CLI refuses to format a file with parse errors).
    async fn format_text(
        &self,
        _ctx: &Context<'_>,
        text: String,
        kind: FileKindGql,
        width: Option<i32>,
    ) -> async_graphql::Result<String> {
        let width = width.unwrap_or(0);
        if width < 0 {
            return Err(async_graphql::Error::new(format!(
                "formatText: invalid width {width}: width must be >= 0 (0 means no reflow)"
            )));
        }
        mast_inspect::format_text(&text, kind.into(), width as usize)
            .map_err(|e| async_graphql::Error::new(format!("formatText: {e}")))
    }

    /// Canonical formatted text of a single `Rule R<ruleId>` block parsed from
    /// arbitrary raw `text` (Card F2 — stateless narrow-waist `formatRuleText`).
    ///
    /// Sibling of [`Self::format_rule`], which serves a corpus member out of the
    /// live `Spec<Linked>` AST in [`crate::GraduateContext`]. This resolver is
    /// **stateless**: it parses the supplied `text` from scratch, so it covers
    /// the CLI's `spec read <id> R<n>` path, which formats a single rule from
    /// already-formatted text rather than a corpus member. No corpus lookup and
    /// no `GraduateContext` is required, and no filesystem read happens — the
    /// text rides in as an argument.
    ///
    /// `kind` is accepted for symmetry with `formatText`; a single rule only
    /// exists in an `.mspec`, so `.march` / `.mtypes` text yields a field error
    /// (no such rule).
    ///
    /// Routes through `mast_inspect::format_rule_text`, which mirrors the CLI's
    /// `AsciiBuffer::parse` -> `parse_str` -> `format_rule` pipeline, so the
    /// output is byte-identical to what `mast_lang_format::format_rule` produces
    /// for the same parsed input. Returns a field error when the text is
    /// non-ASCII, does not parse cleanly, or carries no rule with the given id.
    async fn format_rule_text(
        &self,
        _ctx: &Context<'_>,
        text: String,
        rule_id: i32,
        kind: FileKindGql,
        width: Option<i32>,
    ) -> async_graphql::Result<String> {
        let _ = (kind, width);
        if rule_id < 1 {
            return Err(async_graphql::Error::new(format!(
                "formatRuleText: invalid rule id {rule_id}: rule ids must be >= 1"
            )));
        }
        mast_inspect::format_rule_text(&text, rule_id as u32)
            .map_err(|e| async_graphql::Error::new(format!("formatRuleText: {e}")))
    }

    /// Canonical formatted `.mspec` text of a JSON-serialized
    /// `mast_lang_ast::SpecFile` (Card F6 — stateless narrow-waist AST
    /// formatting).
    ///
    /// Unlike [`Self::format_text`] (which parses raw source text) this resolver
    /// deserializes a `SpecFile` AST that has NO source text — a synthesized
    /// DRAFT AST (the CLI's `context import` markdown-import draft). The caller
    /// serializes the `SpecFile` with `serde_json::to_string` and passes it as
    /// `spec`; the resolver deserializes it and re-formats. The returned bytes
    /// are byte-identical to the pre-routing direct
    /// `mast_lang_format::format_spec(&sf)` call (F6-pre proved the
    /// `Serialize`/`Deserialize` round-trip is format-stable).
    ///
    /// `format_spec` takes no width, so this resolver omits a `width` argument
    /// and always formats at the formatter's intrinsic layout.
    ///
    /// Routes through `mast_inspect::format_spec_ast`, so the schema never names
    /// a `mast-lang-format` / `mast-lang-ast` type (`build-topology`). Returns a
    /// field error mirroring the `formatText` error style when the JSON does not
    /// deserialize into a `SpecFile`.
    async fn format_spec_ast(
        &self,
        _ctx: &Context<'_>,
        spec: String,
    ) -> async_graphql::Result<String> {
        mast_inspect::format_spec_ast(&spec)
            .map_err(|e| async_graphql::Error::new(format!("formatSpecAst: {e}")))
    }

    /// Canonical formatted text of a single `Rule R<ruleId>` block of a
    /// JSON-serialized `mast_lang_ast::SpecFile` (Card F6 — sibling of
    /// [`Self::format_spec_ast`]).
    ///
    /// The caller serializes a one-rule `SpecFile` (`SpecFile { rules: vec![rule],
    /// .. }`) with `serde_json::to_string` and passes it as `spec`; the resolver
    /// deserializes it and routes through
    /// `mast_lang_format::format_rule(&Ast::Mspec(sf), RuleId::new(ruleId))`. The
    /// returned bytes are byte-identical to the pre-routing direct
    /// `mast_lang_format::format_rule` call (the bytes the CLI's `rule_to_text`
    /// produced).
    ///
    /// Routes through `mast_inspect::format_rule_ast`, so the schema never names
    /// a `mast-lang-format` / `mast-lang-ast` type (`build-topology`). Returns a
    /// field error when the JSON does not deserialize or when no rule with the
    /// given id exists.
    async fn format_rule_ast(
        &self,
        _ctx: &Context<'_>,
        spec: String,
        rule_id: i32,
    ) -> async_graphql::Result<String> {
        if rule_id < 1 {
            return Err(async_graphql::Error::new(format!(
                "formatRuleAst: invalid rule id {rule_id}: rule ids must be >= 1"
            )));
        }
        mast_inspect::format_rule_ast(&spec, rule_id as u32)
            .map_err(|e| async_graphql::Error::new(format!("formatRuleAst: {e}")))
    }
}
