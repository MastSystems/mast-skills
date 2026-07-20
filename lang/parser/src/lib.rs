#![forbid(unsafe_code)]
// M22: `Result<Parser<'a, Active>, Parser<'a, Bailed>>` is the typestate transition
// signature by design — both arms carry the full parser state (lexer, current
// token, accumulated errors, partial AST). Boxing the `Err` variant would
// trade structural clarity for a marginal heap allocation per bailout, which
// happens at most once per parse. The owning-self plumbing IS the point.
#![allow(clippy::result_large_err)]
use std::marker::PhantomData;

use mast_lang_ast::{
    AsciiBuffer, Ast, BlockKind, BoundaryEntry, CiteEntry, ComplianceAttr, ComplianceBlock,
    Component, ComponentKind, ComponentRef, ComponentTypeDecl, Constraint, DebtStatus, DebtType,
    DefineEntry, Dependency, Direction, EdgeDebt, EdgeDecl, EdgeProof, EdgeTypeDecl, ExportEntry,
    FileKind, HeaderField, Invariant, InvariantId, Lifecycle, MarchFile, MspecCert, MtypesFile,
    Normative, OpenMarker, Pos, Range, RefEntry, Rule, RuleId, RuleSegment, SpecFile, TierEntry,
    TierValue, TiersBlock, UsesEntry, UsesKind, UsesStatement, PARSE_ORDER,
};
use mast_lang_lexer::Lexer;
use mast_lang_token::{Token, Type};

// ── `lang-march` R3/R4: unified parser entry surface ───────────────────────
//
// `TokenStream` is the lexer-side cursor the unified parser drives. It is
// exposed as a public alias so `parse_tokens(tokens: &mut TokenStream, kind)`
// can be called by the layer-dispatch shim per `lang-march` R3
// (`calls_unified_entry`) without leaking the underlying `mast_lang_lexer::Lexer`
// import. Today the alias is `Lexer` verbatim; if the lexer ever grows a
// wrapper, only this one re-export changes.
pub type TokenStream = Lexer;

// Re-export the AST sum type and FileKind so downstream callers can
// pattern-match on the parse output without a second `use mast_lang_ast::*`
// line. `lang-march` R4 invariant `one_parser_entry` mandates that the
// parser exposes exactly one entry function; re-exporting `Ast` keeps the
// callsite shape uniform.
pub use mast_lang_ast::{Ast as ParseTree, FileKind as ParseFileKind};

const MAX_ERRORS: usize = 10;

/// Sentinel position for `ParseError` variants that arise before any
/// tokenization happens (`UnknownExtension`, `Io`). These come from the
/// layer-dispatch shim, which has no token stream to point at. Using
/// `Pos { line: 0, col: 0 }` keeps `ParseError::pos()` infallible without
/// forcing every caller to handle an `Option<&Pos>`.
const PRE_PARSE_POS: Pos = Pos { line: 0, col: 0 };

const KW_LANG: &str = "lang";
const KW_SPEC: &str = "spec";
const KW_TITLE: &str = "title";
const KW_STATUS: &str = "status";
const KW_VERSION: &str = "version";
const KW_EXTENDS: &str = "extends";
const KW_REFERENCES: &str = "References";
const KW_TARGETS: &str = "Targets";
const KW_DEPENDS: &str = "Depends";
const KW_DEFINE: &str = "Define";
const KW_BOUNDARY: &str = "Boundary";
// `gov-constitution` R3 `no_keyword_token`: `Tiers` is a soft keyword,
// resolved by IDENT literal comparison, exactly like all other block headers.
const KW_TIERS: &str = "Tiers";
const KW_INVARIANTS: &str = "Invariants";
// mast/3: rules-section `Invariant I<n>[.name]` entry header (singular). Soft
// keyword resolved by IDENT literal comparison, like every other keyword. The
// plural `Invariants` (KW_INVARIANTS) remains the legacy mast/2 preamble block
// and coexists with this until the preamble block is removed in a later phase.
const KW_INVARIANT: &str = "Invariant";
const KW_GIVEN: &str = "Given";
const KW_THEN: &str = "Then";
const KW_CITES: &str = "Cites";
const KW_ON: &str = "on";
const KW_OPEN: &str = "open";
const KW_EXPORTS: &str = "Exports";
const KW_RULE: &str = "Rule";
const KW_WHEN: &str = "When";
// `lang-march` R7 and `march-typing`: march body keywords. Component
// declarations no longer use only the fixed `component` keyword; any
// identifier followed by another identifier can be a component declaration.
const KW_COMPONENT: &str = "component";
const KW_EDGES: &str = "Edges";
const KW_EXTENDS_INLINE: &str = "extends"; // reused inside component header line
const KW_COMPOSES: &str = "composes";
const KW_EDGE: &str = "edge";
// `lang-march` R23 `edge_proof`: the trailing `note: <text>` justification
// on an `Edges` line. Mirrors the keyword-style trailing surface used by
// `port:` / `expose:` attributes elsewhere in `.march` files.
const KW_NOTE: &str = "note";
// mast/3 PR13 `edge_debt`: the optional `reason:` continuation line under an
// edge carrying `!<type>[(status)]` debt annotations. Soft keyword.
const KW_REASON: &str = "reason";
// `lang-march` R24 `uses_statement`: layer-agnostic line-level import —
// `uses { kind:name, ... } from <spec-id>`. `uses` and `from` are soft
// keywords (Ident with literal match), consistent with the rest of the
// language.
const KW_USES: &str = "uses";
const KW_FROM: &str = "from";
// mast/3 PR6 `compliance_block`: the indented `Compliance <constitution>`
// block. Soft keyword (Ident with literal match), treated like `uses` —
// outside the strict PARSE_ORDER phase map. Coexists with the mast/2 top-level
// `certify-<C>:` / `pending-<C>:` / `waive-<C>:` header fields (removed Phase 3).
const KW_COMPLIANCE: &str = "Compliance";
// mast/3 PR6: the indented attribute keys inside a `Compliance` block.
const KW_ENFORCES: &str = "enforces";
const KW_CERTIFIED: &str = "certified";
const KW_PENDING: &str = "pending";
const KW_WAIVE: &str = "waive";
// `lang-march` R9: mtypes body keywords.
const KW_EDGE_TYPES: &str = "EdgeTypes";
const KW_EDGE_TYPE_ENTRY: &str = "edge-type";
const KW_COMPONENT_TYPES: &str = "ComponentTypes";
const KW_COMPONENT_TYPE_ENTRY: &str = "component-type";
// `lang-march` R9 `NOT edge_mixins_block`: an `EdgeMixins` block is a parse
// error in v1.
const KW_EDGE_MIXINS: &str = "EdgeMixins";

const HEADER_TERMINATORS: &[&str] = &[
    KW_REFERENCES,
    KW_TARGETS,
    KW_DEPENDS,
    KW_DEFINE,
    KW_BOUNDARY,
    // `gov-constitution` R3: Tiers terminates the header so `Tiers` is not
    // mistaken for a `key: value` header line.
    KW_TIERS,
    KW_INVARIANTS,
    KW_INVARIANT,
    KW_EXPORTS,
    KW_RULE,
    // `lang-march` R6 / R7 / R9: body-level keywords also terminate the
    // shared header so the header machinery doesn't try to interpret
    // `component`, `Edges`, or `EdgeTypes` as a `key: value` header line.
    KW_COMPONENT,
    KW_EDGES,
    KW_EDGE_TYPES,
    KW_COMPONENT_TYPES,
    // `lang-march` R24 `uses_statement`: line-level imports terminate the
    // header so a `uses { ... } from ...` line is not mistaken for a
    // `key: value` header line.
    KW_USES,
    // mast/3 PR6: a `Compliance <C>` block terminates the header so the keyword
    // line is not mistaken for a `key: value` header field.
    KW_COMPLIANCE,
];

const KNOWN_KEYWORDS: &[&str] = &[
    KW_REFERENCES,
    KW_TARGETS,
    KW_DEPENDS,
    KW_DEFINE,
    KW_BOUNDARY,
    // `gov-constitution` R3: `Tiers` is a soft keyword like all block headers.
    KW_TIERS,
    KW_INVARIANTS,
    KW_INVARIANT,
    KW_EXPORTS,
    KW_RULE,
    KW_USES,
    KW_COMPLIANCE,
];

// ── Error-recovery predicates ─────────────────────────────────────────────
//
// Free functions (not closures) so they coerce to `fn(&Token) -> bool` and can
// be threaded through `Parser::recover_to` without dragging closure lifetimes
// into the consuming-self typestate.

/// Preamble-block recovery point: any keyword that opens a top-level block.
/// Used by `skip_to_next_keyword`, the workhorse recovery hop for parse errors
/// inside header lines, References/Targets/Depends/Define/Boundary/Invariants
/// blocks, and rule bodies.
fn is_preamble_keyword(tok: &Token) -> bool {
    tok.kind == Type::Ident && KNOWN_KEYWORDS.contains(&tok.literal.as_str())
}

/// Recovery point for the retired mast/2 `Invariants` block: a KNOWN keyword
/// at column 1 only. The block's indented entries are free prose that may
/// legitimately contain keyword words (`Define`, `Rule`, `Targets`, ...), so
/// the generic `is_preamble_keyword` hop would stop mid-line inside the block
/// and drop every rule after it from the partial AST.
fn is_top_level_keyword(tok: &Token) -> bool {
    tok.col == 1 && is_preamble_keyword(tok)
}

/// Appends a constraint continuation line (a 3-indent line under a
/// 2-indent constraint) to the constraint's structured value.
///
/// Continuation text is treated as plain prose — no in-line
/// tokenization. If the last segment of `value` is already a
/// [`RuleSegment::Text`], the line is appended (prefixed with `\n`)
/// to that segment so the formatter round-trips identically; if the
/// last segment is a `Placeholder` (e.g. the constraint ended with
/// `{name}`), a new `Text` segment carries the continuation.
fn append_constraint_continuation(value: &mut Vec<RuleSegment>, text: &str) {
    if let Some(RuleSegment::Text {
        value: existing, ..
    }) = value.last_mut()
    {
        existing.push('\n');
        existing.push_str(text);
        return;
    }
    let mut combined = String::from("\n");
    combined.push_str(text);
    value.push(RuleSegment::text(combined, 0));
}

/// Polymorphic wrap for a captured pipe-block body. The pipe *mechanism* is
/// identical for every pipe-authored value — [`Parser::at_pipe_block`] to
/// detect, [`Parser::take_pipe_block`] to capture the verbatim joined body (a
/// `String`), and [`Parser::pipe_or`] to flag `multiline`. Only the target type
/// varies, so each value type implements this once and the shared logic lives
/// in `pipe_or` (lang-sci R2/R11). This is the DRY seam: the variation is
/// dispatched by type, not re-written at each of the six call sites.
trait PipeBody {
    fn from_pipe(body: String) -> Self;
}

impl PipeBody for String {
    fn from_pipe(body: String) -> Self {
        body
    }
}

impl PipeBody for Vec<RuleSegment> {
    fn from_pipe(body: String) -> Self {
        vec![RuleSegment::text(body, 0)]
    }
}

fn parse_component_refs(value: &str) -> Vec<ComponentRef> {
    value
        .split(',')
        .filter_map(|s| {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| ComponentRef::from(trimmed))
        })
        .collect()
}

/// `.march` body-level recovery point: `component` and `Edges` headers, plus
/// any preamble keyword (defensive — shouldn't normally fire post front-end).
fn is_march_body_keyword(tok: &Token) -> bool {
    tok.kind == Type::Ident
        && (tok.literal == KW_EDGES || KNOWN_KEYWORDS.contains(&tok.literal.as_str()))
}

/// `.mtypes` body-level recovery point: type-vocabulary headers plus any
/// preamble keyword. `EdgeMixins` is rejected at parse time per R9.
fn is_mtypes_body_keyword(tok: &Token) -> bool {
    tok.kind == Type::Ident
        && (tok.literal == KW_EDGE_TYPES
            || tok.literal == KW_COMPONENT_TYPES
            || KNOWN_KEYWORDS.contains(&tok.literal.as_str()))
}

// ── ParseError (M29 / synthesis-notes.md §1.7 + §8.4) ─────────────────────
//
// Pre-M29: `pub fn parse(...) -> (SpecFile, Vec<Box<dyn std::error::Error>>)`
// where the inner error was a unit `ParseError(String)` that hand-rolled the
// `line {l} col {c}: {body}` prefix at every emit site. Box<dyn Error> erased
// every structural fact about the failure — Pos, expected vs got tokens,
// block phase — and downstream consumers (the CLI, future LSP, tests) had
// no way to programmatically discriminate without substring-matching.
//
// Post-M29: a `#[non_exhaustive]` enum with named variants + an `Other`
// §8.1 escape hatch for any Go path not yet enumerated. The Display impl
// preserves Go's exact wire bytes (`line {line} col {col}: {body}`) so the
// CLI's stderr remains byte-for-byte identical against the oracle. Structured
// access (`match err { ParseError::ExpectedKeyword { kw, got, pos } => ... }`)
// is additive: pattern-match on the variant when you want the typed view,
// fall through to `to_string()` when you want the wire string.
//
// Pos is included on every variant so callers can render line/col without
// re-parsing the Display string. The `Other { message, pos }` variant is
// constructed by `Parser::errorf` for any error path the structured variants
// have not absorbed yet — its Display is `line {pos}: {message}` where
// `message` is the body bytes (already including any internal formatting,
// but NOT the `line N col M:` prefix — that is added by Display).
#[derive(Debug, Clone, thiserror::Error)]
#[non_exhaustive]
pub enum ParseError {
    /// Parser expected a specific keyword literal (e.g. `"on"`, `"Given"`,
    /// `"Then"`) and got something else. Wire bytes match Go's
    /// `fmt.Errorf("expected %q, got %q", kw, got)`.
    #[error("line {line} col {col}: expected {kw:?}, got {got:?}", line = pos.line, col = pos.col)]
    ExpectedKeyword {
        kw: &'static str,
        got: String,
        pos: Pos,
    },
    /// A block keyword (References / Targets / Rule / etc.) appeared after a
    /// later-phase block was already consumed. `block_lit` is the literal
    /// keyword as it appeared in source (e.g. `"References"`); the optional
    /// structural `BlockKind` is preserved on `block` for typed consumers.
    /// `prev_phase` is the in-order phase already seen.
    ///
    /// Display body matches Go's `fmt.Errorf("block %q is out of order",
    /// keyword)` — we render the source literal in `block_lit`, not the
    /// Debug form of `block`, so wire bytes stay byte-identical.
    #[error("line {line} col {col}: block {block_lit:?} is out of order", line = pos.line, col = pos.col)]
    BlockOutOfOrder {
        block: BlockKind,
        block_lit: String,
        prev_phase: BlockKind,
        pos: Pos,
    },
    /// Header field is malformed. `line` is the raw line text, `reason` is
    /// the specific hazard. Display emits `reason` after the line/col prefix
    /// for byte-parity with Go's hand-rolled header errorf sites.
    #[error("line {l} col {col}: {reason}", l = pos.line, col = pos.col)]
    MalformedHeader {
        line: String,
        pos: Pos,
        reason: String,
    },
    /// Hit `Type::Eof` while still expecting more tokens.
    #[error("line {l} col {col}: unexpected EOF, expected {expected}", l = pos.line, col = pos.col)]
    UnexpectedEof { expected: String, pos: Pos },
    /// Indentation level didn't match the expected count for the surrounding
    /// block-phase context.
    #[error("line {l} col {col}: invalid indentation (expected {expected}, got {got})", l = pos.line, col = pos.col)]
    InvalidIndentation {
        expected: usize,
        got: usize,
        pos: Pos,
    },
    /// Same key appeared twice where uniqueness is required (e.g. duplicate
    /// `block "Rule"`, or duplicate Define name within a single Define block).
    ///
    /// `key` is the body literal (Go uses `%q` formatting for values it knows
    /// are quoted-already). Display body matches Go's
    /// `fmt.Errorf("duplicate block %q", keyword)` shape.
    #[error("line {l} col {col}: duplicate {key}", l = pos.line, col = pos.col)]
    DuplicateEntry { key: String, pos: Pos },
    /// The layer-dispatch shim was handed a path whose file extension is not
    /// in the recognized set `{.mspec, .march, .mtypes}` per `lang-march` R3
    /// `extension_to_filekind`. `extension` carries the offending suffix
    /// (including the leading `.`), or the empty string for extensionless
    /// paths.
    #[error("unknown file extension {extension:?}")]
    UnknownExtension { extension: String },
    /// The layer-dispatch shim could not read the target file. Wraps the OS
    /// error message verbatim so callers can distinguish missing files,
    /// permission failures, etc.
    #[error("{path}: {message}")]
    Io { path: String, message: String },
    /// §8.1 escape hatch — any Go path not yet enumerated falls here. The
    /// `message` is the body string (no `line N col M:` prefix); Display adds
    /// the prefix from `pos`.
    #[error("line {l} col {col}: {message}", l = pos.line, col = pos.col)]
    Other { message: String, pos: Pos },
}

impl ParseError {
    /// Returns the `Pos` carried on every variant. Callers that want
    /// programmatic access to line/col without parsing the Display string
    /// reach for this method.
    pub fn pos(&self) -> &Pos {
        match self {
            ParseError::ExpectedKeyword { pos, .. }
            | ParseError::BlockOutOfOrder { pos, .. }
            | ParseError::MalformedHeader { pos, .. }
            | ParseError::UnexpectedEof { pos, .. }
            | ParseError::InvalidIndentation { pos, .. }
            | ParseError::DuplicateEntry { pos, .. }
            | ParseError::Other { pos, .. } => pos,
            ParseError::UnknownExtension { .. } | ParseError::Io { .. } => &PRE_PARSE_POS,
        }
    }
}

/// Parse a `.mspec` source string into a SpecFile AST and any structured
/// parse errors. Always returns a non-empty SpecFile (partial AST) even when
/// errors are present so IDE integrations can render the partial tree.
///
/// **M29:** the error type is now `ParseError` (a typed enum) instead of
/// `Box<dyn std::error::Error>`. Display impl preserves Go's wire bytes
/// byte-for-byte; structured access is opt-in via pattern-match.
///
/// **`lang-march` Task 2.2:** this function is now a convenience wrapper over
/// the unified entry `parse_tokens(tokens, kind)`. It lexes the input then
/// dispatches with `FileKind::Mspec`, narrowing the resulting `Ast` back to
/// `SpecFile` for the ~30 existing callers.
///
/// **ASCII-only refinement (`lsp-adapter`):** the `&AsciiBuffer` parameter
/// is the type-level proof that the input has been verified at the
/// file-read boundary. Pre-refinement this took `&str`; the new signature
/// removes the unvalidated path entirely so `Pos.col` byte counts and LSP
/// `Position.character` UTF-16 counts agree by construction.
pub fn parse(input: &AsciiBuffer) -> (SpecFile, Vec<ParseError>) {
    let mut tokens = Lexer::new(input);
    let (ast, errs) = parse_tokens(&mut tokens, FileKind::Mspec);
    // `parse_tokens(_, FileKind::Mspec)` always returns `Ast::Mspec(_)`; the
    // `unwrap_or_default` defends against any future regression by returning
    // a default `SpecFile` per the partial-AST guarantee in `lang-parser` R1.
    let sf = ast.into_mspec().unwrap_or_default();
    (sf, errs)
}

/// Lex + parse `input` as the given `FileKind`. Convenience wrapper that
/// constructs a `TokenStream` internally so callers (e.g. `mast-lint`'s
/// resolver) don't need a direct dependency on `mast-lang-lexer`.
///
/// Phase 3 Wave B1 (`lang-march` R12 `file_load`, R19 `file_load`): the
/// linker's resolve phase loads `.march` and `.mtypes` target files via this
/// entry, lexes them, and dispatches on `kind`. Keeping the lexer dependency
/// inside `lang/parser` preserves the `lint_no_lang_lexer` archtest
/// invariant (`internal/archtest/tests/arch_edges.rs`).
///
/// **ASCII-only refinement (`lsp-adapter`):** like [`parse`], this entry now
/// takes a verified `&AsciiBuffer` so the type system proves the file-read
/// boundary refined the input. The hard cut on the legacy `&str` signature
/// is intentional — there is no `_str` bridge entry; every caller migrates.
pub fn parse_str(input: &AsciiBuffer, kind: FileKind) -> (Ast, Vec<ParseError>) {
    let mut tokens = Lexer::new(input);
    parse_tokens(&mut tokens, kind)
}

/// Unified parser entry per `lang-march` R3 `calls_unified_entry` and R4
/// `body_dispatch`. Parses the token stream as the given `FileKind`, sharing
/// the entire front-end (header, References, Targets, Depends on,
/// Exports, Define, Boundary, Invariants) across all three file kinds and
/// forking only on the body production. Returns a non-nil partial AST plus
/// the accumulated parse errors per `lang-parser` R1 (`non_nil_partial_ast`).
///
/// Task 2.2 lands the entry signature, the shared front-end factor-out, and
/// the body-dispatch skeleton. The `parse_march_body` and `parse_mtypes_body`
/// helpers are stubs in this task — Task 2.4 fills in the L6/L5-specific
/// body productions. Until then, `parse_tokens(_, FileKind::March)` returns
/// an `Ast::March(MarchFile { ..front_end, components: [], edges: [] })`,
/// and similarly for `MarchTypes`.
pub fn parse_tokens(tokens: &mut TokenStream, kind: FileKind) -> (Ast, Vec<ParseError>) {
    // Default entry keeps strict preamble ordering — existing public behavior
    // is unchanged. mast/3 Prep 2: callers that want the relaxed ordering go
    // through `parse_str_with_options`.
    parse_tokens_with_options(tokens, kind, /* strict_order */ true)
}

/// mast/3 Prep 2: lex + parse `input` as the given `FileKind` with the preamble
/// phase-ordering policy selectable via `strict_order`.
///
/// * `strict_order == true` reproduces [`parse_str`] / [`parse`] exactly:
///   out-of-order preamble blocks emit `ParseError::BlockOutOfOrder` and are
///   skipped during recovery.
/// * `strict_order == false` SUPPRESSES `BlockOutOfOrder` for out-of-order
///   preamble blocks while still dispatching each block, so the partial AST is
///   populated with whatever blocks appeared. Duplicate-block detection
///   (`DuplicateEntry`) is unaffected by the flag.
///
/// The existing public `parse(&AsciiBuffer)` and `parse_str(&AsciiBuffer, kind)`
/// entries are unchanged — both remain strict. This is the single relaxed-order
/// entry point the mast/3 migration uses to accept legacy-ordered preambles.
pub fn parse_str_with_options(
    input: &AsciiBuffer,
    kind: FileKind,
    strict_order: bool,
) -> (Ast, Vec<ParseError>) {
    let mut tokens = Lexer::new(input);
    parse_tokens_with_options(&mut tokens, kind, strict_order)
}

/// Shared body of [`parse_tokens`] and [`parse_str_with_options`]: drive the
/// typestate parser with the given ordering policy and project the accumulator
/// into the requested top-level AST.
fn parse_tokens_with_options(
    tokens: &mut TokenStream,
    kind: FileKind,
    strict_order: bool,
) -> (Ast, Vec<ParseError>) {
    let active = Parser::<Active>::with_lexer(tokens, strict_order);
    let finished = match active.parse_file(kind) {
        Ok(p) => p.finalize(),
        Err(p) => p.finalize(),
    };
    let (spec_file, errors, march_body, mtypes_body) = finished;
    let ast = match kind {
        FileKind::Mspec => Ast::Mspec(spec_file),
        FileKind::March => Ast::March(spec_file_into_march(spec_file, march_body)),
        FileKind::MarchTypes => Ast::MarchTypes(spec_file_into_mtypes(spec_file, mtypes_body)),
    };
    (ast, errors)
}

// ── Shared front-end → kind-specific projection ────────────────────────────
//
// The parser drives a `SpecFile`-shaped accumulator (`Parser.spec_file`)
// while parsing the shared front-end so the existing block helpers
// (`parse_ref_block`, `parse_targets_block`, etc.) stay untouched. After
// the body-dispatch returns, we **project** the SpecFile-shaped accumulator
// into the requested top-level type (`MarchFile` / `MtypesFile`). The
// projection moves the shared front-end fields verbatim; the body-specific
// fields stay empty until Task 2.4 wires the body parsers up.

/// Move the shared front-end fields of a `SpecFile` accumulator into a fresh
/// `MarchFile`. Used by `parse_tokens(_, FileKind::March)` after the body
/// dispatch stub returns. The `components` / `edges` body fields stay empty
/// here; Task 2.4 will populate them inside `parse_march_body`.
fn spec_file_into_march(sf: SpecFile, body: MarchBody) -> MarchFile {
    MarchFile {
        header_fields: sf.header_fields,
        references: sf.references,
        // `lang-march` R24 `uses_statement`: shared front-end populates
        // `sf.uses`; forwarded verbatim — `uses` lines are layer-agnostic.
        uses: sf.uses,
        targets: sf.targets,
        deps: sf.deps,
        defines: sf.defines,
        exports: sf.exports,
        boundary: sf.boundary,
        // mast/3: `Compliance <constitution>` blocks are accumulated on the
        // shared front-end `spec_file` accumulator by `parse_compliance_block`;
        // forward them onto the `.march` AST so `enforces:`-derived blocks
        // round-trip through the formatter.
        compliance: sf.compliance,
        // `lang-march` Task 2.4: body productions are now wired up; the
        // accumulator from `parse_march_body` flows in via the `MarchBody`
        // handoff struct.
        components: body.components,
        edges: body.edges,
        pos: Pos::default(),
    }
}

/// Move the shared front-end fields of a `SpecFile` accumulator into a fresh
/// `MtypesFile`. Used by `parse_tokens(_, FileKind::MarchTypes)` after the
/// body dispatch stub returns. The `edge_types` body field stays empty here;
/// Task 2.4 will populate it inside `parse_mtypes_body`.
fn spec_file_into_mtypes(sf: SpecFile, body: MtypesBody) -> MtypesFile {
    MtypesFile {
        header_fields: sf.header_fields,
        references: sf.references,
        // `lang-march` R24: shared front-end populates `sf.uses`; forwarded
        // verbatim across file kinds.
        uses: sf.uses,
        targets: sf.targets,
        deps: sf.deps,
        defines: sf.defines,
        exports: sf.exports,
        boundary: sf.boundary,
        // `lang-march` Task 2.4: the `EdgeTypes` block body is now wired
        // up; the accumulator from `parse_mtypes_body` flows in via the
        // `MtypesBody` handoff struct.
        edge_types: body.edge_types,
        component_types: body.component_types,
        pos: Pos::default(),
    }
}

// ─── M22 typestate phase markers ────────────────────────────────────────────
//
// `Parser<Active>`  — open, can consume tokens and accumulate errors.
// `Parser<Bailed>`  — terminal sink reached at MAX_ERRORS; no parse_* methods.
//
// The transition is one-way: every block-parse method consumes `Parser<Active>`
// and returns `Result<Parser<'a, Active>, Parser<'a, Bailed>>`. Once `Bailed`, the only
// outbound transition is `finalize() -> (SpecFile, Vec<Box<dyn Error>>)` —
// callers cannot accidentally keep parsing.

/// Phase: parser is open and may consume tokens.
pub struct Active;

/// Phase: parser hit MAX_ERRORS; no further parse_* methods are callable.
pub struct Bailed;

struct Parser<'a, S> {
    /// `lang-march` Task 2.2: the lexer is now borrowed (`&'a mut Lexer`) so
    /// the unified entry `parse_tokens(tokens: &mut TokenStream, kind)` can
    /// pass its caller-owned token stream straight through. The legacy
    /// `parse(input: &str)` constructs a local `Lexer` on the stack and
    /// borrows it for the duration of the parse, preserving its signature
    /// for the ~30 existing callers.
    lex: &'a mut Lexer,
    current: Token,
    peeked: Option<Token>,
    /// M29: typed `ParseError` accumulator. Previously `Vec<String>` with the
    /// `line N col M:` prefix baked into each entry; now structured variants
    /// carry `Pos` separately and Display rebuilds the prefix at render time.
    /// `errorf` builds `ParseError::Other` from a body string for paths that
    /// have not yet been migrated to structured variants.
    errors: Vec<ParseError>,
    spec_file: SpecFile,
    /// `lang-march` R4 `parses_components`: accumulator for `.march` body
    /// component declarations. Populated only by `parse_march_body`; empty
    /// for `.mspec` / `.mtypes` parses.
    march_components: Vec<Component>,
    /// `lang-march` R4 `parses_edges_block`: accumulator for `.march` body
    /// edge declarations. Populated only by `parse_march_body`; empty for
    /// `.mspec` / `.mtypes` parses.
    march_edges: Vec<EdgeDecl>,
    /// `lang-march` R9 `edge_types_block`: accumulator for `.mtypes` body
    /// edge-type declarations. Populated only by `parse_mtypes_body`; empty
    /// for `.mspec` / `.march` parses.
    mtypes_edge_types: Vec<EdgeTypeDecl>,
    /// `march-typing` component-type declaration accumulator. Phase 1 keeps it
    /// empty; the parser body for `ComponentTypes` lands in a later phase.
    mtypes_component_types: Vec<ComponentTypeDecl>,
    /// mast/3 Prep 2: preamble phase-ordering policy. `true` (the default,
    /// preserving existing public behavior) emits `ParseError::BlockOutOfOrder`
    /// for out-of-order preamble blocks; `false` suppresses that error and
    /// dispatches the block anyway so the partial AST is still populated.
    /// Duplicate-block detection is independent of this flag.
    strict_order: bool,
    _phase: PhantomData<S>,
}

// ─── Cursor helpers (generic over S — pure token-cursor advancement) ────────
//
// These methods do not record errors and do not transition phase, so they are
// safe to call from any state. In practice only `Active` calls them (Bailed has
// no parse_* methods), but generic-S keeps them callable from finalize too.

impl<'a, S> Parser<'a, S> {
    fn advance(&mut self) -> Token {
        let next = self.peeked.take().unwrap_or_else(|| self.lex.next_token());
        std::mem::replace(&mut self.current, next)
    }

    fn at(&self, typ: Type) -> bool {
        self.current.kind == typ
    }

    fn at_keyword(&self, lit: &str) -> bool {
        self.current.kind == Type::Ident && self.current.literal == lit
    }

    fn skip_newlines(&mut self) {
        while self.at(Type::Newline) {
            self.advance();
        }
    }

    fn consume_newline(&mut self) {
        if self.at(Type::Newline) {
            self.advance();
        }
    }

    fn skip_to_newline(&mut self) {
        while !self.at(Type::Newline) && !self.at(Type::Eof) {
            self.advance();
        }
    }

    fn pos_of(tok: &Token) -> Pos {
        Pos {
            line: tok.line,
            col: tok.col,
        }
    }

    /// `diagnostic-surface` R1 `range_threading` (v2): projects the
    /// lexer's Cartesian token endpoints into a `lang-ast::Range`. The
    /// token's `(line, col)` becomes `start` and the token's
    /// `(end_line, end_col)` becomes the exclusive `end`. Callers that
    /// build AST nodes whose diagnostic anchor is "the whole token" use
    /// this; callers that only need a point anchor stay on `pos_of`.
    ///
    /// Active consumers: `parse_header_fields` (→ `HeaderField.key_range`),
    /// `parse_define_block` (→ `DefineEntry.name_range`), and `parse_rule`
    /// (→ `Rule.rule_id_range`). These three high-traffic AST nodes
    /// unlock LSP-quality underlines for the busiest per-file and
    /// per-rule diagnostics.
    fn range_of(tok: &Token) -> Range {
        Range::new(
            Pos {
                line: tok.line,
                col: tok.col,
            },
            Pos {
                line: tok.end_line,
                col: tok.end_col,
            },
        )
    }

    fn read_text_to_eol(&mut self) -> String {
        self.read_text_to_eol_inner(false)
    }

    /// Like [`read_text_to_eol`], but stops at a `!` (`Illegal("!")`) token so
    /// a trailing edge-debt annotation (`!<type>[(status)]`) is NOT swallowed
    /// into an edge `note:` proof. Used only by the L6 edge-line parser, where
    /// the spec admits `note: <text> !bypass(pending)` on one line.
    fn read_text_to_eol_stop_at_bang(&mut self) -> String {
        self.read_text_to_eol_inner(true)
    }

    fn read_text_to_eol_inner(&mut self, stop_at_bang: bool) -> String {
        let mut buf = String::new();
        let mut prev_end: usize = 0;
        while !self.at(Type::Newline) && !self.at(Type::Eof) {
            if stop_at_bang && self.at(Type::Illegal) && self.current.literal == "!" {
                break;
            }
            if prev_end > 0 {
                let gap = self.current.col.saturating_sub(prev_end);
                for _ in 0..gap {
                    buf.push(' ');
                }
            }
            let lit = self.current.literal.clone();
            prev_end = self.current.col + lit.chars().count();
            buf.push_str(&lit);
            self.advance();
        }
        buf
    }

    /// Try to consume one continuation-line indent token plus its trailing
    /// text-to-EOL and newline. Returns `Some((start_pos, text))` when a
    /// continuation line was consumed, `None` otherwise. `start_pos` is the
    /// position of the additional INDENT — the line/col the offending
    /// continuation actually starts on, captured before any tokens are
    /// consumed so error sites can attribute to the right line.
    ///
    /// Continuation patterns differ only in the indent level expected: Define
    /// and Boundary call this after consuming the entry-level `Indent`
    /// (looking for the 2nd Indent); rule-constraint continuations call it
    /// after consuming the 2nd Indent (looking for the 3rd). The append
    /// target and error-on-empty handling stay at the call site because
    /// those vary by block kind (string concat vs. segment push, distinct
    /// error messages, multiline-aware guards).
    ///
    /// Invariants-block continuations are NOT folded into this helper: they
    /// use `parse_clause_text()` (returning `Vec<RuleSegment>`) rather than
    /// `read_text_to_eol()`, so the body would diverge.
    fn read_continuation(&mut self) -> Option<(Pos, String)> {
        if !self.at(Type::Indent) {
            return None;
        }
        let start = Self::pos_of(&self.current);
        self.advance(); // consume the additional INDENT
        let text = self.read_text_to_eol();
        self.consume_newline();
        Some((start, text))
    }

    fn peek_next_token(&mut self) -> &Token {
        if self.peeked.is_none() {
            self.peeked = Some(self.lex.next_token());
        }
        self.peeked
            .as_ref()
            .expect("internal error: peeked token was not populated")
    }

    /// True when the value position holds a `|`-prefixed multi-line block.
    /// A pipe block lives on the line(s) *after* `key:`, so the parser sees a
    /// `Newline` token followed by the lexer's gathered `PipeString`. (The
    /// `key: |inline` shape is intentionally NOT accepted — the canonical and
    /// only form is bare `key:` then indented `| body` lines.)
    fn at_pipe_block(&mut self) -> bool {
        self.at(Type::Newline) && self.peek_next_token().kind == Type::PipeString
    }

    /// Consume a `Newline` + `PipeString` pair and return the verbatim body
    /// literal. Caller must have confirmed [`Self::at_pipe_block`] first.
    fn take_pipe_block(&mut self) -> String {
        debug_assert!(self.at(Type::Newline));
        self.advance(); // consume the NEWLINE that ended the `key:` line
        debug_assert!(self.at(Type::PipeString));
        self.advance().literal
    }

    /// The single pipe-or-inline value decision shared by every pipe-authored
    /// value (Define, Boundary, rule and invariant constraints, clause bodies,
    /// invariant bodies). When the value position holds a `|` block, capture it
    /// verbatim and wrap it for the target type via [`PipeBody`], returning
    /// `multiline = true`; otherwise defer to the caller's `inline` reader.
    /// Only `inline` and the `T: PipeBody` wrap vary across call sites — the
    /// detect/capture/flag logic is written exactly once here (lang-sci R2/R11).
    fn pipe_or<T: PipeBody>(&mut self, inline: impl FnOnce(&mut Self) -> T) -> (T, bool) {
        if self.at_pipe_block() {
            (T::from_pipe(self.take_pipe_block()), true)
        } else {
            (inline(self), false)
        }
    }

    fn at_march_component_start(&mut self) -> bool {
        if self.current.kind != Type::Ident
            || self.current.literal == KW_EDGES
            || KNOWN_KEYWORDS.contains(&self.current.literal.as_str())
        {
            return false;
        }
        let current_line = self.current.line;
        let next = self.peek_next_token();
        next.kind == Type::Ident && next.line == current_line
    }
}

// ─── Bailed: terminal sink ──────────────────────────────────────────────────
//
// No parse_* methods. The only outbound move is finalize().

impl<'a> Parser<'a, Bailed> {
    fn finalize(self) -> (SpecFile, Vec<ParseError>, MarchBody, MtypesBody) {
        let march_body = MarchBody {
            components: self.march_components,
            edges: self.march_edges,
        };
        let mtypes_body = MtypesBody {
            edge_types: self.mtypes_edge_types,
            component_types: self.mtypes_component_types,
        };
        (self.spec_file, self.errors, march_body, mtypes_body)
    }
}

/// `lang-march` R4 `body_dispatch`: accumulator handoff struct for the
/// `.march` body. Carries the parser's `Component` and `EdgeDecl` lists
/// out of `finalize` so `parse_tokens(_, FileKind::March)` can graft them
/// onto the projected `MarchFile`. Fields are intentionally `pub(crate)`-
/// scoped: this struct is a private bus inside the parser crate.
#[derive(Default)]
struct MarchBody {
    components: Vec<Component>,
    edges: Vec<EdgeDecl>,
}

/// `lang-march` R9 `edge_types_block`: accumulator handoff struct for the
/// `.mtypes` body. Carries the parser's `EdgeTypeDecl` list out of
/// `finalize` so `parse_tokens(_, FileKind::MarchTypes)` can graft it onto
/// the projected `MtypesFile`. Same scoping rationale as `MarchBody`.
#[derive(Default)]
struct MtypesBody {
    edge_types: Vec<EdgeTypeDecl>,
    component_types: Vec<ComponentTypeDecl>,
}

// ─── Active: full parsing API ───────────────────────────────────────────────

impl<'a> Parser<'a, Active> {
    /// `lang-march` Task 2.2: borrow the caller's `Lexer` for the parse,
    /// priming the cursor with the first token. Used by the new unified
    /// entry `parse_tokens(tokens, kind)` so the caller retains the token
    /// stream after the parse completes.
    ///
    /// mast/3 Prep 2: `strict_order` selects the preamble phase-ordering
    /// policy (see [`parse_str_with_options`]). The public `parse_tokens`
    /// entry passes `true` to preserve existing behavior.
    fn with_lexer(lex: &'a mut Lexer, strict_order: bool) -> Self {
        let mut p = Parser::<Active> {
            lex,
            current: Token {
                kind: Type::Eof,
                literal: String::new(),
                line: 0,
                col: 0,
                end_line: 0,
                end_col: 0,
            },
            peeked: None,
            errors: Vec::new(),
            spec_file: SpecFile::default(),
            march_components: Vec::new(),
            march_edges: Vec::new(),
            mtypes_edge_types: Vec::new(),
            mtypes_component_types: Vec::new(),
            strict_order,
            _phase: PhantomData,
        };
        p.advance();
        p
    }

    fn finalize(self) -> (SpecFile, Vec<ParseError>, MarchBody, MtypesBody) {
        let march_body = MarchBody {
            components: self.march_components,
            edges: self.march_edges,
        };
        let mtypes_body = MtypesBody {
            edge_types: self.mtypes_edge_types,
            component_types: self.mtypes_component_types,
        };
        (self.spec_file, self.errors, march_body, mtypes_body)
    }

    /// Transition Active → Bailed, preserving all accumulated state.
    fn into_bailed(self) -> Parser<'a, Bailed> {
        Parser::<Bailed> {
            lex: self.lex,
            current: self.current,
            peeked: self.peeked,
            errors: self.errors,
            spec_file: self.spec_file,
            march_components: self.march_components,
            march_edges: self.march_edges,
            mtypes_edge_types: self.mtypes_edge_types,
            mtypes_component_types: self.mtypes_component_types,
            strict_order: self.strict_order,
            _phase: PhantomData,
        }
    }

    /// Record an error, then transition to Bailed if MAX_ERRORS reached.
    ///
    /// **M29:** the body string `msg` is wrapped in `ParseError::Other` with
    /// the current `Pos`. Display reconstructs the `line N col M: {msg}` wire
    /// bytes Go's parser previously formatted at the emit site. Pre-M29 the
    /// errors were `Vec<String>` with the prefix baked in.
    fn errorf(mut self, msg: &str) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        self.errorf_at_current(msg);
        if self.errors.len() >= MAX_ERRORS {
            Err(self.into_bailed())
        } else {
            Ok(self)
        }
    }

    /// Push a `ParseError::Other` at an explicit position without the
    /// MAX_ERRORS bailout check. Used by sites that already consumed past
    /// the offending token (e.g. continuation guards that go through
    /// `read_continuation`) and need to attribute the error to a captured
    /// position rather than `self.current`.
    fn errorf_at(&mut self, pos: Pos, message: impl Into<String>) {
        self.errors.push(ParseError::Other {
            message: message.into(),
            pos,
        });
    }

    /// Push a `ParseError::Other` at the current token's position without the
    /// MAX_ERRORS bailout check. Used by sites that need to record an error
    /// from a `&mut self` context (no typestate transition) — `parse_clause_text`,
    /// the continuation-line guards, and any path that has already taken a
    /// `&mut self` borrow. Callers that need the bailout check go through
    /// `errorf` instead.
    fn errorf_at_current(&mut self, message: impl Into<String>) {
        let pos = Self::pos_of(&self.current);
        self.errorf_at(pos, message);
    }

    /// Consuming-self bailout-and-resync: push an error at the current token,
    /// run the `MAX_ERRORS` check (transitioning Active → Bailed if needed),
    /// then advance the cursor past the current line. Collapses the recurring
    /// `errorf + skip_to_newline + consume_newline` triplet at line-local
    /// recovery sites (the `parse_uses_statement` family, march/mtypes body
    /// productions). Callers either `self = self.bail_line(msg)?; continue;`
    /// inside a loop or `return self.bail_line(msg);` from a per-line helper.
    fn bail_line(self, msg: &str) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let mut p = self.errorf(msg)?;
        p.skip_to_newline();
        p.consume_newline();
        Ok(p)
    }

    /// Record a structured `ParseError` variant. Used by emit sites that have
    /// been migrated to typed variants instead of the string-stuffed `Other`.
    fn record(mut self, err: ParseError) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        self.errors.push(err);
        if self.errors.len() >= MAX_ERRORS {
            Err(self.into_bailed())
        } else {
            Ok(self)
        }
    }

    fn expect_keyword(
        self,
        lit: &'static str,
    ) -> (
        Result<Parser<'a, Active>, Parser<'a, Bailed>>,
        Option<Token>,
    ) {
        if self.at_keyword(lit) {
            let mut s = self;
            let tok = s.advance();
            (Ok(s), Some(tok))
        } else {
            // M29: structured variant; Display preserves Go's wire bytes
            // (`expected %q, got %q` body after `line N col M:` prefix).
            let err = ParseError::ExpectedKeyword {
                kw: lit,
                got: self.current.literal.clone(),
                pos: Pos {
                    line: self.current.line,
                    col: self.current.col,
                },
            };
            (self.record(err), None)
        }
    }

    fn expect(
        self,
        typ: Type,
    ) -> (
        Result<Parser<'a, Active>, Parser<'a, Bailed>>,
        Option<Token>,
    ) {
        if self.at(typ) {
            let mut s = self;
            let tok = s.advance();
            (Ok(s), Some(tok))
        } else {
            let msg = format!(
                "expected {}, got {} {:?}",
                typ, self.current.kind, self.current.literal
            );
            (self.errorf(&msg), None)
        }
    }

    /// Generic error-recovery scan: advance the cursor until `is_recovery_point`
    /// matches the current token or we hit EOF. Bounded at 1000 tokens to keep
    /// pathological inputs from spinning forever — exhausting the budget records
    /// an `error recovery aborted` errorf and returns (transitioning to Bailed
    /// if MAX_ERRORS hits). The three preamble/march/mtypes recovery helpers
    /// are thin wrappers around this with their respective predicates.
    ///
    /// `fn(&Token) -> bool` (a plain function pointer) is intentional: it keeps
    /// the consuming-self typestate clean and avoids closure-lifetime juggling
    /// across the `?`-propagation boundary inside the loop's tail errorf.
    fn recover_to(
        mut self,
        is_recovery_point: fn(&Token) -> bool,
    ) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let start_line = self.current.line;
        let start_col = self.current.col;
        for i in 0..1000usize {
            if self.at(Type::Eof) {
                return Ok(self);
            }
            if is_recovery_point(&self.current) {
                return Ok(self);
            }
            self.advance();
            if i == 999 {
                return self.errorf(&format!(
                    "error recovery aborted after scanning 1000 tokens starting at line {} col {}",
                    start_line, start_col
                ));
            }
        }
        Ok(self)
    }

    fn skip_to_next_keyword(self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        self.recover_to(is_preamble_keyword)
    }

    /// `lang-march` Task 2.2 entry: parse the file as the given `FileKind`,
    /// running the shared front-end (header + 8 preamble blocks) followed by
    /// the kind-specific body production. Per R4 `shared_front_end` the
    /// front-end is implemented exactly once; per R4 `body_dispatch` the
    /// body forks via `FileKind` into three private helpers.
    fn parse_file(self, kind: FileKind) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let p = self.parse_shared_front_end(kind)?;
        match kind {
            FileKind::Mspec => p.parse_mspec_body(),
            // `lang-march` Task 2.4 will implement the L6 body (`Edges`
            // block + component declarations). Until then the body is a
            // no-op so the front-end parse runs to completion and a
            // partial AST is still returned per `non_nil_partial_ast`.
            FileKind::March => p.parse_march_body(),
            // `lang-march` Task 2.4 will implement the L5 body
            // (`EdgeTypes` block). Stubbed for the same reason as `March`.
            FileKind::MarchTypes => p.parse_mtypes_body(),
        }
    }

    /// Shared front-end across all three file kinds per `lang-march` R4
    /// `shared_front_end`: parse the header, then the preamble blocks
    /// (References, Targets, Depends, Exports, Defines, Boundary,
    /// Tiers) in `PARSE_ORDER`. The front-end is a single,
    /// file-kind-agnostic factor.
    fn parse_shared_front_end(
        self,
        kind: FileKind,
    ) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let mut p = self.parse_header_fields(kind)?;

        // M13: dispatch via the typed `PARSE_ORDER` constant from
        // `mast_lang_ast`. The phase number = 1-based index into the array,
        // so `Exports` is phase 4 (matching the legacy hand-coded array).
        // Adding a new block requires growing `PARSE_ORDER` (a compile-time
        // gate at the trait level).
        let mut phase = 0i32;
        p.skip_newlines();

        loop {
            // M22: no `if self.bailout { break; }` re-check needed —
            // bailout transitions are encoded in the Result return type.
            if p.current.kind != Type::Ident {
                break;
            }
            // `lang-march` R24: `uses { kind:name, ... } from <id>` is a
            // line-level statement, not a block. It does NOT participate in
            // PARSE_ORDER's phase counter — multiple `uses` lines may
            // appear in any position interleaved with the preamble blocks.
            // The canonical formatter will hoist them to the top.
            if p.current.literal == KW_USES {
                p = p.parse_uses_statement()?;
                p.skip_newlines();
                continue;
            }
            // mast/3 PR6: `Compliance <C>` blocks are line-level like `uses` —
            // outside the PARSE_ORDER phase counter, may appear interleaved with
            // preamble blocks. The formatter hoists them after the preamble.
            if p.current.literal == KW_COMPLIANCE {
                p = p.parse_compliance_block()?;
                p.skip_newlines();
                continue;
            }
            let lit = p.current.literal.as_str();
            let kind_phase = PARSE_ORDER
                .iter()
                .enumerate()
                .find(|(_, k)| k.keyword() == lit)
                .map(|(i, k)| (*k, (i + 1) as i32));
            let (kind, order) = match kind_phase {
                Some(p) => p,
                None => break,
            };

            let kw = p.current.literal.clone();
            if order == phase {
                // M29: typed `DuplicateEntry`. The body bytes
                // `duplicate block {kw:?}` match Go's wire format byte-for-byte.
                let pos_here = Pos {
                    line: p.current.line,
                    col: p.current.col,
                };
                let mut np = p.record(ParseError::DuplicateEntry {
                    key: format!("block {:?}", kw),
                    pos: pos_here,
                })?;
                np.advance();
                p = np.skip_to_next_keyword()?;
                continue;
            }
            if order < phase {
                // mast/3 Prep 2: in relaxed mode, SUPPRESS `BlockOutOfOrder`
                // and fall through to dispatch the block anyway so the partial
                // AST is populated. We intentionally do NOT advance `phase`
                // here: the highest in-order phase reached stays the watermark,
                // so a later repeat of an already-consumed block still trips
                // the `order == phase` duplicate check above for blocks at the
                // watermark phase, keeping duplicate detection independent of
                // the ordering flag.
                if p.strict_order {
                    // M29: typed `BlockOutOfOrder`. Display preserves Go's
                    // `block %q is out of order` wire bytes by rendering the
                    // source literal via `block_lit`.
                    let prev = PARSE_ORDER[(phase - 1) as usize];
                    let pos_here = Pos {
                        line: p.current.line,
                        col: p.current.col,
                    };
                    let mut np = p.record(ParseError::BlockOutOfOrder {
                        block: kind,
                        block_lit: kw.clone(),
                        prev_phase: prev,
                        pos: pos_here,
                    })?;
                    np.advance();
                    p = np.skip_to_next_keyword()?;
                    continue;
                }
                // Relaxed: fall through to the dispatch below without bumping
                // `phase`.
            } else {
                phase = order;
            }

            p = match kind {
                BlockKind::References => p.parse_ref_block()?,
                BlockKind::Targets => p.parse_targets_block()?,
                BlockKind::Depends => p.parse_depends_block()?,
                BlockKind::Defines => p.parse_define_block()?,
                BlockKind::Exports => p.parse_exports_block()?,
                BlockKind::Boundary => p.parse_boundary_block()?,
                // `gov-constitution` R7: Tiers block — full implementation.
                BlockKind::Tiers => p.parse_tiers_block()?,
            };
            p.skip_newlines();
        }

        Ok(p)
    }

    /// Mspec body production: zero or more `Rule R<n>` blocks, then trailing-
    /// token validation. This is the legacy body of `parse_spec_file` —
    /// extracted verbatim by Task 2.2 so the unified entry can fork on
    /// `FileKind`.
    fn parse_mspec_body(self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let mut p = self;

        // M22: `while !self.bailout && self.at_keyword(KW_RULE)` — the bailout
        // gate is structurally enforced by `?` propagation in parse_rule.
        //
        // mast/3: the rules section interleaves `Rule R<n>` blocks and
        // `Invariant I<n>[.name]` entries (the `rules_entry` production). The
        // legacy mast/2 preamble `Invariants` block (plural) is retired; when
        // it appears we emit ONE teaching error naming the mast/3 replacement,
        // resync past the block, and keep parsing so any following rules still
        // populate the partial AST (and no misleading "unexpected token"
        // cascade fires for the block header itself).
        while p.at_keyword(KW_RULE) || p.at_keyword(KW_INVARIANT) || p.at_keyword(KW_INVARIANTS) {
            if p.at_keyword(KW_INVARIANTS) {
                let mut np = p.errorf(
                    "Invariants block is retired in mast/3 -- declare each invariant as an `Invariant I<n>[.name] [status]` entry in the rules section (e.g. `Invariant I1.no_cycles [active]`)",
                )?;
                np.advance();
                // Resync to a column-1 keyword (NOT the generic
                // `skip_to_next_keyword`): the retired block's indented
                // entries are prose that may contain keyword words, and
                // stopping mid-line would both cascade a misleading
                // "unexpected token" error and drop the following rules
                // from the partial AST.
                p = np.recover_to(is_top_level_keyword)?;
            } else if p.at_keyword(KW_INVARIANT) {
                p = p.parse_invariant()?;
            } else {
                p = p.parse_rule()?;
            }
            p.skip_newlines();
        }

        // M22: `if !self.bailout && !self.at(Type::Eof)` — same.
        if !p.at(Type::Eof) {
            let lit = p.current.literal.clone();
            p = p.errorf(&format!("unexpected token {:?} after last production", lit))?;
        }

        Ok(p)
    }

    /// March body production per `lang-march` R4/R7 and `march-typing`.
    /// Recognises zero or more `<component-kind> <Name>` header lines
    /// optionally followed by the `Edges` block. Component attribute bodies
    /// (`port:`, `expose:`, `composes:`) are consumed at indent-1.
    fn parse_march_body(self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let mut p = self;
        p.skip_newlines();

        loop {
            if p.at(Type::Eof) {
                break;
            }
            if p.at_march_component_start() {
                p = p.parse_march_component()?;
                p.skip_newlines();
                continue;
            }
            if p.at_keyword(KW_EDGES) {
                p = p.parse_march_edges_block()?;
                p.skip_newlines();
                continue;
            }
            // R7 / R6 error recovery: any other content at the body level is
            // unexpected. Record an error tagged with the offending literal
            // and resync to the next recognised body keyword.
            let lit = p.current.literal.clone();
            let kind_disp = p.current.kind;
            p = p.errorf(&format!(
                "unexpected token {} {:?} in .march body (expected component declaration or `Edges`)",
                kind_disp, lit
            ))?;
            p = p.skip_to_next_march_body_keyword()?;
        }
        Ok(p)
    }

    /// Parse a single `<component-kind> <Name>[ extends <Base>]` header line
    /// followed by its indented attribute body. `component` is the generic
    /// fallback kind. The old `: TypeName` suffix is rejected; type/kind now
    /// lives in keyword position.
    fn parse_march_component(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let kind_tok = self.advance();
        let component_kind = ComponentKind::from_literal(&kind_tok.literal);
        let pos = Self::pos_of(&kind_tok);
        let (res, name_opt) = self.expect(Type::Ident);
        self = res?;
        let name = match name_opt {
            Some(t) => t,
            None => return self.skip_to_next_march_body_keyword(),
        };

        if self.at(Type::Colon) {
            let np = self.errorf(
                "component header: `: TypeName` suffix is no longer supported. Place the component kind as the first keyword (e.g. `service MyComponentName` instead of `component MyComponentName : HTTPService`)",
            )?;
            return np.skip_to_next_march_body_keyword();
        }
        let mut extends: Option<String> = None;
        if self.at_keyword(KW_EXTENDS_INLINE) {
            self.advance(); // consume `extends`
            let (res, base_opt) = self.expect(Type::Ident);
            self = res?;
            match base_opt {
                Some(t) => extends = Some(t.literal),
                None => return self.skip_to_next_march_body_keyword(),
            }
            if self.at(Type::Colon) {
                let np = self.errorf(
                    "component header: `: TypeName` suffix is no longer supported. Place the component kind as the first keyword, e.g. `service MyComponent extends Base` instead of `component MyComponent extends Base : HTTPService`",
                )?;
                return np.skip_to_next_march_body_keyword();
            }
        }
        // Anything other than newline/EOF after the header tail is junk.
        if !self.at(Type::Newline) && !self.at(Type::Eof) {
            let lit = self.current.literal.clone();
            let kind_disp = self.current.kind;
            let np = self.errorf(&format!(
                "component header: unexpected trailing token {} {:?}",
                kind_disp, lit
            ))?;
            return np.skip_to_next_march_body_keyword();
        }
        self.consume_newline();

        let mut ports: Vec<String> = Vec::new();
        let mut exposes: Vec<String> = Vec::new();
        let mut composes: Vec<ComponentRef> = Vec::new();
        // Attribute body lines sit at exactly one INDENT (two spaces).
        while self.at(Type::Indent) {
            // Snapshot indent count: more than one INDENT means we've
            // accidentally entered a deeper-nested context; bail to body.
            self.advance(); // consume single INDENT
            if self.at(Type::Indent) {
                // Multi-indent under a component is unexpected in v1.
                self = self.bail_line(
                    "component attribute lines must use exactly one indent (two spaces)",
                )?;
                continue;
            }
            if !self.at(Type::Ident) {
                let lit = self.current.literal.clone();
                let kind_disp = self.current.kind;
                self = self.bail_line(&format!(
                    "expected component attribute key, got {} {:?}",
                    kind_disp, lit
                ))?;
                continue;
            }
            let key_tok = self.advance();
            let key = key_tok.literal.as_str();
            // Expect `:` after the attribute key.
            let (res, colon_opt) = self.expect(Type::Colon);
            self = res?;
            if colon_opt.is_none() {
                self.skip_to_newline();
                self.consume_newline();
                continue;
            }
            // The value is the rest of the line. For `port:` and `expose:`
            // we capture a trimmed token-as-text value. The attribute
            // vocabulary is closed (grammar `component_attr` = port | expose
            // | composes): an unknown key has no home in the `Component` AST
            // node, so tolerating it would silently DROP the line on the
            // next format/write round-trip. Silent data loss is worse than a
            // parse error, so unknown keys get a teaching error naming the
            // supported set; parsing continues (partial AST per R1).
            let value = self.read_text_to_eol().trim().to_string();
            match key {
                "port" => ports.push(value),
                "expose" => exposes.push(value),
                KW_COMPOSES => composes.extend(parse_component_refs(&value)),
                other => {
                    let msg = format!(
                        "component attribute: unknown key {:?} is not a component attribute (supported: `port:`, `expose:`, `composes:`). \
                         The line would be dropped silently on rewrite; move prose like a description into the spec attached to this component, or remove the line",
                        other
                    );
                    self = self.errorf(&msg)?;
                }
            }
            self.consume_newline();
        }

        self.march_components.push(Component {
            name: name.literal,
            component_kind,
            component_type: None,
            extends,
            ports,
            exposes,
            composes,
            pos,
        });
        Ok(self)
    }

    /// Parse the `Edges` block per `lang-march` R7. Each line takes the
    /// form `edge <id>: <from> -[<type>]-> <to>` where `<type>` is exactly
    /// one identifier OR empty. Bidirectional arrows (`<-[..]->`) and
    /// multi-name chains are rejected per R7 `NOT bidirectional` and
    /// `single_name_or_empty`.
    fn parse_march_edges_block(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let _kw = self.advance(); // consume `Edges`
                                  // Tail of the `Edges` line is expected to be just a newline.
        if !self.at(Type::Newline) && !self.at(Type::Eof) {
            self.skip_to_newline();
        }
        self.consume_newline();

        while self.at(Type::Indent) {
            self.advance(); // consume single INDENT
                            // Reject deeper indentation (no continuation lines inside Edges).
            if self.at(Type::Indent) {
                self = self.bail_line("Edges entries must use exactly one indent (two spaces)")?;
                continue;
            }
            match self.parse_march_edge_line() {
                Ok(p) => self = p,
                Err(b) => return Err(b),
            }
        }
        Ok(self)
    }

    /// Parse one `edge <id>: <from> -[<type>]-> <to>` line inside the
    /// `Edges` block. Line-local errors are recorded and the parser resyncs
    /// to the next newline rather than bailing out of the block; this keeps
    /// the partial-AST guarantee intact while still surfacing the offending
    /// shape to the caller.
    /// Parse one edge endpoint: either a bare component identifier
    /// (same-domain ref) or a `$alias.Component` qualified form (cross-domain
    /// ref). Returns `None` when the endpoint is malformed; the caller is
    /// responsible for line skip. The qualified form is stored with its
    /// leading `$` preserved so the formatter can round-trip it.
    fn parse_edge_endpoint(
        mut self,
    ) -> (
        Result<Parser<'a, Active>, Parser<'a, Bailed>>,
        Option<String>,
    ) {
        if self.at(Type::Dollar) {
            self.advance();
            let (res, ident_opt) = self.expect(Type::Ident);
            let s = match res {
                Ok(s) => s,
                Err(b) => return (Err(b), None),
            };
            return match ident_opt {
                Some(t) => (Ok(s), Some(format!("${}", t.literal))),
                None => (Ok(s), None),
            };
        }
        let (res, ident_opt) = self.expect(Type::Ident);
        let s = match res {
            Ok(s) => s,
            Err(b) => return (Err(b), None),
        };
        (Ok(s), ident_opt.map(|t| t.literal))
    }

    fn parse_march_edge_line(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        // `edge` keyword required per R7 `required_edge_id`.
        if !self.at_keyword(KW_EDGE) {
            let lit = self.current.literal.clone();
            let kind_disp = self.current.kind;
            return self.bail_line(&format!(
                "Edges entry must start with `edge`, got {} {:?}",
                kind_disp, lit
            ));
        }
        let edge_tok = self.advance(); // consume `edge`
        let pos = Self::pos_of(&edge_tok);

        // Edge ID.
        let (res, id_opt) = self.expect(Type::Ident);
        let mut p = res?;
        let id = match id_opt {
            Some(t) => t.literal,
            None => {
                p.skip_to_newline();
                p.consume_newline();
                return Ok(p);
            }
        };
        // `:` separator.
        let (res, colon_opt) = p.expect(Type::Colon);
        let mut p = res?;
        if colon_opt.is_none() {
            p.skip_to_newline();
            p.consume_newline();
            return Ok(p);
        }
        // From identifier. Either a bare component name (same-domain) or a
        // qualified `$alias.Component` cross-domain reference.
        let (res, from_opt) = p.parse_edge_endpoint();
        let mut p = res?;
        let from = match from_opt {
            Some(s) => s,
            None => {
                p.skip_to_newline();
                p.consume_newline();
                return Ok(p);
            }
        };

        // R7 `NOT bidirectional`: reject the leading `<` prefix on the arrow
        // before the bracketed type. Lexer treats `<` as `Illegal("<")`.
        if p.at(Type::Illegal) && p.current.literal == "<" {
            return p
                .bail_line("bidirectional arrow `<-[..]->` is not accepted in v1 (lang-march R7)");
        }

        // R7 `arrow_required`: the dash prefix of the arrow. Lexer emits
        // `Illegal("-")` for a bare dash NOT followed by `>`.
        let dash_ok = p.at(Type::Illegal) && p.current.literal == "-";
        if !dash_ok {
            let lit = p.current.literal.clone();
            let kind_disp = p.current.kind;
            return p.bail_line(&format!(
                "edge requires `-[Type]->` arrow form, got {} {:?}",
                kind_disp, lit
            ));
        }
        p.advance(); // consume `-`

        let (res, lb_opt) = p.expect(Type::Lbracket);
        let mut p = res?;
        if lb_opt.is_none() {
            p.skip_to_newline();
            p.consume_newline();
            return Ok(p);
        }

        // Bracket body: either empty (default) or exactly one identifier.
        // Multi-name chains are rejected per R7 `single_name_or_empty`.
        let edge_type: Option<String> = if p.at(Type::Rbracket) {
            None
        } else if p.at(Type::Ident) {
            let name = p.advance().literal;
            // Reject a second identifier inside the brackets (chains).
            if p.at(Type::Ident) {
                return p.bail_line(
                    "edge type bracket accepts exactly one name or empty (lang-march R7 single_name_or_empty)",
                );
            }
            Some(name)
        } else {
            let lit = p.current.literal.clone();
            let kind_disp = p.current.kind;
            return p.bail_line(&format!(
                "edge type bracket: expected IDENT or `]`, got {} {:?}",
                kind_disp, lit
            ));
        };

        let (res, rb_opt) = p.expect(Type::Rbracket);
        let mut p = res?;
        if rb_opt.is_none() {
            p.skip_to_newline();
            p.consume_newline();
            return Ok(p);
        }

        // ARROW token closes the arrow form. The lexer emits ARROW for
        // `->` per R8 `lexer_arrow_token`.
        let (res, arrow_opt) = p.expect(Type::Arrow);
        let mut p = res?;
        if arrow_opt.is_none() {
            p.skip_to_newline();
            p.consume_newline();
            return Ok(p);
        }

        // Destination identifier. Bare component or `$alias.Component`.
        let (res, to_opt) = p.parse_edge_endpoint();
        let mut p = res?;
        let to = match to_opt {
            Some(s) => s,
            None => {
                p.skip_to_newline();
                p.consume_newline();
                return Ok(p);
            }
        };

        // `lang-march` R23 `edge_proof`: optional trailing proof —
        // exactly one of `@file=path[#Symbol|:Method]` (FileRef token)
        // or `note: <text>` (keyword + colon + text-to-EOL). The two
        // variants are modelled as a single sum (`EdgeProof`) so the
        // mutual exclusion is structural rather than asserted across
        // two parallel `Option<String>` fields. `None` leaves the edge
        // unproven — the linter emits `edge-unproven` at warning
        // severity.
        let mut proof: Option<EdgeProof> = None;
        if p.at(Type::FileRef) {
            let tok = p.advance();
            proof = Some(EdgeProof::FileRef(tok.literal));
        } else if p.at(Type::Ident) && p.current.literal == KW_NOTE {
            p.advance(); // consume `note`
            let (res, colon_opt) = p.expect(Type::Colon);
            p = res?;
            if colon_opt.is_none() {
                p.skip_to_newline();
                p.consume_newline();
                return Ok(p);
            }
            // Stop at a trailing `!` so an inline edge-debt annotation is not
            // absorbed into the note text (spec: `note: ... !bypass(...)`).
            let text = p.read_text_to_eol_stop_at_bang().trim().to_string();
            if text.is_empty() {
                return p.bail_line("edge `note:` MUST have a non-empty value");
            }
            proof = Some(EdgeProof::Note(text));
        }

        // mast/3 `edge_debt`: zero-or-more `!<type>[(status)]` annotations
        // appended after the optional proof. The parser stays permissive —
        // out-of-vocab type/status literals are preserved in the AST's
        // `DebtType::Unknown` / `DebtStatus::Unknown` for the linter to
        // reject (`edge-debt/unknown-type`); the parser never rejects on
        // vocabulary. The lexer emits `!`, `(`, `)` as `Illegal` single-char
        // tokens and `bypass` / `dep-inversion` / ... as `Ident`.
        let mut debt: Vec<EdgeDebt> = Vec::new();
        while p.at(Type::Illegal) && p.current.literal == "!" {
            p.advance(); // consume the `!`
                         // The debt type is an IDENT word (e.g. `dep-inversion`).
            if !p.at(Type::Ident) {
                let lit = p.current.literal.clone();
                let kind_disp = p.current.kind;
                return p.bail_line(&format!(
                    "edge debt `!` must be followed by a type word, got {} {:?}",
                    kind_disp, lit
                ));
            }
            let type_word = p.advance().literal;
            let kind = DebtType::from_str_permissive(&type_word);
            // Optional parenthesised status: `(<status>)`.
            let mut status = DebtStatus::Ack;
            if p.at(Type::Illegal) && p.current.literal == "(" {
                p.advance(); // consume `(`
                if !p.at(Type::Ident) {
                    let lit = p.current.literal.clone();
                    let kind_disp = p.current.kind;
                    return p.bail_line(&format!(
                        "edge debt status: expected a status word inside `(...)`, got {} {:?}",
                        kind_disp, lit
                    ));
                }
                let status_word = p.advance().literal;
                status = DebtStatus::from_str_permissive(&status_word);
                if !(p.at(Type::Illegal) && p.current.literal == ")") {
                    let lit = p.current.literal.clone();
                    let kind_disp = p.current.kind;
                    return p.bail_line(&format!(
                        "edge debt status: expected closing `)`, got {} {:?}",
                        kind_disp, lit
                    ));
                }
                p.advance(); // consume `)`
            }
            debt.push(EdgeDebt { kind, status });
        }

        // Trailing junk on the line is recorded but does not invalidate
        // the edge already collected.
        if !p.at(Type::Newline) && !p.at(Type::Eof) {
            let lit = p.current.literal.clone();
            let kind_disp = p.current.kind;
            let np = p.errorf(&format!(
                "edge line: unexpected trailing token {} {:?}",
                kind_disp, lit
            ))?;
            p = np;
            p.skip_to_newline();
        }

        p.consume_newline();

        // mast/3 `edge_debt`: optional `reason:` continuation at the body
        // indent (2 spaces == 2 INDENT tokens, matching the edge line's own
        // `  edge` indent depth). The `reason:` continuation only applies
        // when at least one debt token is present; otherwise a `reason:`
        // line is not part of an edge and is left for body-level recovery.
        //
        // Indent disambiguation with single-token lookahead: an edge line is
        // one indent deep (`  edge`, == 1 INDENT), while a `reason:`
        // continuation is one level deeper (`    reason:`, == 2 INDENT) per
        // the grammar's `indent , indent , "reason"`. After an edge line's
        // newline, the next line presents either:
        //   - 1 INDENT + `edge`/`reason`... → another sibling line, OR
        //   - 2 INDENT + `reason`           → this edge's reason continuation.
        // So when `current` is INDENT and the peeked token is ALSO INDENT we
        // are at a 2-indent continuation. We never speculatively consume the
        // leading INDENT of a sibling edge.
        let mut reason: Option<String> = None;
        if !debt.is_empty() && p.at(Type::Indent) && p.peek_next_token().kind == Type::Indent {
            p.advance(); // consume first INDENT
            p.advance(); // consume second INDENT
            if p.at_keyword(KW_REASON) {
                p.advance(); // consume `reason`
                let (res, colon_opt) = p.expect(Type::Colon);
                p = res?;
                if colon_opt.is_some() {
                    let text = p.read_text_to_eol().trim().to_string();
                    if !text.is_empty() {
                        reason = Some(text);
                    }
                    p.consume_newline();
                }
            }
        }

        p.march_edges.push(EdgeDecl {
            id,
            from,
            to,
            edge_type,
            proof,
            debt,
            reason,
            pos,
        });
        Ok(p)
    }

    /// Body-level error recovery for `.march` files. Skip tokens until we
    /// hit `component` / `Edges` (the body-level keywords) OR a known
    /// preamble block keyword (defensive — shouldn't normally happen post
    /// front-end) OR EOF.
    fn skip_to_next_march_body_keyword(self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        self.recover_to(is_march_body_keyword)
    }

    /// MarchTypes body production per `lang-march` R9 and `march-typing`.
    /// Recognises `EdgeTypes` and `ComponentTypes` blocks with indented
    /// attribute bodies. An `EdgeMixins` block is a parse error in v1.
    fn parse_mtypes_body(self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let mut p = self;
        p.skip_newlines();

        loop {
            if p.at(Type::Eof) {
                break;
            }
            if p.at_keyword(KW_EDGE_TYPES) {
                p = p.parse_mtypes_edge_types_block()?;
                p.skip_newlines();
                continue;
            }
            if p.at_keyword(KW_COMPONENT_TYPES) {
                p = p.parse_mtypes_component_types_block()?;
                p.skip_newlines();
                continue;
            }
            if p.at_keyword(KW_EDGE_MIXINS) {
                // R9 `NOT edge_mixins_block`: dropped from v1 entirely.
                let np = p.errorf("`EdgeMixins` block is not accepted in v1 (lang-march R9)")?;
                p = np;
                p.advance(); // step past the `EdgeMixins` keyword
                p = p.skip_to_next_mtypes_body_keyword()?;
                continue;
            }
            let lit = p.current.literal.clone();
            let kind_disp = p.current.kind;
            p = p.errorf(&format!(
                "unexpected token {} {:?} in .mtypes body (expected `EdgeTypes` or `ComponentTypes`)",
                kind_disp, lit
            ))?;
            p = p.skip_to_next_mtypes_body_keyword()?;
        }
        Ok(p)
    }

    fn parse_mtypes_component_types_block(
        mut self,
    ) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let _kw = self.advance(); // consume `ComponentTypes`
        if !self.at(Type::Newline) && !self.at(Type::Eof) {
            self.skip_to_newline();
        }
        self.consume_newline();

        /// In-flight `component-type <name>` entry. Attribute lines extend this
        /// pending declaration until the next header commits it to the parser
        /// accumulator.
        struct PendingEntry {
            name: ComponentKind,
            attrs: Vec<(String, String)>,
            pos: Pos,
        }
        let mut pending: Option<PendingEntry> = None;
        loop {
            if !self.at(Type::Indent) {
                break;
            }
            self.advance(); // 1st INDENT
            if self.at(Type::Indent) {
                self.advance(); // 2nd INDENT
                if pending.is_none() {
                    self = self.bail_line(
                        "component-type attribute line before any `component-type <name>` header",
                    )?;
                    continue;
                }
                if !self.at(Type::Ident) {
                    let lit = self.current.literal.clone();
                    let kind_disp = self.current.kind;
                    self = self.bail_line(&format!(
                        "component-type attribute key required, got {} {:?}",
                        kind_disp, lit
                    ))?;
                    continue;
                }
                let key = self.advance().literal;
                let (res, colon_opt) = self.expect(Type::Colon);
                self = res?;
                if colon_opt.is_none() {
                    self.skip_to_newline();
                    self.consume_newline();
                    continue;
                }
                let value = self.read_text_to_eol().trim().to_string();
                if let Some(ref mut entry) = pending {
                    entry.attrs.push((key, value));
                }
                self.consume_newline();
                continue;
            }
            if let Some(entry) = pending.take() {
                self.mtypes_component_types.push(ComponentTypeDecl {
                    name: entry.name,
                    attrs: entry.attrs,
                    pos: entry.pos,
                });
            }
            if !self.at_keyword(KW_COMPONENT_TYPE_ENTRY) {
                let lit = self.current.literal.clone();
                let kind_disp = self.current.kind;
                self = self.bail_line(&format!(
                    "ComponentTypes entry must start with `component-type`, got {} {:?}",
                    kind_disp, lit
                ))?;
                continue;
            }
            let entry_tok = self.advance();
            let pos = Self::pos_of(&entry_tok);
            let (res, name_opt) = self.expect(Type::Ident);
            self = res?;
            let name = match name_opt {
                Some(t) => ComponentKind::from_literal(&t.literal),
                None => {
                    self.skip_to_newline();
                    self.consume_newline();
                    continue;
                }
            };
            if !self.at(Type::Newline) && !self.at(Type::Eof) {
                self.skip_to_newline();
            }
            self.consume_newline();
            pending = Some(PendingEntry {
                name,
                attrs: Vec::new(),
                pos,
            });
        }
        if let Some(entry) = pending.take() {
            self.mtypes_component_types.push(ComponentTypeDecl {
                name: entry.name,
                attrs: entry.attrs,
                pos: entry.pos,
            });
        }
        Ok(self)
    }

    /// Parse the `EdgeTypes` block per R9. Each entry starts with the
    /// `edge-type <name>` header at indent-1; its indented attribute body
    /// sits at indent-2 (`<key>: <value>` pairs accumulated verbatim).
    ///
    /// Implementation: each iteration consumes exactly one leading INDENT
    /// and then peeks the next token to decide whether the line is an
    /// `edge-type` header (next-token kind = `edge-type` IDENT, i.e. one
    /// indent) or an attribute line for the previously-opened entry
    /// (next-token kind = INDENT, i.e. two indents total).
    fn parse_mtypes_edge_types_block(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let _kw = self.advance(); // consume `EdgeTypes`
        if !self.at(Type::Newline) && !self.at(Type::Eof) {
            self.skip_to_newline();
        }
        self.consume_newline();

        // Iterate indented lines, threading the optional in-progress
        // entry through each iteration. `PendingEntry` is named (not a
        // tuple) so clippy's `type_complexity` lint does not fire on the
        // `Option<...>` declaration.
        struct PendingEntry {
            name: String,
            attrs: Vec<(String, String)>,
            pos: Pos,
        }
        let mut pending: Option<PendingEntry> = None;
        loop {
            if !self.at(Type::Indent) {
                break;
            }
            self.advance(); // 1st INDENT
            if self.at(Type::Indent) {
                // Two INDENTs — attribute line for the pending entry.
                self.advance(); // 2nd INDENT
                if pending.is_none() {
                    self = self.bail_line(
                        "edge-type attribute line before any `edge-type <name>` header",
                    )?;
                    continue;
                }
                if !self.at(Type::Ident) {
                    let lit = self.current.literal.clone();
                    let kind_disp = self.current.kind;
                    self = self.bail_line(&format!(
                        "edge-type attribute key required, got {} {:?}",
                        kind_disp, lit
                    ))?;
                    continue;
                }
                let key = self.advance().literal;
                let (res, colon_opt) = self.expect(Type::Colon);
                self = res?;
                if colon_opt.is_none() {
                    self.skip_to_newline();
                    self.consume_newline();
                    continue;
                }
                let value = self.read_text_to_eol().trim().to_string();
                if let Some(ref mut entry) = pending {
                    entry.attrs.push((key, value));
                }
                self.consume_newline();
                continue;
            }
            // Exactly one INDENT — entry header line. Commit any
            // in-progress entry first.
            if let Some(entry) = pending.take() {
                self.mtypes_edge_types.push(EdgeTypeDecl {
                    name: entry.name,
                    attrs: entry.attrs,
                    pos: entry.pos,
                });
            }
            if !self.at_keyword(KW_EDGE_TYPE_ENTRY) {
                let lit = self.current.literal.clone();
                let kind_disp = self.current.kind;
                self = self.bail_line(&format!(
                    "EdgeTypes entry must start with `edge-type`, got {} {:?}",
                    kind_disp, lit
                ))?;
                continue;
            }
            let entry_tok = self.advance(); // consume `edge-type`
            let pos = Self::pos_of(&entry_tok);
            let (res, name_opt) = self.expect(Type::Ident);
            self = res?;
            let name = match name_opt {
                Some(t) => t.literal,
                None => {
                    self.skip_to_newline();
                    self.consume_newline();
                    continue;
                }
            };
            if !self.at(Type::Newline) && !self.at(Type::Eof) {
                self.skip_to_newline();
            }
            self.consume_newline();
            pending = Some(PendingEntry {
                name,
                attrs: Vec::new(),
                pos,
            });
        }
        // Final commit.
        if let Some(entry) = pending.take() {
            self.mtypes_edge_types.push(EdgeTypeDecl {
                name: entry.name,
                attrs: entry.attrs,
                pos: entry.pos,
            });
        }
        Ok(self)
    }

    /// Body-level error recovery for `.mtypes` files. Skip tokens until we
    /// hit `EdgeTypes` (the only body-level keyword in v1), a known preamble
    /// block keyword, or EOF.
    fn skip_to_next_mtypes_body_keyword(self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        self.recover_to(is_mtypes_body_keyword)
    }

    fn parse_header_fields(
        mut self,
        kind: FileKind,
    ) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        loop {
            self.skip_newlines();

            if self.at(Type::Eof) {
                return Ok(self);
            }

            // Indented header-shaped line before any block
            if self.at(Type::Indent) {
                while self.at(Type::Indent) {
                    self.advance();
                }
                if self.at(Type::Ident) {
                    self = self.bail_line("header field MUST NOT be indented")?;
                    continue;
                }
                return Ok(self);
            }

            if self.at(Type::Colon) {
                self = self.bail_line("header line MUST NOT start with ':'")?;
                continue;
            }

            if !self.at(Type::Ident) {
                return Ok(self);
            }

            if HEADER_TERMINATORS.contains(&self.current.literal.as_str())
                // For `.march`, body declarations can start with any component-kind
                // identifier, not just a fixed keyword. A same-line two-ident
                // sequence marks the phase boundary from shared headers to L6 body.
                || (kind == FileKind::March && self.at_march_component_start())
            {
                return Ok(self);
            }

            let key_tok = self.advance();

            if !self.at(Type::Colon) {
                let msg = format!("header field {:?} MUST be followed by ':'", key_tok.literal);
                self = self.bail_line(&msg)?;
                continue;
            }
            self.advance(); // consume COLON

            // A header field value may be an inline value on the same line
            // (`key: inline value`) OR a `|`-prefixed pipe block on the
            // following lines (`key:` then `  | body line` lines). The pipe
            // form is the canonical multi-line escape hatch for extension
            // fields such as `design:` or `plan:`. Core header fields
            // (`lang:`, `spec:`, `title:`, `status:`, `version:`, `extends:`)
            // do NOT accept pipe blocks — they are always single-line values;
            // a pipe block on a core field is an error (handled below by the
            // empty-value guard, which fires because `read_text_to_eol` returns
            // empty for a bare `key:` with no inline text).
            let (value, multiline) = if self.at_pipe_block() {
                // `key:` followed immediately by Newline + PipeString — pipe
                // block body.  Captures the verbatim joined body from the
                // lexer; `multiline: true` signals the formatter to re-emit
                // `| ` framing on round-trip.
                (self.take_pipe_block(), true)
            } else if self.at(Type::Newline) || self.at(Type::Eof) {
                let msg = format!(
                    "header field {:?} MUST have a non-empty value",
                    key_tok.literal
                );
                let mut np = self.errorf(&msg)?;
                np.consume_newline();
                self = np;
                continue;
            } else {
                (self.read_text_to_eol().trim().to_string(), false)
            };

            if value.is_empty() {
                let msg = format!(
                    "header field {:?} MUST have a non-empty value",
                    key_tok.literal
                );
                let mut np = self.errorf(&msg)?;
                np.consume_newline();
                self = np;
                continue;
            }

            let hf = HeaderField {
                key: key_tok.literal.clone(),
                value: value.clone(),
                pos: Self::pos_of(&key_tok),
                multiline,
                key_range: Self::range_of(&key_tok),
            };
            self.spec_file.header_fields.push(hf);

            match key_tok.literal.as_str() {
                KW_LANG => {
                    self.spec_file.lang = value;
                    self.spec_file.lang_pos = Self::pos_of(&key_tok);
                }
                KW_SPEC => {
                    // §8.1: parser is permissive — wrap any literal verbatim.
                    // Validation lives at lint time (or via schema/spec-ref
                    // for downstream usages of the spec ID).
                    self.spec_file.spec_id = mast_lang_ast::SpecId::new(value);
                    self.spec_file.spec_id_pos = Self::pos_of(&key_tok);
                }
                KW_TITLE => {
                    self.spec_file.spec_title = value;
                }
                KW_STATUS => {
                    // Per §8.1: parser must NOT silently coerce. `from_literal`
                    // maps known values to the typed variant and preserves
                    // anything else in `Lifecycle::Unknown(literal)` so the
                    // lint validator can flag it.
                    self.spec_file.status = Lifecycle::from_literal(&value);
                    self.spec_file.status_pos = Self::pos_of(&key_tok);
                }
                KW_VERSION => {
                    self.spec_file.version_pos = Self::pos_of(&key_tok);
                    match value.parse::<u32>() {
                        Ok(n) => {
                            self.spec_file.version = Some(n);
                        }
                        Err(e) => {
                            self = self
                                .errorf(&format!("invalid version integer {:?}: {}", value, e))?;
                        }
                    }
                }
                KW_EXTENDS => {
                    // Seed an empty clause so `parse_extends_value` can populate
                    // `spec_id` / `min_version` without needing to thread state.
                    self.spec_file.extends = Some(mast_lang_ast::ExtendsClause {
                        pos: Self::pos_of(&key_tok),
                        ..Default::default()
                    });
                    self = self.parse_extends_value(&value)?;
                }
                _ => {}
            }

            self.consume_newline();
        }
    }

    fn parse_extends_value(
        mut self,
        value: &str,
    ) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let trimmed = value.trim();
        // Match: identifier or identifier >= integer
        // Spec IDs: [a-z][a-z0-9-]*
        let re_parts: Vec<&str> = trimmed.splitn(2, ">=").collect();
        let id_part = re_parts[0].trim();
        // §8.1: spec-id well-formedness check at parse-time is permissive of
        // grammar-level shape only; full validation lives in lint validators.
        // Note this allows `[a-z][a-zA-Z0-9-]*` because the parser pre-M30
        // matched alphanumeric (case-insensitive); the lint side enforces the
        // narrower `[a-z][a-z0-9-]*` predicate.
        if id_part.is_empty()
            || !id_part
                .chars()
                .next()
                .map(|c| c.is_ascii_lowercase())
                .unwrap_or(false)
            || id_part
                .chars()
                .any(|c| !c.is_ascii_alphanumeric() && c != '-')
        {
            return self.errorf(&format!(
                "invalid extends value {:?}: expected `ident` or `ident >= N`",
                value
            ));
        }
        // `parse_extends_value` is only reachable after the `KW_EXTENDS` arm
        // in `parse_header_fields` seeded `Some(ExtendsClause { pos, .. })`,
        // so unwrapping `extends` here is a structural guarantee, not a hope.
        let clause = self
            .spec_file
            .extends
            .as_mut()
            .expect("extends clause seeded by KW_EXTENDS arm before parse_extends_value");
        clause.spec_id = mast_lang_ast::SpecId::from(id_part);
        if re_parts.len() == 1 {
            return Ok(self);
        }
        let ver_part = re_parts[1].trim();
        match ver_part.parse::<u32>() {
            Ok(n) => {
                clause.min_version = Some(n);
                Ok(self)
            }
            Err(e) => self.errorf(&format!(
                "invalid extends version integer {:?}: {}",
                ver_part, e
            )),
        }
    }

    fn classify_anchor(file_ref: &str) -> mast_lang_ast::AnchorKind {
        use mast_lang_ast::AnchorKind;
        let path = mast_lang_ast::file_ref_path(file_ref);
        let filename = path.rsplit('/').next().unwrap_or(path);
        if path.ends_with("-design.md") {
            AnchorKind::Design
        } else if path.ends_with("-plan.md") {
            AnchorKind::Plan
        } else if matches!(
            filename,
            "AGENTS.md" | "CLAUDE.md" | "copilot-instructions.md" | ".cursorrules"
        ) {
            AnchorKind::Context
        } else if filename == "SKILL.md" {
            AnchorKind::Skill
        } else if path.ends_with(".md") || path.ends_with(".txt") {
            AnchorKind::Doc
        } else {
            AnchorKind::Code
        }
    }

    fn file_ref_method(file_ref: &str) -> String {
        let s = file_ref.strip_prefix("@file=").unwrap_or(file_ref);
        if let Some(idx) = s.find(':') {
            return s[idx + 1..].to_string();
        }
        if let Some(idx) = s.find('#') {
            return s[idx + 1..].to_string();
        }
        String::new()
    }

    fn parse_ref_entries(
        mut self,
    ) -> (
        Result<Parser<'a, Active>, Parser<'a, Bailed>>,
        Vec<RefEntry>,
    ) {
        let mut entries = Vec::new();
        while self.at(Type::Indent) {
            self.advance(); // consume INDENT
            if !self.at(Type::Dollar) {
                let msg = format!(
                    "expected '$' symbol declaration, got {} {:?}",
                    self.current.kind, self.current.literal
                );
                let res = self.errorf(&msg);
                let s2 = match res {
                    Ok(s) => s,
                    Err(b) => return (Err(b), entries),
                };
                let res2 = s2.skip_to_next_keyword();
                return (res2, entries);
            }
            self.advance(); // consume $
            let (res, name_opt) = self.expect(Type::Ident);
            let s2 = match res {
                Ok(s) => s,
                Err(b) => return (Err(b), entries),
            };
            let name = match name_opt {
                Some(t) => t,
                None => {
                    let res = s2.skip_to_next_keyword();
                    return (res, entries);
                }
            };
            let (res, ref_opt) = s2.expect(Type::FileRef);
            let mut s3 = match res {
                Ok(s) => s,
                Err(b) => return (Err(b), entries),
            };
            let ref_tok = match ref_opt {
                Some(t) => t,
                None => {
                    let res = s3.skip_to_next_keyword();
                    return (res, entries);
                }
            };
            let anchor_kind = Self::classify_anchor(&ref_tok.literal);
            entries.push(RefEntry {
                symbol: name.literal.clone(),
                file_ref: ref_tok.literal.clone(),
                method: Self::file_ref_method(&ref_tok.literal),
                anchor_kind,
                pos: Self::pos_of(&name),
                symbol_range: Self::range_of(&name),
            });
            s3.consume_newline();
            self = s3;
        }
        (Ok(self), entries)
    }

    fn parse_ref_block(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let tok = self.advance(); // consume "References"
        self.spec_file.references_pos = Self::pos_of(&tok);
        self.consume_newline();
        let (res, entries) = self.parse_ref_entries();
        let mut s = res?;
        s.spec_file.references = entries;
        Ok(s)
    }

    fn parse_targets_block(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let tok = self.advance(); // consume "Targets"
        self.spec_file.targets_pos = Self::pos_of(&tok);
        self.consume_newline();
        let (res, entries) = self.parse_ref_entries();
        let mut s = res?;
        s.spec_file.targets = entries;
        Ok(s)
    }

    /// Parse one `uses { kind:name, ... } from <spec-id>` line per
    /// `lang-march` R24 `uses_statement`. Line-level statement (not a
    /// block); appears between the header and any preamble blocks (the
    /// formatter canonicalises position to the top of the preamble area).
    /// On any malformed shape, emits the parse error and skips to the next
    /// line — subsequent `uses` lines continue to parse.
    fn parse_uses_statement(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let uses_tok = self.advance(); // consume `uses`
        let pos = Self::pos_of(&uses_tok);

        let (res, lb_opt) = self.expect(Type::Lbrace);
        let mut p = res?;
        if lb_opt.is_none() {
            p.skip_to_newline();
            p.consume_newline();
            return Ok(p);
        }

        // Parse comma-separated `kind:name` entries until `}`. Per the
        // grammar `uses_entries = uses_entry , { "," , uses_entry }`, an
        // empty list is a parse error and each subsequent entry MUST be
        // preceded by a comma. A trailing comma after the last entry is
        // tolerated.
        let mut entries: Vec<UsesEntry> = Vec::new();
        loop {
            if p.at(Type::Rbrace) {
                if entries.is_empty() {
                    let np = p.errorf(
                        "uses statement: entry list must not be empty (uses_entries requires at least one kind:name)",
                    )?;
                    p = np;
                    p.skip_to_newline();
                    p.consume_newline();
                    return Ok(p);
                }
                break;
            }
            // Kind identifier.
            let (res, kind_opt) = p.expect(Type::Ident);
            p = res?;
            let kind_tok = match kind_opt {
                Some(t) => t,
                None => {
                    p.skip_to_newline();
                    p.consume_newline();
                    return Ok(p);
                }
            };
            let (res, colon_opt) = p.expect(Type::Colon);
            p = res?;
            if colon_opt.is_none() {
                p.skip_to_newline();
                p.consume_newline();
                return Ok(p);
            }
            // Name identifier — or an Integer for `rule:R<n>`-style refs
            // where the lexer would still emit IDENT for the `R<n>` literal.
            let (res, name_opt) = p.expect(Type::Ident);
            p = res?;
            let name_tok = match name_opt {
                Some(t) => t,
                None => {
                    p.skip_to_newline();
                    p.consume_newline();
                    return Ok(p);
                }
            };
            entries.push(UsesEntry {
                kind: UsesKind::from_literal(&kind_tok.literal),
                name: name_tok.literal.clone(),
                pos: Self::pos_of(&kind_tok),
            });
            // After an entry, the next token MUST be `}` (closing) or a
            // comma. Any other token is a parse error per the grammar's
            // `uses_entries = uses_entry , { "," , uses_entry }`. A
            // trailing comma is tolerated (the loop re-checks `Rbrace`
            // at the top).
            if p.at(Type::Rbrace) {
                break;
            }
            if p.at(Type::Illegal) && p.current.literal == "," {
                p.advance();
                continue;
            }
            let msg = format!(
                "uses statement: expected `,` or `}}` after entry, got {} {:?}",
                p.current.kind, p.current.literal
            );
            return p.bail_line(&msg);
        }
        let (res, _rb) = p.expect(Type::Rbrace);
        let mut p = res?;

        // `from <spec-id>`.
        if !(p.at(Type::Ident) && p.current.literal == KW_FROM) {
            let msg = format!(
                "uses statement: expected `from`, got {} {:?}",
                p.current.kind, p.current.literal
            );
            return p.bail_line(&msg);
        }
        p.advance(); // consume `from`
        let (res, from_opt) = p.expect(Type::Ident);
        let mut p = res?;
        let from_tok = match from_opt {
            Some(t) => t,
            None => {
                p.skip_to_newline();
                p.consume_newline();
                return Ok(p);
            }
        };

        // Trailing junk on the line is recorded and skipped.
        if !p.at(Type::Newline) && !p.at(Type::Eof) {
            let msg = format!(
                "uses statement: unexpected trailing token {} {:?}",
                p.current.kind, p.current.literal
            );
            let np = p.errorf(&msg)?;
            p = np;
            p.skip_to_newline();
        }

        p.spec_file.uses.push(UsesStatement {
            entries,
            from: from_tok.literal,
            pos,
        });
        p.consume_newline();
        Ok(p)
    }

    fn parse_depends_block(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let tok = self.advance(); // consume "Depends"
        self.spec_file.depends_pos = Self::pos_of(&tok);
        let (res, _on_tok) = self.expect_keyword(KW_ON);
        let mut p = res?;
        p.consume_newline();
        while p.at(Type::Indent) {
            p.advance(); // consume INDENT
            let (res, id_opt) = p.expect(Type::Ident);
            let p2 = res?;
            let id = match id_opt {
                Some(t) => t,
                None => return p2.skip_to_next_keyword(),
            };
            let (res, gte_opt) = p2.expect(Type::Gte);
            let p3 = res?;
            if gte_opt.is_none() {
                return p3.skip_to_next_keyword();
            }
            let (res, ver_opt) = p3.expect(Type::Integer);
            let p4 = res?;
            let ver = match ver_opt {
                Some(t) => t,
                None => return p4.skip_to_next_keyword(),
            };
            let n: u32 = match ver.literal.parse() {
                Ok(v) => v,
                Err(e) => {
                    let p5 =
                        p4.errorf(&format!("invalid version integer {:?}: {}", ver.literal, e))?;
                    return p5.skip_to_next_keyword();
                }
            };
            p = p4;
            p.spec_file.deps.push(Dependency {
                spec_id: mast_lang_ast::SpecId::from(id.literal.clone()),
                min_version: n,
                pos: Self::pos_of(&id),
                spec_id_range: Self::range_of(&id),
            });
            p.consume_newline();
        }
        Ok(p)
    }

    fn parse_define_block(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let tok = self.advance(); // consume "Define"
        self.spec_file.define_pos = Self::pos_of(&tok);
        self.consume_newline();
        while self.at(Type::Indent) {
            self.advance(); // consume 1st INDENT

            // Migration error (lang-parser R18): continuation lines are retired in
            // mast/3. Emit an error whose message names both `| block` and `mast/3`
            // so tooling can surface a migration hint. The continuation text has
            // already been consumed by `read_continuation`; parsing continues to
            // preserve a partial AST (lang-parser R18 `MUST partial_ast`).
            if let Some((pos, _text)) = self.read_continuation() {
                self.errorf_at(
                    pos,
                    "continuation line not allowed in mast/3 — use a | block for multi-line values",
                );
                if self.errors.len() >= MAX_ERRORS {
                    return Err(self.into_bailed());
                }
                continue;
            }

            let (res, name_opt) = self.expect(Type::Ident);
            self = res?;
            let name = match name_opt {
                Some(t) => t,
                None => return self.skip_to_next_keyword(),
            };
            let (res, colon_opt) = self.expect(Type::Colon);
            self = res?;
            if colon_opt.is_none() {
                return self.skip_to_next_keyword();
            }
            let (value, multiline) = if self.at(Type::FileRef) {
                (self.advance().literal, false)
            } else {
                // `|`-block bodies (verbatim, one PIPE_STRING token, tagged
                // multiline so the formatter re-emits `| ` framing) and inline
                // text share the one pipe-or-inline seam.
                self.pipe_or(|p| p.read_text_to_eol())
            };
            self.spec_file.defines.push(DefineEntry {
                name: name.literal.clone(),
                value,
                pos: Self::pos_of(&name),
                multiline,
                name_range: Self::range_of(&name),
            });
            self.consume_newline();
        }
        Ok(self)
    }

    fn parse_boundary_block(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let tok = self.advance(); // consume "Boundary"
        self.spec_file.boundary_pos = Self::pos_of(&tok);
        self.consume_newline();
        while self.at(Type::Indent) {
            self.advance(); // consume 1st INDENT

            // Migration error (lang-parser R18): continuation lines are retired in
            // mast/3. Emit an error whose message names both `| block` and `mast/3`
            // so tooling can surface a migration hint.
            if let Some((pos, _text)) = self.read_continuation() {
                self.errorf_at(
                    pos,
                    "continuation line not allowed in mast/3 — use a | block for multi-line values",
                );
                if self.errors.len() >= MAX_ERRORS {
                    return Err(self.into_bailed());
                }
                continue;
            }

            if !self.at(Type::Ident) {
                let msg = format!("expected boundary direction, got {}", self.current.kind);
                let p = self.errorf(&msg)?;
                return p.skip_to_next_keyword();
            }
            let dir_tok = self.advance();
            let (res, colon_opt) = self.expect(Type::Colon);
            self = res?;
            if colon_opt.is_none() {
                return self.skip_to_next_keyword();
            }
            // H5 fix: pipe block body is captured verbatim and the entry is
            // tagged multiline so the formatter re-emits the pipe block markers on
            // round-trip. Pre-fix the lexer's literal flowed through
            // `read_text_to_eol` and the formatter dropped the markers,
            // producing UNPARSEABLE output. Both arms go through `pipe_or`.
            let (text, multiline) = self.pipe_or(|p| p.read_text_to_eol());
            // Preserve the raw token literal in `Direction::Unknown(...)` so
            // the linter can flag invalid directions. Silently coercing to
            // `Direction::In` would erase the bad-input information the
            // validator needs (synthesis-notes.md §8.1).
            let direction = Direction::from_literal(&dir_tok.literal);
            self.spec_file.boundary.push(BoundaryEntry {
                direction,
                text,
                pos: Self::pos_of(&dir_tok),
                multiline,
                entry_range: Self::range_of(&dir_tok),
            });
            self.consume_newline();
        }
        Ok(self)
    }

    /// `gov-constitution` R4/R5/R7/R9: parse a `Tiers` preamble block.
    ///
    /// Grammar:
    /// ```ebnf
    /// tiers_block = "Tiers" , newline ,
    ///               indent , tier_entry , newline ,
    ///               { indent , tier_entry , newline } ;
    /// tier_entry  = identifier , ":" , tier_value ;
    /// tier_value  = wildcard | rule_list | additive_list ;
    /// ```
    ///
    /// The value after the colon is parsed into a structured `TierValue`
    /// enum at parse time via `TierValue::parse`. Entries that fail to
    /// parse record a `ParseError` and are skipped (R9 `partial_ast`).
    fn parse_tiers_block(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let kw_tok = self.advance(); // consume "Tiers"
        let block_pos = Self::pos_of(&kw_tok);
        self.consume_newline();

        let mut entries: Vec<TierEntry> = Vec::new();

        while self.at(Type::Indent) {
            self.advance(); // consume single INDENT (2 spaces)

            // Double-indent (4 spaces) is not valid here — Tiers entries live
            // at exactly one indent.  Recover by skipping to the next line.
            if self.at(Type::Indent) {
                self.errorf_at_current(
                    "Tiers entry must use exactly one indent (two spaces); \
                     got extra indent",
                );
                if self.errors.len() >= MAX_ERRORS {
                    self.spec_file.tiers = Some(TiersBlock {
                        entries,
                        pos: block_pos,
                    });
                    return Err(self.into_bailed());
                }
                self.skip_to_newline();
                self.consume_newline();
                continue;
            }

            // Entry name must be an identifier.
            if !self.at(Type::Ident) {
                let msg = format!("expected tier name (identifier), got {}", self.current.kind);
                self.errorf_at_current(&msg);
                if self.errors.len() >= MAX_ERRORS {
                    self.spec_file.tiers = Some(TiersBlock {
                        entries,
                        pos: block_pos,
                    });
                    return Err(self.into_bailed());
                }
                self.skip_to_newline();
                self.consume_newline();
                continue;
            }

            let name_tok = self.advance(); // consume identifier
            let entry_pos = Self::pos_of(&name_tok);
            let name = name_tok.literal.clone();

            // Colon separator is required.
            if !self.at(Type::Colon) {
                let msg = format!(
                    "expected ':' after tier name \"{}\", got {}",
                    name, self.current.kind
                );
                self.errorf_at_current(&msg);
                if self.errors.len() >= MAX_ERRORS {
                    self.spec_file.tiers = Some(TiersBlock {
                        entries,
                        pos: block_pos,
                    });
                    return Err(self.into_bailed());
                }
                self.skip_to_newline();
                self.consume_newline();
                continue;
            }
            self.advance(); // consume ':'

            // Read everything to end-of-line and parse into a structured TierValue.
            let raw = self.read_text_to_eol();
            let trimmed = raw.trim();

            // Empty value after the colon is a parse error (R9 recovery).
            if trimmed.is_empty() {
                self.errorf_at_current(format!(
                    "tier \"{}\" has no value; expected rule pattern after ':'",
                    name
                ));
                if self.errors.len() >= MAX_ERRORS {
                    self.spec_file.tiers = Some(TiersBlock {
                        entries,
                        pos: block_pos,
                    });
                    return Err(self.into_bailed());
                }
                self.consume_newline();
                continue;
            }

            // Parse into structured TierValue; on failure record error and skip.
            let value = match TierValue::parse(trimmed) {
                Some(v) => v,
                None => {
                    self.errorf_at_current(format!(
                        "tier \"{}\" has invalid value {:?}; expected R*, R<n>,... or <name> + R<n>,...",
                        name, trimmed
                    ));
                    if self.errors.len() >= MAX_ERRORS {
                        self.spec_file.tiers = Some(TiersBlock {
                            entries,
                            pos: block_pos,
                        });
                        return Err(self.into_bailed());
                    }
                    self.consume_newline();
                    continue;
                }
            };

            entries.push(TierEntry {
                name,
                value,
                pos: entry_pos,
            });
            self.consume_newline();
        }

        // Store the block even if no entries parsed (allows duplicate-block
        // detection and partial-AST IDE integration).
        self.spec_file.tiers = Some(TiersBlock {
            entries,
            pos: block_pos,
        });

        Ok(self)
    }

    /// Parse a mast/3 `Compliance <constitution>` block (PR6a).
    ///
    /// ```text
    /// Compliance <constitution>
    ///   enforces: <tier>            (optional — its presence selects the variant)
    ///   certified: yes | R1, R2     (`.mspec` shorthand `yes` or explicit list)
    ///   pending: R3                 (`.march` only)
    ///   waive: R4 "justification"   (`.march` only; bare `waive:` is a parse error)
    /// ```
    ///
    /// Variant selection (structural, not semantic — full governance binding is
    /// PR6b): the presence of an `enforces:` entry produces
    /// [`ComplianceAttr::MarchEnforcement`]; otherwise
    /// [`ComplianceAttr::MspecCertification`]. A `waive:` entry WITHOUT a quoted
    /// justification is a parse error — the type cannot hold it.
    fn parse_compliance_block(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let kw_tok = self.advance(); // consume "Compliance"
        let block_pos = Self::pos_of(&kw_tok);

        // Constitution ID is the IDENT after the keyword.
        let constitution = if self.at(Type::Ident) {
            let tok = self.advance();
            tok.literal.clone()
        } else {
            self.errorf_at_current(format!(
                "expected constitution id after \"Compliance\", got {}",
                self.current.kind
            ));
            if self.errors.len() >= MAX_ERRORS {
                return Err(self.into_bailed());
            }
            self.skip_to_newline();
            String::new()
        };
        self.consume_newline();

        // Accumulate the indented attribute entries. `enforces` presence selects
        // the variant after the loop.
        let mut tier: Option<String> = None;
        let mut certified_yes = false;
        let mut certified: Vec<RuleId> = Vec::new();
        let mut pending: Vec<RuleId> = Vec::new();
        let mut waived: Vec<(RuleId, String)> = Vec::new();

        while self.at(Type::Indent) {
            self.advance(); // consume single INDENT (2 spaces)

            // Attribute key must be an identifier.
            if !self.at(Type::Ident) {
                self.errorf_at_current(format!(
                    "expected Compliance attribute key (identifier), got {}",
                    self.current.kind
                ));
                if self.errors.len() >= MAX_ERRORS {
                    return Err(self.into_bailed());
                }
                self.skip_to_newline();
                self.consume_newline();
                continue;
            }
            let key_tok = self.advance();
            let key = key_tok.literal.clone();

            // Colon separator is required.
            if !self.at(Type::Colon) {
                self.errorf_at_current(format!(
                    "expected ':' after Compliance attribute \"{}\", got {}",
                    key, self.current.kind
                ));
                if self.errors.len() >= MAX_ERRORS {
                    return Err(self.into_bailed());
                }
                self.skip_to_newline();
                self.consume_newline();
                continue;
            }
            self.advance(); // consume ':'

            let raw = self.read_text_to_eol();
            let value = raw.trim().to_string();

            match key.as_str() {
                KW_ENFORCES => {
                    tier = Some(value);
                }
                KW_CERTIFIED => {
                    if value == "yes" {
                        certified_yes = true;
                    } else {
                        certified.extend(
                            mast_lang_ast::parse_rule_id_list(&value)
                                .into_iter()
                                .map(RuleId::new),
                        );
                    }
                }
                KW_PENDING => {
                    pending.extend(
                        mast_lang_ast::parse_rule_id_list(&value)
                            .into_iter()
                            .map(RuleId::new),
                    );
                }
                KW_WAIVE => {
                    // A `waive:` entry REQUIRES a quoted justification — the
                    // `(RuleId, String)` pair cannot hold a missing reason.
                    let (rules_part, justification) =
                        mast_lang_ast::strip_waive_justification(&value);
                    match justification {
                        Some(just) => {
                            for rid in mast_lang_ast::parse_rule_id_list(rules_part) {
                                waived.push((RuleId::new(rid), just.clone()));
                            }
                        }
                        None => {
                            self.errorf_at_current(format!(
                                "waive entry {:?} requires a quoted justification string",
                                value
                            ));
                            if self.errors.len() >= MAX_ERRORS {
                                return Err(self.into_bailed());
                            }
                        }
                    }
                }
                other => {
                    self.errorf_at_current(format!(
                        "unknown Compliance attribute {:?}; expected enforces, certified, pending, or waive",
                        other
                    ));
                    if self.errors.len() >= MAX_ERRORS {
                        return Err(self.into_bailed());
                    }
                }
            }
            self.consume_newline();
        }

        // Variant selection: presence of `enforces:` -> MarchEnforcement,
        // otherwise MspecCertification. For the `.mspec` form, `certified: yes`
        // selects the `MspecCert::All` arm (which structurally cannot carry
        // pending/waive); any explicit per-rule entry selects `PerRule`.
        let attr = match tier {
            Some(tier) => ComplianceAttr::MarchEnforcement {
                tier,
                certified,
                pending,
                waived,
            },
            None => {
                let cert = if certified_yes {
                    // `certified: yes` selects the blanket `All` arm, which
                    // structurally cannot carry per-rule sets. If the block ALSO
                    // declared explicit `certified: R..`, `pending:`, or `waive:`
                    // lines, those would be silently dropped onto `All` — an R4
                    // `no_silent_drop` violation. Surface a diagnostic instead of
                    // discarding the conflicting input (the linter then rejects).
                    if !certified.is_empty() || !pending.is_empty() || !waived.is_empty() {
                        self.errorf_at_current(
                            "Compliance block declares `certified: yes` together with explicit \
                             certified/pending/waive entries; `certified: yes` is a blanket \
                             certification and cannot be combined with per-rule entries"
                                .to_string(),
                        );
                        if self.errors.len() >= MAX_ERRORS {
                            return Err(self.into_bailed());
                        }
                    }
                    MspecCert::All
                } else {
                    MspecCert::PerRule {
                        certified,
                        pending,
                        waived,
                    }
                };
                ComplianceAttr::MspecCertification(cert)
            }
        };

        self.spec_file.compliance.push(ComplianceBlock {
            constitution,
            attr,
            pos: block_pos,
        });

        Ok(self)
    }

    fn parse_exports_block(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let tok = self.advance(); // consume "Exports"
        self.spec_file.exports_pos = Some(Self::pos_of(&tok));
        self.consume_newline();
        while self.at(Type::Indent) {
            self.advance(); // consume INDENT
            let (res, name_opt) = self.expect(Type::Ident);
            self = res?;
            let name = match name_opt {
                Some(t) => t,
                None => return self.skip_to_next_keyword(),
            };
            self.spec_file.exports.push(ExportEntry {
                name: name.literal.clone(),
                pos: Self::pos_of(&name),
                name_range: Self::range_of(&name),
            });
            self.consume_newline();
        }
        Ok(self)
    }

    // ── Cites clause helpers ────────────────────────────────────────────────

    /// Parse one or more comma-separated cite entries after `Cites` keyword.
    /// Commas are `Illegal(",")` tokens (lexer has no Comma type).
    /// Returns accumulated entries; errors are recorded but do not bail early.
    fn parse_cite_entries(
        self,
    ) -> (
        Result<Parser<'a, Active>, Parser<'a, Bailed>>,
        Vec<CiteEntry>,
    ) {
        let mut entries = Vec::new();
        let (res, first_opt) = self.try_parse_cite_entry();
        let mut s = match res {
            Ok(s) => s,
            Err(b) => return (Err(b), entries),
        };
        if let Some(e) = first_opt {
            entries.push(e);
        } else {
            return (Ok(s), entries);
        }
        while s.at(Type::Illegal) && s.current.literal == "," {
            s.advance(); // consume ","
            let (res2, entry_opt) = s.try_parse_cite_entry();
            s = match res2 {
                Ok(s2) => s2,
                Err(b) => return (Err(b), entries),
            };
            match entry_opt {
                Some(e) => entries.push(e),
                None => break,
            }
        }
        (Ok(s), entries)
    }

    /// Attempt to parse one cite entry. Two forms are accepted: `spec.R<n>`
    /// (a rule cite, arriving as a single IDENT token) and `spec.I<n>[.name]`
    /// (an invariant cite). The lexer absorbs only one interior dot, so
    /// `spec.I3.zero-deps` arrives as three tokens: `IDENT("spec.I3")`,
    /// `ILLEGAL(".")`, `IDENT("zero-deps")`. The leading `spec.I3` token decodes
    /// the spec/number; the trailing `.name` is consumed here when present. A
    /// bare `spec.I3` (no `.name`) parses to a `CiteTarget::Invariant` with
    /// `name: None`; the F12 linter check rejects it (parser stays permissive
    /// per §8.1).
    ///
    /// On success returns `Some(CiteEntry)`; on malformed input records an error
    /// and returns `None` so callers can produce a partial AST.
    fn try_parse_cite_entry(
        self,
    ) -> (
        Result<Parser<'a, Active>, Parser<'a, Bailed>>,
        Option<CiteEntry>,
    ) {
        if !self.at(Type::Ident) {
            let msg = format!(
                "expected cite entry (e.g. core.R3 or core.I2.name), got {} {:?}",
                self.current.kind, self.current.literal
            );
            return (self.errorf(&msg), None);
        }
        let mut s = self;
        let tok = s.advance();
        let mut entry = match Self::decode_cite_literal(&tok) {
            Some(entry) => entry,
            None => {
                let msg = format!(
                    "invalid cite entry {:?}: expected `spec.R<n>` or `spec.I<n>.name` format",
                    tok.literal
                );
                return (s.errorf(&msg), None);
            }
        };
        // A trailing `.name` segment arrives as ILLEGAL(".") IDENT(name).
        let has_trailing_dot = s.at(Type::Illegal) && s.current.literal == ".";
        match (&entry.target, has_trailing_dot) {
            // Invariant cites may carry a `.name`: `spec.I<n>.name`.
            (mast_lang_ast::CiteTarget::Invariant { name: None }, true) => {
                s.advance(); // consume "."
                if s.at(Type::Ident) {
                    let name_tok = s.advance();
                    entry.target = mast_lang_ast::CiteTarget::Invariant {
                        name: Some(name_tok.literal.clone()),
                    };
                } else {
                    let msg = format!(
                        "invalid invariant cite: expected name after `.`, got {} {:?}",
                        s.current.kind, s.current.literal
                    );
                    return (s.errorf(&msg), None);
                }
            }
            // A rule cite is exactly two dotted parts (`spec.R<n>`); a third
            // `.name` segment is only valid on an invariant cite. Consume the
            // stray tokens so recovery lands on `Given`, then emit a teaching
            // error naming both accepted forms (parser stays permissive per
            // §8.1 — it still records a partial `CiteEntry` for IDE callers).
            (mast_lang_ast::CiteTarget::Rule, true) => {
                s.advance(); // consume "."
                let extra = if s.at(Type::Ident) {
                    s.advance().literal
                } else {
                    String::new()
                };
                let msg = format!(
                    "invalid cite entry {:?}: a rule cite is `spec.R<n>` (two parts); \
                     only an invariant cite takes a name -- `spec.I<n>.name`",
                    format!("{}.{}", tok.literal, extra)
                );
                return (s.errorf(&msg), None);
            }
            _ => {}
        }
        (Ok(s), Some(entry))
    }

    /// Decode a cite entry from the leading IDENT literal: `spec.R<n>` (rule) or
    /// `spec.I<n>` (invariant, name parsed separately by the caller).
    /// The lexer absorbs `spec.R`/`spec.I` as one ident token (dot-ident rule),
    /// then digits complete the ident → `spec.R3` / `spec.I3`.
    fn decode_cite_literal(tok: &Token) -> Option<CiteEntry> {
        let lit = &tok.literal;
        let dot = lit.rfind('.')?;
        let spec_id = &lit[..dot];
        let tail = &lit[dot + 1..]; // after the dot: `R<n>` or `I<n>`
        if spec_id.is_empty() || tail.len() < 2 {
            return None;
        }
        let prefix = tail.as_bytes()[0];
        let target = match prefix {
            b'R' => mast_lang_ast::CiteTarget::Rule,
            b'I' => mast_lang_ast::CiteTarget::Invariant { name: None },
            _ => return None,
        };
        let num_str = &tail[1..];
        if !num_str.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let rule_id: u32 = num_str.parse().ok()?;
        Some(CiteEntry {
            spec_id: spec_id.to_string(),
            rule_id,
            target,
            pos: Pos {
                line: tok.line,
                col: tok.col,
            },
        })
    }

    fn parse_rule(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let mut r = Rule::default();

        // 1. Rule header: "Rule R<n> [status $anchors]"
        self.advance(); // consume "Rule"

        if !self.at(Type::Ident) {
            let msg = format!(
                "expected rule ID (R1, R2, ...), got {} {:?}",
                self.current.kind, self.current.literal
            );
            let p = self.errorf(&msg)?;
            let mut p = p.skip_to_next_keyword()?;
            p.spec_file.rules.push(r);
            return Ok(p);
        }
        let id_tok = self.advance();
        if !id_tok.literal.starts_with('R') || id_tok.literal.len() < 2 {
            let p = self.errorf(&format!(
                "invalid rule ID {:?}: must be R followed by digits (e.g. R1)",
                id_tok.literal
            ))?;
            let mut p = p.skip_to_next_keyword()?;
            p.spec_file.rules.push(r);
            return Ok(p);
        }
        // mast/3 `R<n>[.name]`: the lexer absorbs one interior dot into the
        // IDENT, so `R1.load-once` arrives as a single literal. Split on the
        // first dot — the digits before it are the numeric id, the remainder
        // (if any) is the optional `.name` suffix. `R1` (no dot) stays valid.
        let after_r = &id_tok.literal[1..];
        let (digits, name_suffix) = match after_r.split_once('.') {
            Some((d, name)) => (d, Some(name.to_string())),
            None => (after_r, None),
        };
        let n: u32 = match digits.parse() {
            Ok(v) => v,
            Err(e) => {
                let p = self.errorf(&format!(
                    "invalid rule ID {:?}: numeric part {:?} is not an integer: {}",
                    id_tok.literal, digits, e
                ))?;
                let mut p = p.skip_to_next_keyword()?;
                p.spec_file.rules.push(r);
                return Ok(p);
            }
        };
        r.rule_id = mast_lang_ast::RuleId::new(n);
        r.name_suffix = name_suffix;
        r.rule_id_pos = Self::pos_of(&id_tok);
        r.rule_id_range = Self::range_of(&id_tok);

        // 2. Optional status chip: [status $anchor1 $anchor2]
        if self.at(Type::Lbracket) {
            r.rule_stat_pos = Self::pos_of(&self.current);
            self.advance(); // consume [
            if !self.at(Type::Ident) {
                let msg = format!(
                    "expected rule status (new, active, amended, retired), got {:?}",
                    self.current.literal
                );
                self = self.errorf(&msg)?;
            } else {
                // Per §8.1: parser preserves bad literal in
                // `Lifecycle::Unknown(...)`; lint validator flags it.
                r.rule_status = Lifecycle::from_literal(&self.advance().literal);
                // mast/3 Phase 4b: bindings are `$file` anchors OR `.march`
                // component/port/edge refs (`domain.Component[.port]`,
                // `domain.edge_id`), in any mix/order. A `$` opens a file
                // anchor; a dotted IDENT opens a component_ref binding.
                loop {
                    if self.at(Type::Dollar) {
                        self.advance(); // consume $
                        if !self.at(Type::Ident) {
                            let msg = format!(
                                "expected symbol name after '$', got {} {:?}",
                                self.current.kind, self.current.literal
                            );
                            self = self.errorf(&msg)?;
                            break;
                        }
                        r.anchors.push(self.advance().literal);
                    } else if self.at(Type::Ident) && self.current.literal.contains('.') {
                        // `domain.Component` arrives as one IDENT (lexer
                        // absorbs a single interior dot). A trailing
                        // `.port` is a separate `Illegal(".")` + IDENT pair.
                        let tok = self.advance();
                        let binding_pos = Self::pos_of(&tok);
                        // SAFETY of split: the `.contains('.')` guard above
                        // guarantees at least one dot.
                        let (domain, component) = tok
                            .literal
                            .split_once('.')
                            .expect("binding IDENT contains a dot");
                        let (domain, component) = (domain.to_string(), component.to_string());
                        // Optional `.port` third segment: `Illegal(".")` IDENT.
                        let mut port: Option<String> = None;
                        if self.at(Type::Illegal) && self.current.literal == "." {
                            self.advance(); // consume the `.`
                            if !self.at(Type::Ident) {
                                let msg = format!(
                                    "expected port name after '.', got {} {:?}",
                                    self.current.kind, self.current.literal
                                );
                                self = self.errorf(&msg)?;
                                break;
                            }
                            port = Some(self.advance().literal);
                        }
                        r.bindings.push(mast_lang_ast::RuleBinding::Component(
                            mast_lang_ast::ComponentBinding {
                                domain,
                                component,
                                port,
                                pos: binding_pos,
                            },
                        ));
                    } else {
                        break;
                    }
                }
            }
            if !self.at(Type::Rbracket) {
                let msg = format!(
                    "expected ']' to close status chip, got {:?}",
                    self.current.literal
                );
                self = self.errorf(&msg)?;
            } else {
                self.advance(); // consume ]
            }
        }
        self.consume_newline();

        // 2.5. Optional Cites clause: INDENT "Cites" cite_entry { "," cite_entry } NEWLINE
        // Pattern mirrors the When clause: consume INDENT speculatively, peek at keyword.
        // If the peeked keyword is "Cites", parse the clause and leave cursor at Given INDENT.
        // Otherwise the INDENT belongs to Given — mark it consumed and fall through.
        let mut given_indent_consumed = false;
        if self.at(Type::Indent) {
            self.advance(); // consume INDENT
            if self.at_keyword(KW_CITES) {
                let cites_tok = self.advance(); // consume "Cites"
                r.cites_pos = Some(Self::pos_of(&cites_tok));
                let (res, entries) = self.parse_cite_entries();
                self = res?;
                r.cites = entries;
                self.consume_newline();
                // INDENT for Given not yet consumed — fall through normally.
            } else {
                // INDENT already consumed; cursor is at Given keyword (or error).
                given_indent_consumed = true;
            }
        }

        // 3. Given clause: INDENT "Given" rule_text NEWLINE
        if !given_indent_consumed {
            if !self.at(Type::Indent) {
                let p = self.errorf("expected indented Given clause after Rule header")?;
                let mut p = p.skip_to_next_keyword()?;
                p.spec_file.rules.push(r);
                return Ok(p);
            }
            self.advance(); // consume INDENT
        }
        let (res, given_opt) = self.expect_keyword(KW_GIVEN);
        self = res?;
        let given_tok = match given_opt {
            Some(t) => t,
            None => {
                let mut p = self.skip_to_next_keyword()?;
                p.spec_file.rules.push(r);
                return Ok(p);
            }
        };
        r.given_pos = Self::pos_of(&given_tok);
        r.given = self.parse_clause_value(true);
        self.consume_newline();

        // 4. Optional When clause: INDENT "When" rule_text NEWLINE
        if self.at(Type::Indent) {
            self.advance(); // consume INDENT
            if self.at_keyword(KW_WHEN) {
                let when_tok = self.advance(); // consume "When"
                r.when_pos = Self::pos_of(&when_tok);
                r.when = self.parse_clause_value(true);
                self.consume_newline();
                // Now expect INDENT for Then
                if !self.at(Type::Indent) {
                    let p = self.errorf("expected indented Then clause after When")?;
                    let mut p = p.skip_to_next_keyword()?;
                    p.spec_file.rules.push(r);
                    return Ok(p);
                }
                self.advance(); // consume INDENT for Then
            }
            // If not When, we already consumed INDENT, positioned for Then
        }

        // 5. Then clause: (INDENT already consumed) "Then" rule_text NEWLINE
        let then_tok_pos = Self::pos_of(&self.current);
        let (res, then_opt) = self.expect_keyword(KW_THEN);
        self = res?;
        if then_opt.is_none() {
            let mut p = self.skip_to_next_keyword()?;
            p.spec_file.rules.push(r);
            return Ok(p);
        }
        r.then_pos = then_tok_pos;
        r.then = self.parse_clause_value(true);
        self.consume_newline();

        // 6. Constraints and open markers at 2 indents
        // M22: pre-M22 had `if self.bailout { break; }` here at the loop top —
        // structurally enforced now via `?` on every errorf path.
        //
        while self.at(Type::Indent) {
            self.advance(); // consume 1st INDENT
            if !self.at(Type::Indent) {
                self = self.errorf("expected constraint at 2 indents, got content at 1 indent")?;
                self = self.skip_to_next_keyword()?;
                break;
            }
            self.advance(); // consume 2nd INDENT

            // Migration error (lang-parser R18): 3-indent continuation lines are
            // retired in mast/3. Emit an error whose message names both `| block`
            // and `mast/3`. The text is already consumed; continue to preserve
            // a partial AST (lang-parser R18 `MUST partial_ast`).
            if let Some((pos, _text)) = self.read_continuation() {
                self.errorf_at(
                    pos,
                    "continuation line not allowed in mast/3 — use a | block for multi-line values",
                );
                if self.errors.len() >= MAX_ERRORS {
                    return Err(self.into_bailed());
                }
                continue;
            }

            if !self.at(Type::Ident) {
                let msg = format!("expected constraint key, got {}", self.current.kind);
                self = self.errorf(&msg)?;
                self = self.skip_to_next_keyword()?;
                break;
            }

            // Check for normative prefix from the shared list
            // (`mast_lang_ast::NORMATIVE_PREFIXES`, single source of truth per
            // agents-import R3 `shared_prefix_const`). The current grammar has
            // at most two whitespace-separated words per prefix (`MUST` /
            // `MUST NOT`); we consume the first word, then check if the next
            // token is the optional second word. The matched canonical string
            // is then mapped onto the `Normative` enum — every literal in
            // `NORMATIVE_PREFIXES` has a corresponding variant, so the
            // `unwrap_or(Normative::None)` fallback is unreachable in practice.
            let mut normative = Normative::None;
            // Capture the start of the constraint range — either the
            // normative prefix's first word (when present) or the key
            // identifier itself. Combined with the key token's end below
            // this produces an LSP-style underline for `MUST key` / `MUST
            // NOT key` / etc., per diagnostic-surface R1 `range_threading`.
            let mut key_range_start: Option<Pos> = None;
            let first_word_match = mast_lang_ast::NORMATIVE_PREFIXES
                .iter()
                .filter_map(|p| p.split_whitespace().next())
                .find(|first| *first == self.current.literal);
            if let Some(first) = first_word_match {
                let first = first.to_string();
                key_range_start = Some(Pos {
                    line: self.current.line,
                    col: self.current.col,
                });
                self.advance(); // consume the first word
                let two_word = mast_lang_ast::NORMATIVE_PREFIXES.iter().find(|p| {
                    let mut parts = p.split_whitespace();
                    parts.next() == Some(first.as_str()) && parts.next().is_some()
                });
                let matched: &str = match two_word {
                    Some(prefix)
                        if self.at(Type::Ident)
                            && self.current.literal
                                == prefix.split_whitespace().nth(1).unwrap_or("") =>
                    {
                        self.advance(); // consume the second word
                        prefix
                    }
                    _ => first.as_str(),
                };
                normative = Normative::parse(matched).unwrap_or(Normative::None);
                if !self.at(Type::Ident) {
                    let msg = format!(
                        "expected constraint key after {:?}, got {}",
                        normative.as_str(),
                        self.current.kind
                    );
                    self = self.errorf(&msg)?;
                    self = self.skip_to_next_keyword()?;
                    break;
                }
            }

            let key_tok = self.advance();
            let key = key_tok.literal.clone();
            let entry_pos = Self::pos_of(&key_tok);
            let key_tok_range = Self::range_of(&key_tok);
            // If a normative prefix preceded the key, span from the prefix
            // start to the key end; otherwise just span the key token.
            let key_range = match key_range_start {
                Some(start) => Range::new(start, key_tok_range.end.clone()),
                None => key_tok_range,
            };

            if !self.at(Type::Colon) {
                // No colon: treat as continuation text
                let rest = self.read_text_to_eol();
                let text = if rest.is_empty() {
                    key.clone()
                } else {
                    format!("{} {}", key, rest)
                };
                let text = if normative.is_empty() {
                    text
                } else {
                    format!("{} {}", normative.as_str(), text)
                };
                // Append to last constraint or open-marker
                let appended = if let Some(c) = r.constraints.last_mut() {
                    append_constraint_continuation(&mut c.value, &text);
                    true
                } else if let Some(m) = r.open_markers.last_mut() {
                    m.value.push('\n');
                    m.value.push_str(&text);
                    true
                } else {
                    false
                };
                if !appended {
                    self.errorf_at_current("continuation line before any constraint entry");
                }
                self.consume_newline();
                continue;
            }
            self.advance(); // consume COLON

            if normative.is_empty() && key == KW_OPEN {
                let value = self.read_text_to_eol();
                r.open_markers.push(OpenMarker {
                    value,
                    pos: entry_pos,
                });
            } else {
                let mut entry = Constraint {
                    key,
                    normative,
                    pos: entry_pos,
                    value: Vec::new(),
                    multiline: false,
                    key_range,
                };
                // `|`-block bodies are verbatim (single Text segment, no
                // interior tokenization); inline values tokenize like clause
                // text so `{placeholder}` becomes a typed segment. Both go
                // through the shared pipe-or-inline seam.
                let (value, multiline) = self.pipe_or(|p| p.parse_clause_text(false));
                entry.value = value;
                entry.multiline = multiline;
                r.constraints.push(entry);
            }
            self.consume_newline();
        }

        self.spec_file.rules.push(r);
        Ok(self)
    }

    /// Parse a mast/3 `Invariant I<n>[.name] [status]` rules-section entry.
    ///
    /// Shape (per `docs/MAST_V3_SPEC.md` `invariant` production):
    /// ```text
    /// Invariant I<n>[.name] [status $anchor...]
    ///   <indented body prose>            (1 indent / 2 spaces, repeatable)
    ///     [MUST|SHOULD|MAY] key: value   (2 indents / 4 spaces)
    /// ```
    /// Body prose lines accumulate into `text` (newline-separated, mirroring
    /// the Define/Boundary continuation model). Inline constraints reuse the
    /// same `Constraint` shape and normative-prefix handling as rule
    /// constraints. No semantic validation here — uniqueness / sequential
    /// numbering / status-value checks are deferred to the linter slice.
    fn parse_invariant(mut self) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        let mut inv = Invariant::default();

        let kw_tok = self.advance(); // consume "Invariant"
        inv.pos = Self::pos_of(&kw_tok);

        // 1. Invariant ID: I<n>[.name].
        if !self.at(Type::Ident) {
            let msg = format!(
                "expected invariant ID (I1, I2, ...), got {} {:?}",
                self.current.kind, self.current.literal
            );
            let p = self.errorf(&msg)?;
            let mut p = p.skip_to_next_keyword()?;
            p.spec_file.invariant_entries.push(inv);
            return Ok(p);
        }
        let id_tok = self.advance();
        if !id_tok.literal.starts_with('I') || id_tok.literal.len() < 2 {
            let p = self.errorf(&format!(
                "invalid invariant ID {:?}: must be I followed by digits (e.g. I1)",
                id_tok.literal
            ))?;
            let mut p = p.skip_to_next_keyword()?;
            p.spec_file.invariant_entries.push(inv);
            return Ok(p);
        }
        // `I<n>[.name]` arrives as one dotted IDENT (lexer absorbs one dot).
        let after_i = &id_tok.literal[1..];
        let (digits, name) = match after_i.split_once('.') {
            Some((d, name)) => (d, Some(name.to_string())),
            None => (after_i, None),
        };
        let n: u32 = match digits.parse() {
            Ok(v) => v,
            Err(e) => {
                let p = self.errorf(&format!(
                    "invalid invariant ID {:?}: numeric part {:?} is not an integer: {}",
                    id_tok.literal, digits, e
                ))?;
                let mut p = p.skip_to_next_keyword()?;
                p.spec_file.invariant_entries.push(inv);
                return Ok(p);
            }
        };
        inv.id = InvariantId { n, name };

        // 2. Optional status chip: [status $anchor...]. Anchors are tolerated
        //    and discarded for the additive frontend slice — invariant binding
        //    semantics arrive in a later phase.
        if self.at(Type::Lbracket) {
            self.advance(); // consume [
            if !self.at(Type::Ident) {
                let msg = format!(
                    "expected invariant status (new, active, amended, retired), got {:?}",
                    self.current.literal
                );
                self = self.errorf(&msg)?;
            } else {
                inv.status = Lifecycle::from_literal(&self.advance().literal);
                while self.at(Type::Dollar) {
                    self.advance(); // consume $
                    if !self.at(Type::Ident) {
                        let msg = format!(
                            "expected symbol name after '$', got {} {:?}",
                            self.current.kind, self.current.literal
                        );
                        self = self.errorf(&msg)?;
                        break;
                    }
                    self.advance(); // consume anchor name (discarded for now)
                }
            }
            if !self.at(Type::Rbracket) {
                let msg = format!(
                    "expected ']' to close invariant status chip, got {:?}",
                    self.current.literal
                );
                self = self.errorf(&msg)?;
            } else {
                self.advance(); // consume ]
            }
        }
        // 3. Body. A bare `|` pipe block (the same multi-line escape hatch
        //    Given/When/Then clause bodies use, per lang-sci R11) sits at the
        //    value position — the Newline ending the header line — so it is
        //    detected before that newline is consumed, through the shared
        //    `pipe_or` seam with a no-op inline (the plain-prose form is the
        //    1-indent loop below, not an inline value).
        let (pipe_body, multiline) = self.pipe_or(|_| Vec::<RuleSegment>::new());
        if multiline {
            inv.text = pipe_body;
            inv.multiline = true;
        }
        self.consume_newline();

        //    Then 2-indent constraints (and, for the plain form, 1-indent prose
        //    continuation lines). The lexer emits N INDENT tokens per 2N spaces,
        //    so we consume one INDENT then peek: a second INDENT is a constraint.
        while self.at(Type::Indent) {
            self.advance(); // consume 1st INDENT
            if self.at(Type::Indent) {
                self.advance(); // consume 2nd INDENT — this is a constraint
                self = self.parse_invariant_constraint(&mut inv)?;
            } else if inv.multiline {
                // lang-sci R2 no_continuation: a pipe-block body is closed; a
                // stray 1-indent line is not folded into it. Drop it (lenient
                // recovery) so the loop still terminates.
                let _ = self.read_text_to_eol();
                self.consume_newline();
            } else {
                // 1-indent plain prose line. The first opens `text`; subsequent
                // lines append newline-separated (the same continuation model
                // Define/Boundary use), so the formatter re-emits them with the
                // canonical continuation indent.
                if inv.text.is_empty() {
                    inv.text = self.parse_clause_text(false);
                } else {
                    let line = self.read_text_to_eol();
                    append_constraint_continuation(&mut inv.text, &line);
                }
                self.consume_newline();
            }
        }

        // lang-sci R11: pipe blocks are the sole multi-line carrier. A plain
        // body that spilled onto continuation lines (now carrying an interior
        // `\n`) normalizes to a pipe block, so the formatter re-emits it with
        // `| ` framing; a single-line body stays inline (multiline=false).
        if !inv.multiline
            && inv
                .text
                .iter()
                .any(|s| matches!(s, RuleSegment::Text { value, .. } if value.contains('\n')))
        {
            inv.multiline = true;
        }

        self.spec_file.invariant_entries.push(inv);
        Ok(self)
    }

    /// Parse a single 2-indent constraint line under an `Invariant` entry and
    /// push it onto `inv.constraints`. Both INDENT tokens are already
    /// consumed by the caller. Mirrors the rule-constraint normative-prefix
    /// and pipe block handling so the same `Constraint` shape (and its
    /// `ConstraintItem` impl) is produced for both rules and invariants.
    fn parse_invariant_constraint(
        mut self,
        inv: &mut Invariant,
    ) -> Result<Parser<'a, Active>, Parser<'a, Bailed>> {
        if !self.at(Type::Ident) {
            let msg = format!("expected constraint key, got {}", self.current.kind);
            self = self.errorf(&msg)?;
            return self.skip_to_next_keyword();
        }

        // Normative prefix (MUST / MUST NOT / SHOULD / SHOULD NOT / MAY).
        let mut normative = Normative::None;
        let mut key_range_start: Option<Pos> = None;
        let first_word_match = mast_lang_ast::NORMATIVE_PREFIXES
            .iter()
            .filter_map(|p| p.split_whitespace().next())
            .find(|first| *first == self.current.literal);
        if let Some(first) = first_word_match {
            let first = first.to_string();
            key_range_start = Some(Pos {
                line: self.current.line,
                col: self.current.col,
            });
            self.advance(); // consume first word
            let two_word = mast_lang_ast::NORMATIVE_PREFIXES.iter().find(|p| {
                let mut parts = p.split_whitespace();
                parts.next() == Some(first.as_str()) && parts.next().is_some()
            });
            let matched: &str = match two_word {
                Some(prefix)
                    if self.at(Type::Ident)
                        && self.current.literal
                            == prefix.split_whitespace().nth(1).unwrap_or("") =>
                {
                    self.advance(); // consume second word
                    prefix
                }
                _ => first.as_str(),
            };
            normative = Normative::parse(matched).unwrap_or(Normative::None);
            if !self.at(Type::Ident) {
                let msg = format!(
                    "expected constraint key after {:?}, got {}",
                    normative.as_str(),
                    self.current.kind
                );
                self = self.errorf(&msg)?;
                return self.skip_to_next_keyword();
            }
        }

        let key_tok = self.advance();
        let key = key_tok.literal.clone();
        let entry_pos = Self::pos_of(&key_tok);
        let key_tok_range = Self::range_of(&key_tok);
        let key_range = match key_range_start {
            Some(start) => Range::new(start, key_tok_range.end.clone()),
            None => key_tok_range,
        };

        if !self.at(Type::Colon) {
            // No colon: treat as a continuation appended to the prior
            // constraint value (or, lacking one, fold into body prose).
            let rest = self.read_text_to_eol();
            let text = if rest.is_empty() {
                key.clone()
            } else {
                format!("{} {}", key, rest)
            };
            let text = if normative.is_empty() {
                text
            } else {
                format!("{} {}", normative.as_str(), text)
            };
            if let Some(c) = inv.constraints.last_mut() {
                append_constraint_continuation(&mut c.value, &text);
            } else {
                append_constraint_continuation(&mut inv.text, &text);
            }
            self.consume_newline();
            return Ok(self);
        }
        self.advance(); // consume COLON

        let mut entry = Constraint {
            key,
            normative,
            pos: entry_pos,
            value: Vec::new(),
            multiline: false,
            key_range,
        };
        let (value, multiline) = self.pipe_or(|p| p.parse_clause_text(false));
        entry.value = value;
        entry.multiline = multiline;
        inv.constraints.push(entry);
        self.consume_newline();
        Ok(self)
    }

    /// Parse a rule-clause value (`Given` / `When` / `Then`): either a verbatim
    /// `|` block or inline segments. A `|` block (bare keyword line, then
    /// indented `| body` lines) is stored as a single verbatim `Text` segment
    /// carrying the newline-joined body — the same representation Define,
    /// Boundary, and constraint values use for their `|` form. This is the
    /// multi-line escape hatch that lets long clause prose satisfy the
    /// line-width policy (`prose-width` spec); the `| ` framing disambiguates
    /// from the 2-indent constraints that follow `Then`.
    fn parse_clause_value(&mut self, stops_at_lbracket: bool) -> Vec<RuleSegment> {
        // Clause bodies carry no multiline flag — the formatter detects a pipe
        // block from the embedded `\n` — so the shared seam's flag is dropped.
        self.pipe_or(|p| p.parse_clause_text(stops_at_lbracket)).0
    }

    /// Tokenizes prose-bearing AST text into [`RuleSegment`] values:
    /// `{placeholder}` syntax becomes [`RuleSegment::Placeholder`];
    /// `$symbol` becomes [`RuleSegment::Symbol`]; `@file=...` becomes
    /// [`RuleSegment::FileRef`]; `"..."` becomes
    /// [`RuleSegment::QuotedString`]; everything else accumulates into
    /// [`RuleSegment::Text`] runs.
    ///
    /// `stops_at_lbracket` controls whether `[` ends the scan. Set to
    /// `true` for rule-header text (Given/When/Then) where `[status]`
    /// is the terminator; set to `false` for constraint values where
    /// `[abc]` is valid prose.
    // `flush_text!`'s final invocation assigns `prev_seg_end` (read by earlier
    // iterations for gap math) without a subsequent read — a benign dead store
    // the bazel clippy gate (`-Dwarnings`) would otherwise reject.
    #[allow(unused_assignments)]
    fn parse_clause_text(&mut self, stops_at_lbracket: bool) -> Vec<RuleSegment> {
        let mut segs: Vec<RuleSegment> = Vec::new();
        let mut text_buf = String::new();
        let mut prev_seg_end: usize = 0;
        let mut gap_from_prev: usize = 0;
        let mut text_prev_end: usize = 0;
        // Track whether the cursor is inside a backtick code span on the
        // current line. Toggled whenever a `Type::Illegal` token with literal
        // "`" is consumed. Resets implicitly when the loop exits at Newline/Eof
        // (the loop only covers a single logical line).
        // A `[` stops the clause-text loop ONLY when `stops_at_lbracket` is
        // true AND we are NOT inside a code span — backtick-enclosed `[`
        // characters are prose, not structural terminators.
        let mut in_code_span = false;

        macro_rules! flush_text {
            () => {
                if !text_buf.is_empty() {
                    segs.push(RuleSegment::Text {
                        value: text_buf.clone(),
                        gap: gap_from_prev,
                    });
                    prev_seg_end = text_prev_end;
                    text_buf.clear();
                }
            };
        }

        while !self.at(Type::Newline)
            && !self.at(Type::Eof)
            && (!stops_at_lbracket || !self.at(Type::Lbracket) || in_code_span)
        {
            if self.at(Type::Dollar) {
                // `$symbol` — consume the `$`, then if the next token is
                // an adjacent IDENT, emit a `Symbol` segment. Without a
                // following adjacent IDENT, the `$` is recorded as text
                // (rare but tolerated for parser robustness; the linter
                // will surface any related issue).
                let dollar_col = self.current.col;
                // Compute the gap separating the `$` from whatever
                // precedes it. If a Text run is currently accumulating,
                // its end column is `text_prev_end`; otherwise the
                // previous segment ended at `prev_seg_end`.
                let pre_text_buf_empty = text_buf.is_empty();
                let sym_gap = if !pre_text_buf_empty {
                    dollar_col.saturating_sub(text_prev_end)
                } else if prev_seg_end > 0 {
                    dollar_col.saturating_sub(prev_seg_end)
                } else {
                    0
                };
                self.advance(); // consume $
                if self.at(Type::Ident) && self.current.col == dollar_col + 1 {
                    // Structural `$ident` — flush pending text, emit
                    // Symbol.
                    if !text_buf.is_empty() {
                        segs.push(RuleSegment::Text {
                            value: text_buf.clone(),
                            gap: gap_from_prev,
                        });
                        text_buf.clear();
                    }
                    let ident = self.current.literal.clone();
                    let ident_end = self.current.col + ident.chars().count();
                    self.advance(); // consume ident
                    segs.push(RuleSegment::Symbol {
                        name: ident,
                        gap: sym_gap,
                    });
                    prev_seg_end = ident_end;
                    gap_from_prev = 0;
                    continue;
                }
                // Lone `$` (e.g. trailing `$` with whitespace before next
                // token): absorb as text byte. Recompute the gap so the
                // text buffer accumulates the `$` at the correct column.
                if pre_text_buf_empty {
                    if prev_seg_end > 0 {
                        gap_from_prev = sym_gap;
                    }
                } else {
                    for _ in 0..sym_gap {
                        text_buf.push(' ');
                    }
                }
                text_prev_end = dollar_col + 1;
                text_buf.push('$');
                continue;
            }
            if self.at(Type::FileRef) {
                // `@file=path[#Symbol|:Method]` — atomic lexer token,
                // emitted as a structural `FileRef` segment so the
                // linter no longer byte-scans for `@file=`.
                flush_text!();
                let gap = if prev_seg_end > 0 {
                    self.current.col.saturating_sub(prev_seg_end)
                } else {
                    0
                };
                let lit = self.current.literal.clone();
                let lit_end = self.current.col + lit.chars().count();
                self.advance();
                segs.push(RuleSegment::FileRef { path: lit, gap });
                prev_seg_end = lit_end;
                gap_from_prev = 0;
                continue;
            }
            if self.at(Type::String) {
                // `"..."` — atomic lexer token whose literal includes
                // the surrounding double quotes. Emit as a structural
                // `QuotedString` segment so the linter can pattern-match
                // instead of byte-scanning for `"`.
                flush_text!();
                let gap = if prev_seg_end > 0 {
                    self.current.col.saturating_sub(prev_seg_end)
                } else {
                    0
                };
                let lit = self.current.literal.clone();
                let lit_end = self.current.col + lit.chars().count();
                self.advance();
                segs.push(RuleSegment::QuotedString { value: lit, gap });
                prev_seg_end = lit_end;
                gap_from_prev = 0;
                continue;
            }
            if self.at(Type::Lbrace) {
                flush_text!();
                let gap = if prev_seg_end > 0 {
                    self.current.col.saturating_sub(prev_seg_end)
                } else {
                    0
                };
                let lbrace_end = self.current.col + 1;
                self.advance(); // consume {
                                // Preserve interior gaps inside the placeholder name. The
                                // mast parser is permissive — `{ as LBRACE and }` is a
                                // valid placeholder whose literal name is " as LBRACE
                                // and " (gap-preserving, including the leading/trailing
                                // space inside the braces). Without the gap reconstruction
                                // below, multi-token placeholder bodies collapse to
                                // `{asLBRACEand}` and the formatter / debug printer
                                // no longer round-trip the source byte-for-byte.
                let mut name_buf = String::new();
                // Seed `name_prev_end` with the column right after `{` so
                // the FIRST interior token also picks up its leading-gap
                // contribution (handles e.g. `{ name }` → name=" name ").
                let mut name_prev_end: usize = lbrace_end;
                while !self.at(Type::Rbrace) && !self.at(Type::Newline) && !self.at(Type::Eof) {
                    let inner_gap = self.current.col.saturating_sub(name_prev_end);
                    for _ in 0..inner_gap {
                        name_buf.push(' ');
                    }
                    let lit = self.current.literal.clone();
                    name_prev_end = self.current.col + lit.chars().count();
                    name_buf.push_str(&lit);
                    self.advance();
                }
                // Trailing gap inside the braces: if `}` doesn't sit
                // immediately after the last interior token, capture
                // those spaces so the placeholder name preserves both
                // its leading AND trailing interior whitespace.
                if self.at(Type::Rbrace) {
                    let trailing_gap = self.current.col.saturating_sub(name_prev_end);
                    for _ in 0..trailing_gap {
                        name_buf.push(' ');
                    }
                }
                let rbrace_end = self.current.col + self.current.literal.chars().count();
                if self.at(Type::Rbrace) {
                    self.advance(); // consume }
                } else {
                    // Mirror legacy expect(Rbrace) semantics: record the error
                    // but do not consume / transition. The bailout transition
                    // is handled by callers via the next errorf hop.
                    self.errorf_at_current(format!(
                        "expected {}, got {} {:?}",
                        Type::Rbrace,
                        self.current.kind,
                        self.current.literal
                    ));
                }
                segs.push(RuleSegment::Placeholder {
                    name: name_buf,
                    gap,
                });
                prev_seg_end = rbrace_end;
                gap_from_prev = 0;
            } else {
                if text_buf.is_empty() {
                    if prev_seg_end > 0 {
                        gap_from_prev = self.current.col.saturating_sub(prev_seg_end);
                    }
                } else {
                    let gap = self.current.col.saturating_sub(text_prev_end);
                    for _ in 0..gap {
                        text_buf.push(' ');
                    }
                }
                let lit = self.current.literal.clone();
                // Toggle the code-span flag whenever a backtick is encountered.
                // Backtick lexes as Type::Illegal (the lexer has no backtick
                // token kind — soft-keyword strategy).  An unbalanced backtick
                // is accepted here; semantic policing belongs to lint, not the
                // parser.  The flag resets naturally when the loop exits at
                // Newline/Eof, so an unbalanced backtick affects at most one
                // logical line.
                if self.current.kind == Type::Illegal && lit == "`" {
                    in_code_span = !in_code_span;
                }
                text_prev_end = self.current.col + lit.chars().count();
                text_buf.push_str(&lit);
                self.advance();
            }
        }
        flush_text!();
        segs
    }
}
