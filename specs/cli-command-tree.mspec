spec: cli-command-tree
title: CLI clap command-tree assembly and exit-code plumbing
status: active
version: 2

uses { component:Dispatch } from cli

Targets
  $run @file=cli/src/lib.rs#run
  $dispatch_lint @file=cli/src/lib.rs#dispatch_lint
  $lint_command @file=cli/src/lib.rs#LintCommand

Define
  lint_command_enum:
    | the clap `Subcommand`-derived `LintCommand` enum in mast_cli that enumerates the lint subtree children -- `Check` , `Fmt` , and `Ci` ; the per-variant doc comments supply
    | clap help text per cli-api-contract R15 doc_comment_help
  check_subcommand: the `Check` variant that runs per-file lint rules and the cross-spec linker over the given paths
  fmt_subcommand: the `Fmt` variant that formats spec files , with the mutually exclusive `--write` , `--check` , `--diff` , `--stdout` flags and a variadic paths positional
  ci_subcommand: the `Ci` variant that takes at most one optional positional root and performs format-check followed by lint-check across all specs under the root
  dispatch_lint_fn: the `dispatch_lint` function that matches a parsed `LintArgs.subcommand` and routes each variant to its runner , returning the runner's `i32` exit code
  run_fn:
    | the exported `run(cli: Cli) -> i32` function -- the single dispatch entry point for the whole CLI ; it matches the top-level `Commands` enum and delegates the lint namespace
    | to {dispatch_lint_fn}
  exit_code_i32:
    | the `i32` value returned by every runner and threaded back through {dispatch_lint_fn} and {run_fn} to the binary entrypoint , where cmd/mast translates it into a process exit
    | via std::process::exit per cmd-mast-entrypoint
  single_source_of_truth:
    | the property that the clap-derived `LintArgs` / `LintCommand` types are the only declaration of the lint subtree shape , and both the standalone mast binary and any
    | in-process test harness reuse {run_fn} without duplicating the tree

Boundary
  in:
    | the clap-derived shape of the lint subtree ({lint_command_enum}) , the {dispatch_lint_fn} match arms , the {run_fn} top-level dispatch , the `i32` exit-code carrier threaded
    | to cmd/mast , and the single-source-of-truth property shared with cmd-mast-entrypoint
  out: the runtime behavior of each runner (concrete argument parsing , output shape , discovery semantics) , owned by cli-fmt , lint-check , and cli-ci
  out: the `mast internal debug` subcommand , which lives under the hidden internal namespace per cli-debug , not under the lint subtree
  out: the `mast cite` subcommand tree and its `ack` / `list` children , owned by the `cites` spec

Compliance mast-governance
  certified: yes

Invariant I1.single_source [active]
  {single_source_of_truth} holds ; the clap-derived `LintCommand` enum is the only declaration of the lint subtree shape

Invariant I2.i32_carries_exit [active]
  every lint runner returns an `i32` ; {dispatch_lint_fn} and {run_fn} thread that value unchanged to cmd/mast , which is the sole site that calls std::process::exit

Rule R1 [active $lint_command]
  Given the clap `LintArgs` parser is derived
  Then {lint_command_enum} declares exactly the children {check_subcommand} , {fmt_subcommand} , and {ci_subcommand}
    MUST three_children:
      | the `LintCommand` enum has exactly the `Check` , `Fmt` , and `Ci` variants ; the historical `debug` child is gone -- AST dump lives under `mast internal debug` per
      | cli-debug
    MUST derived_tree: the subtree is built via clap's `Subcommand` derive , not a hand-rolled constructor , per cli-api-contract R15 derive_macros
    MUST no_redeclared_globals:
      | no `LintCommand` variant redeclares a global flag ; the globals (`--root` , `--quiet` , `--verbose` , `--strict` , `--color`) live on the top-level `Cli` per
      | cli-api-contract R2

Rule R2 [active $lint_command]
  Given the {fmt_subcommand} declares its mode flags
  Then `--write` , `--check` , `--diff` , and `--stdout` are declared with clap `conflicts_with_all` so the conflict surfaces at help-render and parse time
    MUST clap_conflict: the mutual exclusion is a clap attribute per cli-api-contract R5 , not a runtime branch in the dispatcher body

Rule R3 [active $dispatch_lint]
  Given a parsed `LintArgs` reaches {dispatch_lint_fn}
  Then it matches the subcommand and routes each variant to its runner , returning the runner's `i32`
    MUST check_route: `Check` routes to the per-file lint plus linker runner , forwarding the global `--strict` flag per cli-api-contract R8
    MUST fmt_route: `Fmt` routes to the formatter runner , forwarding the four mode booleans and `--wrap`
    MUST ci_route: `Ci` resolves the root to its optional positional or the global `--root` , then runs the combined format-check plus lint-check pass per cli-ci

Rule R4 [active $run]
  Given the binary entrypoint calls {run_fn} with a parsed `Cli`
  Then {run_fn} matches the top-level `Commands` enum , delegates the lint namespace to {dispatch_lint_fn} , and returns the resulting {exit_code_i32}
    MUST single_dispatch: {run_fn} is the one dispatch entry point reused by the standalone binary and in-process test harnesses
    MUST exit_passthrough: the `i32` returned by the chosen runner is threaded back through {run_fn} unchanged ; {run_fn} never calls std::process::exit itself

Rule R5 [active $run]
  Given future maintenance adds or removes a lint subcommand
  Then the change is made on the clap-derived `LintCommand` enum and its {dispatch_lint_fn} arm , not in the binary entrypoint
    MUST single_source_of_truth: {lint_command_enum} is the single authority for the lint subtree shape per cmd-mast-entrypoint
