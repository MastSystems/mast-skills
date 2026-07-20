# lang/ — AGENTS.md

## Purpose

The `lang/` workspace tree implements the complete `.mspec` (and `.march` / `.mtypes`) language frontend: tokenization, parsing, AST representation, canonical formatting, S-expression debug printing, and test utilities. It turns raw spec text into structured AST nodes and can round-trip them back to canonical text. Only `mast/3` is supported. The parser accepts every mast/3 construct and *recovers* from retired mast/2 constructs (the `Invariants` preamble block, the triple-quote `"""` value form, and 2/3-indent continuation lines) by emitting a teaching error and continuing. The optional `lang:` header keeps its legacy literal: when present the validator expects `mast/2` for `.mspec` (`march/1` / `march-types/1` for the L6 kinds); scaffolds omit the header and deleting it is always valid. No business logic lives here — validation is in `lint/`, CLI glue is in `cli/` and `cmd/mast/`.

Sub-crates: `mast-lang-token`, `mast-lang-lexer`, `mast-lang-parser`, `mast-lang-ast`, `mast-lang-format`, `mast-lang-debug`, `mast-lang-testutil` (each lives under the corresponding `lang/<name>/` directory).

## Public API

One-line role per sub-crate; see source for signatures.

- `lang/token/` — `Type` enum + `Token` struct. `Type::Display` returns SCREAMING_SNAKE_CASE for byte-identical error messages. `PipeString` (mast/3's `|` pipe-block token) preserves interior newlines verbatim; its `end_line > line` (multi-line extent). There is no `TripleString` kind — the mast/2 `"""` form is retired. Every token carries both `(line, col)` start and `(end_line, end_col)` exclusive-end coordinates (`diagnostic-surface` R1). See `lang/token/src/lib.rs`.
- `lang/lexer/` — `Lexer::new` / `next_token`. See `lang/lexer/src/lib.rs`.
- `lang/ast/` — data model: `Pos`, `SpecId`, `RuleId`, `SpecFile`, `Rule`, `Constraint`, `RuleSegment`, the permissive `Direction` / `Lifecycle` enums, and the closed `BlockKind` vocabulary with three ordering constants (`PARSE_ORDER`, `FORMAT_ORDER`, `VALIDATOR_ORDER`). `VALIDATOR_ORDER` intentionally diverges from parse/format — Exports comes after Defines+Boundary for finding-order parity with the Go oracle; do not "normalize" them. See `lang/ast/src/lib.rs`.
  - `SpecFile.version: Option<u32>` distinguishes explicit `version 0` (`Some(0)`) from absent (`None`). `SpecFile.extends: Option<ExtendsClause>` carries the optional extends line with its own optional `min_version`. `SpecFile.exports_pos: Option<Pos>` doubles as the "Exports block was declared" signal. `Rule.cites_pos: Option<Pos>` plays the same role for the per-rule `Cites` clause. Wire format is preserved byte-identical via `SpecFileWire` / `RuleWire` companions and `#[serde(into = ...)]`.
  - `Direction` and `Lifecycle` are permissive: invalid literals survive in `Unknown(String)` so the linter can flag them. `Serialize` forwards to `as_str()` so JSON emits a bare string.
  - `RuleSegment` has a custom `Serialize` reproducing the pre-M26 flat `{kind, text, placeholder, gap}` shape (inactive sibling defaults to `""`) for byte-parity with existing fixtures.
- `lang/parser/` — `parse(&str) -> (SpecFile, Vec<ParseError>)`. Always returns a `SpecFile` (partial AST even on error) so IDE callers can rely on the value side. No `parse_file` wrapper — callers do the I/O. `ParseError::Display` preserves Go's wire bytes (`line {line} col {col}: {body}`); the `Other` variant is the §8.1 escape hatch. The parser is a typestate machine — `Parser<Active>` accumulates errors up to `MAX_ERRORS = 10`, then transitions to `Parser<Bailed>` whose only outbound move is `finalize()`. See `lang/parser/src/lib.rs`.
- `lang/format/` — idempotent `format(&SpecFile) -> String` plus `render_segments`. Walks `FORMAT_ORDER` and dispatches to per-block emit helpers. Continuation indents are `CONT_INDENT_BLOCK` (4 spaces) and `CONT_INDENT_CONSTRAINT` (6 spaces). No template file — plain string-builder code. See `lang/format/src/lib.rs`.
- `lang/debug/` — `dump(&SpecFile) -> String` emits an S-expression where every grammar production appears and every non-whitespace, non-EOF lexer token appears exactly once. Backs `mast lint debug <file>`. Goldens under `lang/debug/testdata/`. See `lang/debug/src/lib.rs`.
- `lang/testutil/` — `TempProject` (RAII temp dir seeded with `mast.toml`), `write_file`, `read_fixture` (closed `include_str!` set under `testdata/`). The `lint/` and `inspect/` crates import these helpers — do not re-roll file-writing helpers in new tests (`lang-testutil` R7). See `lang/testutil/src/lib.rs`.

## Conventions

### Soft keyword strategy

The lexer emits **all words as `Type::Ident`** — it never produces keyword-specific token kinds. The parser resolves keywords by checking `tok.kind == Type::Ident && tok.literal == "Given"` etc. (via the `at_keyword` helper). This is why words like `status`, `in`, `open`, `version` can appear freely as Define entry names or constraint keys without conflict.

The normative prefixes (`MUST`, `MUST NOT`, `SHOULD`, `SHOULD NOT`, `MAY`) and the reserved dotted prefixes (`success`, `invariant`) are likewise resolved by string comparison on `Ident` literals, not by special tokens. For the full keyword set, see the `KW_*` constants in `lang/parser/src/lib.rs`.

### Strict document ordering

The parser enforces a fixed section order: header → blocks → rules.

**Header** (mandatory, fixed order): `lang`, `spec`, `status`, `version`. Optional `title` between `spec` and `status`. Optional `extends` after `version`.

**Blocks** (optional, fixed order via the `PARSE_ORDER` constant in `mast_lang_ast` — the closed 7-variant `BlockKind` set):
```
References → Targets → Depends → Exports → Defines → Boundary → Tiers
```
`Tiers` (constitution spec kind, `gov-constitution`) is the seventh phase and replaces the retired mast/2 `Invariants` preamble block. Out-of-order blocks emit `ParseError::BlockOutOfOrder`; duplicate blocks emit `ParseError::DuplicateEntry`. Both trigger `skip_to_next_keyword()` for recovery.

The `extends` line is parsed inside `parse_header_fields()` (not part of the block phase map).

**Rules section**: zero or more `Rule R<n>` and `Invariant I<n>[.name]` entries after the preamble blocks, interleaved (the rules-section loop dispatches on `KW_RULE` / `KW_INVARIANT`). Each `Rule R<n>` carries a `[status $anchor ...]` chip (`[pending]`, `[active $anchor]`, `[amended $anchor]`, `[retired]`), then `Given` (required), `When` (optional), `Then` (required), and indented constraints/open markers. Each `Invariant I<n>[.name]` is a spec-wide assertion header with an optional `[status]` chip and indented prose body — it is the mast/3 replacement for the retired `Invariants` preamble block (a stray plural `Invariants` keyword here draws the teaching error "Invariants block is retired in mast/3 …"). Trailing tokens after the last entry emit an `Other` parse error.

### Validation deferral

The parser accepts semantically invalid input (unknown status values, empty blocks, unknown boundary directions, malformed spec IDs). Validation is deferred to the linter. This allows partial AST results for IDE integration. Bad literals are preserved in `Direction::Unknown(s)`, `Lifecycle::Unknown(s)`, `SpecId(s)`, etc.

### Error recovery

On unexpected tokens, the parser calls `skip_to_next_keyword()` which advances until a known keyword `Ident` literal or `Eof`. The typestate plumbing means every recovery hop is structurally enforced via `?` — bailout transitions `Active → Bailed`. Errors are recorded via `errorf(msg)` (wraps in `ParseError::Other`) or `record(err)` (typed variant). `MAX_ERRORS = 10` triggers the Bailed transition. See `lang/parser/src/lib.rs`.

### Multi-line values: `|` pipe blocks

Multi-line prose in mast/3 is carried by `|` pipe blocks, not by indentation continuation. A `key:` line records its leading-space depth; a following line whose first non-space character is `|` opens a pipe block that must sit at the required enclosing depth. The lexer reads the whole block as one verbatim `PipeString` token (`read_pipe_string`); the entry/constraint is tagged `multiline: true` so the formatter re-emits the `| ` framing (and reflows the prose to the `line_width` budget). A rogue `|` at column 0, or at the wrong depth, emits `Illegal` (`lang-sci` R10 `exact_indent`).

The mast/2 continuation-line forms are **retired** and detected for a teaching error, not parsed: a 2-indent line under a Define/Boundary entry, or a 3-indent line under a constraint, is read by `read_continuation()` and rejected with "continuation line not allowed in mast/3 — use a | block for multi-line values" (`lang-parser` R18). Parsing then continues so the partial AST survives. The pipe-or-inline seam lives in the `pipe_or(...)` helper each block calls.

### Position tracking

Every significant AST node carries a `Pos` field (1-based line/col). The `SpecFile` has per-block position fields (`references_pos`, `targets_pos`, etc.) — `Pos::default()` (zero) means the block is absent. The linter uses these for error attribution.

### Lexer specifics

- `Indent`: the lexer counts leading space pairs at column 1 and emits **N `Indent` tokens for 2N spaces**. For example, 4 spaces produce 2 `Indent` tokens; 6 spaces produce 3. Extra `Indent` tokens are buffered in `pending` and returned on subsequent `next_token()` calls. Each `Indent` has `literal: "  "` and position `col: 1 + (i * 2)` for the i-th indent.
- `Ident`: `[a-zA-Z][a-zA-Z0-9_-]*`. Two special cases:
  - `mast/N` — the slash is consumed only when immediately followed by digits. Used to form the `mast/3` literal in the `lang:` header (the lexer is permissive — `mast/N` for any digits is tokenized; the lint validator restricts to mast/3).
  - Dotted identifiers — a single interior dot is absorbed into the `Ident` when followed by another identifier start. `foo.bar` is one `Ident`; `a.b.c` is `Ident` then `Illegal` then `Ident` (at most one dot per token, per `lang-sci` R1).
- `FileRef`: reads from `@` until any whitespace, newline, or `]`. Supports `@file=path#Symbol` and `@file=path:Method` as one atomic token.
- `String`: the full literal **including** the surrounding double quotes. Missing closing quote before EOL emits `Illegal`.
- `PipeString`: `|` pipe-block body read verbatim across lines (interior newlines preserved, no escape processing). Each content line is a `|`-prefixed line at the block's required depth; `read_pipe_string` stops at the first line that is not a pipe line at that depth. The token spans multiple source lines (`end_line > line`). A `|` at column 0 or the wrong depth emits `Illegal`. (The mast/2 `TripleString` / `"""` kind no longer exists.)
- Blank lines (consecutive `\n` at col 1) are skipped, not emitted as extra `Newline` tokens.
- Whitespace-only lines (spaces followed by newline or EOF) are skipped.
- A standalone period emits `Illegal` (there is no `Dot` token kind).

### Formatter idempotency

`format::format()` produces canonical output: fixed block order via `FORMAT_ORDER`, 2-space indentation, empty blocks omitted, trailing newline guaranteed. `format(parse(format(parse(input)))) == format(parse(input))` must always hold (a `proptest` property test under `lang/format/tests/format_test.rs` enforces this). Position info is lost during formatting (not round-tripped). The header emits core fields (`lang`, `spec`, `title`, `status`, `version`, `extends`) first, then any extension fields in document order. `multiline` (pipe-block) values are re-emitted with `| ` framing and their prose is reflowed to the configurable `line_width` budget (default 180) via `reflow_pipe_block` / `format_with_width` (`prose-width`, `lang-format`). For per-block emit helpers, see `lang/format/src/lib.rs`.

### Grammar's 200-line hard limit

Two EBNF files ship, both exposed from `grammar/src/lib.rs` via `include_str!`:

- `grammar/spec-v3.ebnf` (`mast_grammar::EBNF_V3`) — the **live mast/3 grammar** the migration ships, covering `.mspec`, `.march`, and `.mtypes` in one grammar. Hard cap ≤200 lines *and* a tighter ≤190-line headroom gate (`grammar_v3_line_count_under_200`) so future productions have room to land.
- `grammar/spec.ebnf` (`mast_grammar::EBNF`) — the **frozen mast/2 reference**, kept under the same ≤200-line cap (`grammar_line_count_under_200`).

Both gates live in `grammar/tests/line_cap.rs`; check `.lines().count()` before adding a production (exact counts drift, so don't hard-code them here). Every new production rule must earn its place. The grammar is ISO 14977 EBNF (comma for concatenation, `|` for alternation, `{}` for repetition, `[]` for optional). See `specs/grammar-contract.mspec`.

## How to add a new block type

Order matters: AST (with its growing constants — the type system gates every consumer) → parser → format → debug → tests. Concretely:

1. `lang/ast/` — add a `BlockKind` variant and grow `ALL`, `PARSE_ORDER`, `FORMAT_ORDER`, `VALIDATOR_ORDER`; add `SpecFile` fields.
2. `lang/parser/` — add a `KW_*` constant (in `KNOWN_KEYWORDS` and `HEADER_TERMINATORS`); write `parse_*_block` returning `Result<Parser<Active>, Parser<Bailed>>`; wire it into the `parse_spec_file` dispatch.
3. `lang/format/` — add a `FORMAT_ORDER` arm and an `fmt_*_entry` helper.
4. `lang/debug/` — add printer methods and call from `spec_file()`.
5. Tests — fixture under `lang/testutil/testdata/` (plus an `include_str!` arm in `read_fixture`); parser, format, and debug tests in the respective sub-crates.

## Testing

Fixtures are embedded via `lang/testutil/src/lib.rs` (`include_str!` of `testdata/{valid,invalid}/`) — adding or removing a golden requires editing `read_fixture` and the corresponding `corpus_goldens` test in the same change. The format crate carries a proptest round-trip (`parse → format → parse → format == previous`); the parser crate carries `corpus_no_parse_errors` over the on-disk `specs/` tree; the debug crate enforces per-token coverage in `corpus_goldens`. See `lang/<sub>/tests/` for the full set.

## Pitfalls

- **Don't add keyword token kinds.** The lexer must emit `Ident` for all words. Adding a `Type::KeywordGiven` variant breaks the soft keyword strategy.
- **Don't validate semantics in the parser.** Unknown status, empty blocks, and bad boundary directions are the linter's job. The parser must produce a partial AST even for invalid input — `Direction::Unknown(s)`, `Lifecycle::Unknown(s)`, and the permissive `SpecId`/`RuleId` constructors are the §8.1 escape hatches.
- **Block order is enforced at parse time**, not lint time. Out-of-order blocks emit `ParseError::BlockOutOfOrder`.
- **`version: Option<u32>` matters.** `version: None` means absent; `version: Some(0)` means explicitly `version 0`. The same `Option<T>` pattern applies to `SpecFile.extends`, `SpecFile.exports_pos`, and `Rule.cites_pos` — the pre-migration `*_set: bool` companion flags are gone. The wire format (`versionSet`, `extendsSet`, `extendsHasVersion`, `exportsSet`, `citesSet`, plus the flat `extendsId` / `extendsMinVersion` / `extendsPos` / `exportsPos` / `citesPos` fields) is preserved byte-identical via `SpecFileWire` / `RuleWire` and `From<SpecFile>` / `From<Rule>` adapters.
- **Multi-indent: 2N spaces = N `Indent` tokens.** The lexer emits one `Indent` per pair of spaces. 2 spaces = 1 Indent (block entries, Given/When/Then), 4 spaces = 2 Indents (constraints), 6 spaces = 3 Indents (continuation). The parser consumes these explicitly: e.g., constraints consume 2 Indent tokens, continuation lines consume 3.
- **No `Dedent` token.** Multi-level indentation is handled entirely by counting `Indent` tokens in the parser. The lexer does not emit any dedent signal.
- **`PARSE_ORDER` ≠ `VALIDATOR_ORDER`.** The parse/format orderings put Exports between Depends and Defines; the validator order puts Exports after Boundary. Do not "normalize" them — byte-parity against the Go oracle depends on the divergence.
- **Grammar line budget.** Before adding any production rule, check `.lines().count()` on the file you're editing — the live mast/3 grammar is `mast_grammar::EBNF_V3` (`grammar/spec-v3.ebnf`, ≤190-line headroom gate); the frozen mast/2 reference is `mast_grammar::EBNF` (`grammar/spec.ebnf`, ≤200). Both caps are hard constraints enforced by `grammar/tests/line_cap.rs`.
- **Typestate parser bailout.** Once `Parser<Active>` accumulates `MAX_ERRORS = 10` errors, it transitions to `Parser<Bailed>` and only `finalize()` is callable. New `parse_*_block` methods must consume `Parser<Active>` and return `Result<Parser<Active>, Parser<Bailed>>` — propagate via `?`.

## Dependencies

For the dependency edges, see `lang/Cargo.toml` and each sub-crate's `Cargo.toml`.

**Must NOT depend on:** `mast-lint*`, `mast-cli`, `mast-cmd-mast`, `mast-index`, `mast-store`, `mast-inspect`. The `lang/` tree is the language frontend leaf — nothing here depends on packages outside its own subtree, the workspace deps, and the standard library. Enforced by bazel `visibility` package_groups in the root `BUILD.bazel`: the `cli_consumers`, `lint_consumers`, `store_consumers` groups exclude `//lang/...`, so a forbidden dep edge fails at `bazel build` analysis time.

<!-- MAST:BEGIN -->
<!-- MAST:GENERATED -->
<!-- This zone is auto-generated by `mast context render`. Do not edit by
     hand -- re-render replaces between MAST:BEGIN and MAST:END only. -->

## Targets in `lang/` (9 files, 64 target chips)

### `lang/ast/src/lib.rs`

- `cites` $ast [active] -- Rule-to-rule citations with content-pinning via mast.lock
- `custom-headers` $ast [active] -- Unified header fields with core and extension schemas
- `design-lifecycle` $ast [active] -- Design-doc-as-anchor lifecycle: AnchorKind ADT, naming convention,...
- `gov-constitution` $ast [active] -- Constitution spec kind: Tiers block, tier total order, and kind-indexed...
- `lang-ast` $boundary_entry [active] -- AST data model and position tracking
- `lang-ast` $constraint [active] -- AST data model and position tracking
- `lang-ast` $header_field [active] -- AST data model and position tracking
- `lang-ast` $pos_struct [active] -- AST data model and position tracking
- `lang-ast` $rule [active] -- AST data model and position tracking
- `lang-ast` $rule_segment [active] -- AST data model and position tracking
- `lang-ast` $spec_file [active] -- AST data model and position tracking
- `lang-march` $march_ast [active] -- L6 architecture layer: .march file format, unified parser entry with...
- `lang-sci` $ast_constraint [active] -- Language augmentation: success criteria, invariants, and multi-line...
- `lang-sci` $ast_specfile [active] -- Language augmentation: success criteria, invariants, and multi-line...
- `lint-kind-dispatch` $effective [active] -- Kind-indexed per-file lint dispatch: SpecKind enum, exhaustive...
- `lint-kind-dispatch` $from_spec [active] -- Kind-indexed per-file lint dispatch: SpecKind enum, exhaustive...
- `lint-kind-dispatch` $spec_kind [active] -- Kind-indexed per-file lint dispatch: SpecKind enum, exhaustive...
- `march-typing` $ast_ext [pending] -- Component type system for .march: polymorphic keywords, composes...

### `lang/debug/src/lib.rs`

- `debug` $tree [active] -- AST debug printer: S-expression tree for parser development

### `lang/format/src/lib.rs`

- `cites` $formatter [active] -- Rule-to-rule citations with content-pinning via mast.lock
- `custom-headers` $template [active] -- Unified header fields with core and extension schemas
- `gov-constitution` $formatter [active] -- Constitution spec kind: Tiers block, tier total order, and kind-indexed...
- `lang-format` $fmt_boundary [active] -- Canonical formatter and idempotency law
- `lang-format` $fmt_constraint [active] -- Canonical formatter and idempotency law
- `lang-format` $fmt_define [active] -- Canonical formatter and idempotency law
- `lang-format` $fmt_invariant [active] -- Canonical formatter and idempotency law
- `lang-format` $format_with_width [active] -- Canonical formatter and idempotency law
- `lang-format` $reflow_pipe_block [active] -- Canonical formatter and idempotency law
- `lang-format` $render_segments [active] -- Canonical formatter and idempotency law
- `lang-format` $render_status_chip [active] -- Canonical formatter and idempotency law
- `lang-format` $spec_function [active] -- Canonical formatter and idempotency law
- `lang-format` $spec_template [active] -- Canonical formatter and idempotency law
- `lang-sci` $formatter [active] -- Language augmentation: success criteria, invariants, and multi-line...
- `march-typing` $format_ext [pending] -- Component type system for .march: polymorphic keywords, composes...
- `mast-governance` $formatter [active] -- mast-spec project governance constitution
- `prose-width` $format_with_width [active] -- Prose line-width policy: configurable budget, width-aware pipe reflow,...
- `prose-width` $reflow_pipe_block [active] -- Prose line-width policy: configurable budget, width-aware pipe reflow,...

### `lang/layer-dispatch/src/lib.rs`

- `lang-march` $layer_dispatch [active] -- L6 architecture layer: .march file format, unified parser entry with...
- `lang-parser` $parse_file [active] -- Parser contract and structural guarantees

### `lang/lexer/src/lib.rs`

- `lang-lexer` $lexer_new [active] -- Lexer tokenization contract and soft-keyword strategy
- `lang-lexer` $lexer_next [active] -- Lexer tokenization contract and soft-keyword strategy
- `lang-march` $lexer_ext [active] -- L6 architecture layer: .march file format, unified parser entry with...
- `lang-sci` $lexer [active] -- Language augmentation: success criteria, invariants, and multi-line...
- `mast-governance` $lexer [active] -- mast-spec project governance constitution

### `lang/parser/src/lib.rs`

- `cites` $parser [active] -- Rule-to-rule citations with content-pinning via mast.lock
- `custom-headers` $parser [active] -- Unified header fields with core and extension schemas
- `design-lifecycle` $parser [active] -- Design-doc-as-anchor lifecycle: AnchorKind ADT, naming convention,...
- `gov-compliance` $parse_compliance_prefix [active] -- Compliance certification: certify/pending/waive states, ratchet...
- `gov-constitution` $parser [active] -- Constitution spec kind: Tiers block, tier total order, and kind-indexed...
- `gov-domain-enforcement` $parser [active] -- Domain enforcement: roots, enforces headers, governance binding through...
- `lang-march` $parser_ext [active] -- L6 architecture layer: .march file format, unified parser entry with...
- `lang-parser` $parse [active] -- Parser contract and structural guarantees
- `lang-parser` $parse_spec_file [active] -- Parser contract and structural guarantees
- `lang-parser` $skip_to_next_keyword [active] -- Parser contract and structural guarantees
- `march-typing` $parser_ext [pending] -- Component type system for .march: polymorphic keywords, composes...
- `mast-governance` $parser [active] -- mast-spec project governance constitution

### `lang/parser/tests/it/parser_test.rs`

- `lang-testutil` $parse_all_goldens [active] -- Fixture conventions and test embedding

### `lang/testutil/src/lib.rs`

- `lang-testutil` $fixtures_fs [active] -- Fixture conventions and test embedding
- `lang-testutil` $read_fixture [active] -- Fixture conventions and test embedding
- `lang-testutil` $write_file [active] -- Fixture conventions and test embedding
- `lang-testutil` $write_mast_toml [active] -- Fixture conventions and test embedding

### `lang/token/src/lib.rs`

- `lang-token` $token_struct [active] -- Token type enum and Token struct contract
- `lang-token` $token_type [active] -- Token type enum and Token struct contract
- `lang-token` $type_string [active] -- Token type enum and Token struct contract

Specs MUST be read/written via `mast spec read|create|write|patch|delete` -- parse, lint, format runs before bytes land on disk.

## Discovering the CLI

- `mast --help` lists the closed top-level command set (verbs and noun-groups).
- `mast <command> --help` lists subcommands and flags within a group -- e.g. `mast spec --help`, `mast list --help`, `mast describe --help`, `mast context --help`.
- The closed verb set is normative -- if a command is not surfaced by --help, it does not exist. Agents MUST NOT invent CLI invocations.

## Discovery pointers

- `mast spec read <id> [--with-rules]` -- full spec content.
- `mast spec read <id> --with-blocked-by` -- non-Active specs in this one's transitive `Depends on` and `extends` closure; empty = ready to ship.
- `mast describe cited-by <spec> R<n>` -- rules elsewhere that cite this rule (content-pinned).
- `mast describe cites <spec> R<n>` -- what a rule depends on.
- `mast describe inbound <id>` -- every inbound relationship for a spec.
- `mast graph <id> --edge deps --direction out` -- walk the dependency graph.
<!-- MAST:END -->
