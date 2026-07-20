spec: prose-width
title: Prose line-width policy: configurable budget, width-aware pipe reflow, and raw-scan lint
status: active
version: 2

Targets
  $check_prose_width @file=lint/src/lib.rs#check_prose_width
  $default_line_width @file=cfg/src/lib.rs#DEFAULT_LINE_WIDTH
  $format_with_width @file=lang/format/src/lib.rs#format_with_width
  $reflow_pipe_block @file=lang/format/src/lib.rs#reflow_pipe_block

Depends on
  lang-format >= 1

Define
  line_width: the prose line-width budget in columns, read from mast.toml key `line_width` (a positive integer at least 40), defaulting to 180 when absent
  in_scope_prose: Define values, Boundary values, constraint values, invariant body text, and open-marker values
  pipe_block: a verbatim multi-line value written as a run of indented `| body` lines; the linter applies the width gate to each physical body line individually
  anchor_depth: the indentation level of the key that owns a pipe block; pipe lines sit at anchor depth plus one indent
  width_aware_reflow:
    | the opt-in formatting mode entered through `format_with_width` / `format_spec_with_width`: pipe-block bodies are joined into flat text and greedily re-wrapped so every
    | `indent + "| " + content` line fits within {line_width}; the bare `format` / `format_spec` entry points never reflow and emit pipe bodies verbatim

Boundary
  in: the mast.toml `line_width` key ; the per-file linter raw-scan gate on every physical line ; the References and Targets @file= line exemption by node kind
  in: the {width_aware_reflow} mode and its wiring into `mast lint fmt --write` and the `mast lint ci` format-check
  out: reflow of inline (non-pipe-block) prose values ; header fields such as `title:` ; structural `uses` statements ; .march edge `note:` fields

Invariant I1.idempotent_reflow [retired]
  this invariant governed the original formatter reflow path that was removed mid-migration; it is superseded by I2 now that width-aware reflow shipped via `format_with_width`

Invariant I2.reflow_fixed_point [active]
  for any AST and any width, `format_with_width(parse(format_with_width(ast, w)), w)` is byte-identical to `format_with_width(ast, w)` ; reflow at a fixed width is a fixed point

Rule R1 [active $default_line_width]
  Given a project sets `line_width` in mast.toml
  Then the linter width gate MUST use that value, falling back to 180 when the key is absent
    MUST positive_minimum: a `line_width` below 40 or not a positive integer MUST be rejected at config load with `InvalidLineWidth`
    MUST single_default: the default 180 MUST agree across `mast_config` and `mast_lint_schema` so the linter is consistent
    success.default_is_180: with no `line_width` key, `mast_config::DEFAULT_LINE_WIDTH` equals 180

Rule R2 [active $format_with_width]
  Given any prose value is formatted through the bare `format` or `format_spec` entry points
  Then the formatter MUST NOT insert or remove line breaks in prose values
    MUST no_width_input: the bare entry points read no width parameter; reflow is opt-in via `format_with_width` only
    MUST verbatim_pipe: under the bare entry points, pipe-block bodies are emitted byte-identically to what was parsed; no re-joining or re-wrapping occurs

Rule R3 [active $check_prose_width]
  Given any physical line in {in_scope_prose} is longer than {line_width} columns
  Then the linter MUST emit a prose-line-too-wide error for that line
    MUST any_line_any_context: the check applies to every physical line including pipe-block body lines
    MUST exempt_refs_by_construct: References-block and Targets-block @file= lines are exempt by node kind, not by substring sniff
    MUST no_geometry: raw source lines are measured as-read; the formatter never re-derives line lengths from geometry
    success.pipe_body_flagged: a 200-column pipe-block body line at `line_width = 180` produces exactly one `prose-line-too-wide` error

Rule R4 [retired]
  Given a clause does not fit inline within {line_width}
  Then this rule is retired; its successor is the {width_aware_reflow} contract in R6

Rule R5 [retired]
  Given a legacy corpus predates the policy
  Then this rule is retired; corpus migration is handled by the Phase 5 converter

Rule R6 [active $format_with_width $reflow_pipe_block]
  Given a corpus is formatted via `mast lint fmt --write` or format-checked via `mast lint ci`
  Then the CLI MUST format through `format_with_width` using the project-configured {line_width} so pipe-block bodies are reflowed to fit the budget
    MUST greedy_wrap:
      | `reflow_pipe_block` preserves each authored `\n`-separated body line verbatim when `indent + "| " + content` fits {line_width} , and greedily packs words only within
      | an over-budget line ; words never migrate across authored line breaks , so the width path agrees with the bare write path on any body whose lines all fit the budget
    MUST oversize_word: a single word that alone exceeds the available budget is emitted on its own line ; reflow always terminates
    MUST pipe_blocks_only: reflow touches pipe-block bodies exclusively ; inline values, header fields, and rule text are never re-wrapped
    MUST ci_agreement: `mast lint fmt --write .` followed by `mast lint ci .` passes the format-check ; both paths share the same configured width
    success.reflow_idempotent:
      | the `pipe_block_reflows_to_width` test in `lang/format/tests/format_test.rs` asserts every reflowed line fits the budget, word sequence is preserved, and a
      | parse-then-reformat round-trip at the same width is byte-identical
