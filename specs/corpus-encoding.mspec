spec: corpus-encoding
title: Corpus encoding: ASCII-only input contract enforced by the AsciiBuffer refined newtype
status: pending
version: 1

References
  $pos_type @file=lang/ast/src/lib.rs#Pos
  $range_type @file=lang/ast/src/lib.rs#Range

Depends on
  diagnostic-surface >= 2
  lang-ast >= 2
  lang-lexer >= 2
  lang-parser >= 2
  lint-check >= 1

Define
  ascii_byte_set:
    | the byte range 0x09 (tab) , 0x0A (LF) , 0x0D (CR) , and 0x20 through 0x7E (printable ASCII) ; every byte in a `.mspec` , `.march` , or `.mtypes` file MUST lie in this set ;
    | any other byte is non-ASCII content from the perspective of this corpus
  ascii_buffer_type:
    | the refined newtype that wraps a `String` with a private inner field and a single fallible constructor ; the only path to construct an `AsciiBuffer` is `AsciiBuffer::parse(s:
    | String) -> Result<Self, NonAsciiByte>` ; there is no `From<&str>` , no `From<String>` , no `Deref<Target = String>` , and no public field ; the type lives in `lang/ast` so
    | every downstream crate that already depends on lang-ast can take `&AsciiBuffer` without adding a crate dep
  non_ascii_byte_error:
    | the typed error returned by `AsciiBuffer::parse` when the input contains a byte outside {ascii_byte_set} ; carries the offending byte value , the byte offset in the buffer ,
    | and the human-readable line and column for diagnostic surfacing ; derives `thiserror::Error` for the standard message shape
  parse_entry:
    | the unified parser entry point exported by `mast_lang_parser` that accepts `&AsciiBuffer` and dispatches on `FileKind` per lang-march ; this entry replaces the pre-refactor
    | `parse_str(input: &str , kind: FileKind)` signature
  lex_entry: the lexer entry point exported by `mast_lang_lexer` that accepts `&AsciiBuffer` ; this entry replaces the pre-refactor `lex(input: &str)` signature
  file_read_boundary:
    | the set of code sites that read corpus bytes from disk or from an editor buffer and turn them into an `AsciiBuffer` ; in v1 the set is exactly the file-read sites in
    | `mast_lint::load_io` , `mast_cli::run_lint_fmt` , and the future `lsp_adapter_crate` handlers ; every other site receives an already-constructed `AsciiBuffer` by reference
  non_ascii_finding:
    | the lint finding emitted when a buffer fails {ascii_buffer_type} construction ; severity Error , code `non-ascii-content` , attributed to the offending file via
    | {file_read_boundary} ; the pos and span are derived from {non_ascii_byte_error}'s line and col so the editor underlines the offending byte
  parse_dont_validate:
    | the reflex this spec ratifies ; refining the type at a known boundary is what diagonalises the codebase against the class of bug "what if the input contains a non-ASCII byte"
    | ; the alternative is to validate at every callsite , which is what the codebase did pre-refactor by silently calling `input.chars().collect()` in the lexer and producing
    | codepoint-indexed positions that are inconsistent with downstream tooling

Boundary
  in:
    | the {ascii_byte_set} contract for the corpus ; the {ascii_buffer_type} newtype shape and its constructor signature ; the {non_ascii_byte_error} typed-error shape ; the
    | {parse_entry} and {lex_entry} signatures that take `&AsciiBuffer` ; the {file_read_boundary} set that owns construction ; the {non_ascii_finding} surfacing contract
  out:
    | per-file lint validators , which belong to lint-per-file ; the cross-spec linker , which belongs to lint-linker-verify ; the LSP wire protocol shape , which belongs to
    | lsp-adapter ; the editor's UX for displaying the non-ASCII finding , which belongs to the editor ; the future `.minfra` infrastructure layer , which may relax the ASCII
    | restriction for deployment manifests but is out of scope today ; non-ASCII content support in any form , including UTF-8 multi-byte sequences , combining marks , and emoji ,
    | which v1 explicitly rejects

Invariant I1.ascii_only_corpus [active]
  | every byte read from a `.mspec` , `.march` , or `.mtypes` file as part of a {parse_entry} or {lex_entry} invocation lies in {ascii_byte_set} ; this invariant is enforced by
  | {ascii_buffer_type}'s private inner field -- there is no other path to construct an `AsciiBuffer` value than through `AsciiBuffer::parse` which scans every byte

Invariant I2.no_raw_str_entry [active]
  | the `mast_lang_lexer` and `mast_lang_parser` crates MUST NOT expose any public entry point that takes a raw `&str` of corpus content ; only `&AsciiBuffer` (and types that
  | contain one) are accepted ; this invariant is what makes the type-system proof "the input was checked" load-bearing

Invariant I3.single_construction_path [active]
  | `AsciiBuffer::parse` is the single construction path for `AsciiBuffer` values ; the type MUST NOT expose `pub fn new(s: String) -> Self` , `From<String>` , `From<&str>` , or
  | any other infallible conversion ; an infallible path defeats the purpose of the refinement

Invariant I4.no_partial_buffers [active]
  | `AsciiBuffer::parse` returns either a fully-verified buffer or the {non_ascii_byte_error} ; partial buffers (e.g. truncate-on-first-bad-byte) MUST NOT be constructible because
  | downstream consumers assume every byte is in {ascii_byte_set}

Rule R1 [pending]
  Given a corpus file (`.mspec` , `.march` , or `.mtypes`) is read from disk or from an editor buffer
  When the bytes are presented to the lexer or parser
  Then
    | the file-read site MUST construct an `AsciiBuffer` via `AsciiBuffer::parse` and pass `&AsciiBuffer` to the lexer or parser ; passing the raw bytes as `&str` is not a
    | permitted path because no such entry point exists
    MUST single_constructor:
      | `AsciiBuffer::parse(s: String) -> Result<Self, NonAsciiByte>` is the only construction path ; per `invariant.single_construction_path` the type MUST NOT expose
      | `From<String>` , `From<&str>` , `Deref<Target = String>` , a public inner field , or any other infallible conversion that would let a caller skip the byte scan
    MUST private_inner:
      | the inner `String` field is private ; downstream code reads the verified bytes via `AsciiBuffer::as_str(&self) -> &str` only ; the as_str return value lives within the
      | lifetime of the AsciiBuffer so callers cannot retain the borrow past a refinement boundary
    MUST byte_scan_anchored:
      | `AsciiBuffer::parse` walks every byte of its input once ; the first byte outside {ascii_byte_set} causes the function to return `Err(NonAsciiByte)` naming the offending
      | byte value , byte offset , and line/col ; per `invariant.no_partial_buffers` no truncate-and-return path is admitted
    success.parse_accepts_ascii:
      | `AsciiBuffer::parse("lang: mast/2\nspec: example\n".to_string())` returns `Ok(_)` ; the constructed `AsciiBuffer.as_str()` is byte-identical to the input string
    success.parse_rejects_emoji:
      | `AsciiBuffer::parse("title: hello \n".to_string())` returns `Err(NonAsciiByte { byte: 0xF0 , offset: 13 , line: 1 , col: 14 })` (or the analogous values for the first lead
      | byte of the 4-byte UTF-8 sequence) ; the offending position is the first non-ASCII byte , not the codepoint boundary
    success.parse_rejects_smart_quote:
      | `AsciiBuffer::parse("title: don\u{2019}t\n".to_string())` returns `Err(NonAsciiByte)` whose byte is `0xE2` (the first byte of the UTF-8 sequence for U+2019) ; smart quotes
      | are explicitly rejected even though they look ASCII-ish in many editors

Rule R2 [pending]
  Given a file read at the {file_read_boundary} returns bytes that fail {ascii_buffer_type} construction
  When the lint pass is invoked for that file
  Then
    | the linter MUST surface a single Severity::Error finding with code `non-ascii-content` attributed to the named file ; subsequent file-content processing (parser , per-file
    | lint validators , cross-spec linker for that file's contribution) MUST be skipped for that file because no `AsciiBuffer` can be constructed
    MUST finding_code:
      | the {non_ascii_finding}'s `FindingCode` variant is `NonAsciiContent` ; its `as_str()` projection is the wire string `non-ascii-content` ; the hint and example are populated
      | per diagnostic-surface R7 quality_gate so the burndown floor in `lint/tests/it/quality_gate_test.rs` advances in lockstep with this rule
    MUST severity_error:
      | the finding's severity is `Severity::Error` ; non-ASCII content is a corpus-contract violation , not a style warning ; treating it as a Warning would defeat the type-system
      | enforcement because the lint pass would continue to attempt to parse bytes the type system already rejected
    MUST position_from_error:
      | the finding's `pos` field carries the `line` and `col` from the `NonAsciiByte` error ; the `span` field carries a zero-extent `Range::point(pos)` because a one-byte
      | non-ASCII payload has no natural multi-byte extent in the ASCII-flat coordinate system
    MUST other_files_unaffected:
      | other files processed in the same `mast lint check` invocation continue to be linted normally ; a single non-ASCII file does NOT short-circuit the rest of the corpus
    success.smoke:
      | a `.mspec` file containing the byte `0xE2` (the UTF-8 lead byte for U+2019 / right single quotation mark) produces exactly one finding when passed to `mast lint check
      | <file>.mspec` ; the finding's wire-string `code` is `non-ascii-content` ; the process exits 2 per cli-api-contract R7 `exit_finding`

Rule R3 [pending]
  Cites diagnostic-surface.R1
  Given an `AsciiBuffer` is constructed and passed to the lexer or parser
  When the lexer emits a `Pos` or `Range` from a token's location
  Then
    | the `Pos.col` value equals the byte offset on its line plus one (lint `Pos` is one-indexed) , and equals the Unicode-codepoint count plus one , and equals the UTF-16
    | code-unit count plus one ; the three quantities are observationally identical because {ascii_byte_set} restricts the input to bytes where one UTF-8 byte equals one code point
    | equals one UTF-16 code unit
    MUST one_to_one_unit_equivalence:
      | for every byte in an `AsciiBuffer` , one UTF-8 byte equals one Unicode code point equals one UTF-16 code unit equals one LSP `Position.character` count ; this equivalence
      | is what makes the lsp-adapter R3 projection arithmetic underflow-free and unit-conversion-free
    MUST no_chars_collect_in_hot_path:
      | per `invariant.ascii_only_corpus` the lexer MUST NOT materialise `input.chars().collect()` into a `Vec<char>` because over an `AsciiBuffer` that's equivalent to walking the
      | bytes ; the chars-collect form was the source of the pre-refactor unit-mismatch bug and MUST be removed from the lexer hot path in lockstep with the {lex_entry} signature
      | change
    MUST pos_remains_one_indexed:
      | this rule does not change `Pos`'s coordinate convention (one-indexed line and col) ; only the equivalence between byte offsets and codepoint counts is newly load-bearing ,
      | and that equivalence is what {ascii_buffer_type} enforces
    success.position_unambiguous:
      | a `.mspec` file whose only content is the bytes `lang: mast/2\n` (13 bytes) parsed via {parse_entry} produces a header field token whose `Pos` is `Pos { line: 1 , col: 1 }`
      | and whose end-Pos is `Pos { line: 1 , col: 5 }` (one past the last byte of `lang`) ; the same bytes interpreted as codepoints or as UTF-16 code units would produce the same
      | numbers because the bytes are all ASCII

Rule R4 [pending]
  Cites lsp-adapter.R3
  Given the lsp-adapter spec declares `position_encoding = PositionEncodingKind::UTF8` and rests on the ASCII-only assumption per its `invariant.ascii_only_content`
  When the LSP adapter receives a `textDocument/didOpen` or `textDocument/didChange`
  Then
    | the adapter's preprocessing step MUST delegate to `AsciiBuffer::parse` rather than maintain its own byte-set scan ; the lsp-adapter's `ascii_filter` Define is implemented by
    | routing the editor's buffer bytes through this spec's {ascii_buffer_type} constructor and surfacing the {non_ascii_finding} on the LSP wire as a published Diagnostic
    MUST shared_implementation:
      | the adapter MUST NOT reimplement the byte-set scan ; per `invariant.no_raw_str_entry` the lexer and parser only accept `&AsciiBuffer` , so the adapter would have to call
      | `AsciiBuffer::parse` to produce one anyway ; this rule ratifies that delegation
    MUST diagnostic_projection_unchanged:
      | the lsp-adapter R3 projection from `Result` to `lsp_types::Diagnostic` is unchanged ; the `non-ascii-content` finding flows through the same diagnostic_projection field map
      | as every other lint finding ; the LSP wire shape carries no special case
    MUST single_byte_set:
      | the {ascii_byte_set} declared here is the single source of truth for which bytes the corpus admits ; if a future spec extends or restricts the set , the change lands here
      | and the lsp-adapter , lint , and cli paths inherit it without further amendment
    success.smart_quote_via_lsp:
      | when an editor sends a `textDocument/didChange` whose `contentChanges[0].text` contains the bytes for U+2019 , the adapter publishes exactly one `Diagnostic` whose `code`
      | is `non-ascii-content` and whose `range` covers the offending byte's position ; the lint pass for that buffer is skipped because no `AsciiBuffer` was constructed

Rule R5 [pending]
  Given the migration from raw-`&str` entry points to `&AsciiBuffer` entry points is a workspace-wide refactor
  When new code is added to the workspace
  Then
    | no new public function in `mast_lang_lexer` , `mast_lang_parser` , `mast_lint` , `mast_cli` , or any future LSP adapter crate MAY accept corpus bytes as `&str` ; any such
    | function MUST take `&AsciiBuffer`
    MUST archtest_guard:
      | the workspace's `internal/archtest` enforcement crate gains a test that scans the public APIs of the listed crates and rejects any function whose signature carries `&str`
      | or `String` in a parameter position whose name suggests buffer content (`input` , `source` , `content` , `bytes` , `buffer` , `text`) ; the test fails CI if a new entry
      | point is added with a raw-`&str` shape
    MUST grep_audit:
      | a one-time grep at refactor-land time confirms zero `mast_lang_lexer::lex(some_str)` or `mast_lang_parser::parse_str(some_str , ...)` callsites remain in the workspace ;
      | the migration is hard-cut , not bridged
    MUST test_fixture_helper:
      | `mast_lang_testutil` provides a helper that wraps fixture strings in `AsciiBuffer` via `AsciiBuffer::parse(s).expect("test fixture is ASCII")` ; tests use this helper
      | rather than open-coding the unwrap so a future helper change (e.g. propagating the error for negative-path tests) lands in one place
    open: whether the archtest guard runs as a unit test under `internal/archtest/tests/` or as a separate CI gate ; deferred to the implementation PR -- the existing
    open: `internal/archtest` cargo-test pattern is the path of least resistance
