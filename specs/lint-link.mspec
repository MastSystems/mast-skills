spec: lint-link
title: CLI rendering of lint results: text formatting plus exit code
status: active
version: 1

uses { component:Linker } from lint

Targets
  $lint @file=cli/src/lint.rs#run_lint_check

Define
  lint_result: a finding returned by the lint-check library carrying severity , message , line number , and either a per-file File path or a linker SpecID attribution
  per_file_row_format:
    | the human-readable rendering for a {lint_result} whose File is populated ; the format is `<file>:<line>: <severity>: <message>` with a single space after each colon
  linker_row_format:
    | the human-readable rendering for a {lint_result} whose SpecID is populated ; the format is `link: spec <specID>: <severity>: <message>` with a single space after each colon ,
    | distinguishing linker findings from per-file findings
  graph_level_row_format:
    | the human-readable rendering for a {lint_result} that has neither File nor SpecID populated , such as a discovery-error finding ; the format is `<severity>: <message>`
  text_format:
    | the union of {per_file_row_format} , {linker_row_format} , and {graph_level_row_format} ; the CLI selects which row form to emit based on attribution fields and never
    | inspects the message
  exit_code:
    | the process exit status produced by the lint CLI ; 1 when any error-severity {lint_result} is present , 0 otherwise on the non-strict path , and 1 when any warning-severity
    | {lint_result} is present and the caller passed --strict

Boundary
  in: CLI-layer formatting of {lint_result} entries into text per {text_format} , and the {exit_code} policy including the --strict variant
  out:
    | discovery , per-file lint validators , linker phases , severity assignment , and the assembly of the {lint_result} slice ; these are owned by lint-check , lint-per-file ,
    | lint-linker-phases , and lint-linker-verify

Compliance mast-governance
  certified: yes

Invariant I1.attribution_drives_format [active]
  | the CLI selects between {per_file_row_format} , {linker_row_format} , and {graph_level_row_format} solely by inspecting which of File and SpecID is populated ; the CLI MUST NOT
  | pattern-match on the message text to decide the row form

Invariant I2.severity_passthrough [active]
  the CLI renders the severity word produced by lint-check unchanged ; the CLI MUST NOT downgrade or upgrade severity based on message content

Invariant I3.no_clean_banner [active]
  | when no error-severity finding is present the CLI emits any warning rows and exits 0 on the non-strict path with no "clean" banner or summary line ; the absence of error rows
  | is the success signal

Rule R3 [active $lint]
  Given lint-check returns a {lint_result} with a populated SpecID
  Then surface it under {linker_row_format} attributed to its spec ID
    MUST format_text: the row is emitted as `link: spec <specID>: <severity>: <message>` so the leading `link:` token distinguishes linker findings from per-file findings
    MUST severity_passthrough: the rendered severity is the severity reported by lint-check ; the CLI MUST NOT rewrite it
    MUST shadowing_passthrough: shadowing findings already carry warning severity from the linker verify phase and the CLI renders them as warnings without any special-case branch

Rule R4 [active $lint]
  Given lint-check returns no error-severity {lint_result} entries
  Then the CLI emits any warning findings under {text_format} and the {exit_code} is 0 on the non-strict path
    MUST silent_success: the CLI MUST NOT produce a "clean linker" banner or summary line ; absence of error findings is the success signal
    MUST strict_upgrade:
      | when the caller passes --strict and at least one warning-severity {lint_result} is present the {exit_code} MUST be 1 ; without --strict warning-only output exits 0

Rule R5 [active $lint]
  Given lint-check returns a {lint_result} that has neither File nor SpecID populated
  Then surface it under {graph_level_row_format} with no attribution prefix
    MUST format_text: the row is emitted as `<severity>: <message>` with neither a file path , a line number , nor a `link: spec` prefix
    MUST applies_to: this row form is used for discovery-error findings and for any future graph-level finding whose source position cannot be attributed to a single spec
