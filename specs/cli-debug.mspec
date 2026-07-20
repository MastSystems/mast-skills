spec: cli-debug
title: CLI internal debug subcommand: single-file AST S-expression printer wiring
status: active
version: 1

uses { component:Internal } from cli

Targets
  $internal_debug_cmd @file=cli/src/lib.rs
  $run_internal_debug @file=cli/src/internal.rs#run_internal_debug
  $run_lint_debug @file=cli/src/lint.rs#run_lint_debug

Depends on
  debug >= 1
  lang-parser >= 1
  cli-api-contract >= 1

Define
  subcommand: the debug node in the hidden `internal` clap command tree , accepting exactly one positional file path and no flags ; reached as `mast internal debug <path>`
  debug_mode: the single behavior of the {subcommand} , calling the parser then the tree function on one file and writing its S-expression to stdout
  file_argument: the single positional path passed to the {subcommand} , forwarded unchanged to $run_internal_debug as its path argument
  stdout_output: text written to the standard output stream passed into $run_internal_debug as its second argument
  stderr_output: text written to the standard error stream passed into $run_internal_debug as its third argument
  parse_diagnostic: a single error value returned by the parser for the {file_argument} , rendered to {stderr_output} prefixed with the path and a colon
  thin_forward:
    | the property that $run_internal_debug performs no work of its own beyond forwarding to $run_lint_debug , so the byte-for-byte AST-dump output is identical to the
    | pre-extraction shape

Boundary
  in:
    | the topology of the `mast internal debug` clap subcommand , its exact-one positional argument shape , the absence of any flag set , the stdout-and-stderr split on parse
    | failure versus success , the {thin_forward} delegation contract , and the mapping of the runner return value onto a process exit code via cli-api-contract R7
  out:
    | the S-expression emission semantics for each AST node , which belong to debug ; the parser algorithm , which belongs to lang-parser ; the tree function algorithm itself ,
    | which is fully specified by debug ; the visibility rule that places `internal` in the hidden namespace , which belongs to cli-api-contract R1 `internal_hidden`

Compliance mast-governance
  certified: yes

Invariant I1.single_file_only [active]
  the {subcommand} reads exactly one file per invocation and never expands directories

Invariant I2.clean_success [active]
  on a successful parse , {stderr_output} is empty and the process exit code is 0

Invariant I3.thin_forward [active]
  $run_internal_debug honors {thin_forward} so the debug subcommand has a single implementation site reused via {subcommand}

Rule R1 [active $internal_debug_cmd]
  Given a user invokes the `mast internal debug` {subcommand} on the command line
  Then the {subcommand} requires exactly one positional argument and carries no flag set of its own
    MUST args: the clap derive enforces exactly one positional argument ; zero or two-plus arguments are rejected at parse time before the runner is called
    MUST no_flags:
      | the {subcommand} defines no flags of its own beyond the global {global_flag} set declared on the top-level `Cli` ; in particular there is no `--format` flag and no
      | `--write` or `--check` flag
    MUST hidden_namespace:
      | the {subcommand} lives under the hidden `internal` namespace per cli-api-contract R1 `internal_hidden` ; it does NOT appear in `mast --help` and its surface is explicitly
      | unstable

Rule R2 [active $internal_debug_cmd $run_internal_debug]
  Given the {subcommand} receives a valid single {file_argument}
  Then the dispatcher forwards the argument unchanged to $run_internal_debug along with the writers configured on the dispatcher
    MUST no_directory_expansion:
      | the {subcommand} never calls discovery or `std::fs::metadata` to classify the argument as a file or directory ; the path is handed to $run_internal_debug verbatim
    MUST single_file: exactly one path is processed per invocation , so {debug_mode} never emits output for more than one spec file
    MUST writer_forward:
      | the stdout writer and the stderr writer are taken from the dispatcher's `out` and `err` parameters so tests and other callers can capture them by passing `Vec<u8>` per
      | cli/AGENTS.md

Rule R3 [active $run_lint_debug]
  Given $run_lint_debug is called and the parser returns one or more errors for the {file_argument}
  Then write each error to {stderr_output} as a {parse_diagnostic} and return 1 without writing any tree output
    MUST rendering: each {parse_diagnostic} line has the form `<path>: <error-text>` , matching the format used by other runners in the same file
    MUST no_tree: no bytes are written to {stdout_output} when the parser reports at least one error
    MUST return_one: $run_lint_debug returns the integer 1 in this case ; cli-api-contract R7 `user_error_path` maps that value to process exit code 1

Rule R4 [active $run_lint_debug]
  Given $run_lint_debug is called and the parser returns no errors for the {file_argument}
  Then call the tree function on the parsed spec and write its S-expression output to {stdout_output}
    MUST delegate: the S-expression bytes are produced by the `tree` function from debug ; $run_lint_debug does not format or transform the string before writing
    MUST return_zero: $run_lint_debug returns the integer 0 in this case ; cli-api-contract R7 `success_path` maps that value to process exit code 0
    success.stdout_has_tree: {stdout_output} contains the exact string returned by `tree` for the parsed spec
    success.stderr_empty: {stderr_output} receives no bytes in this case

Rule R5 [active $run_internal_debug]
  Given the codebase has both $run_internal_debug and $run_lint_debug
  Then $run_internal_debug MUST honor {thin_forward} so the debug subcommand has exactly one implementation reachable through {subcommand}
    MUST thin_body: $run_internal_debug's body is exactly a call to $run_lint_debug with the same `path` , `out` , and `err` arguments ; no other behavior is added
    MUST byte_identity: a successful `mast internal debug <path>` invocation produces the same bytes on {stdout_output} as a direct call to $run_lint_debug with the same path
    open: $run_lint_debug remains defined in `cli/src/lint.rs` for historical reasons (`lint`-family file shared the parser path) ; whether to relocate it to `cli/src/internal.rs`
    open: and inline $run_internal_debug is a code-organization decision deferred to a future iter
