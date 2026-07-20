spec: cli-ci
title: CLI ci gate orchestration and lint ci subcommand: combined format-check, cross-spec lint, AGENTS.md drift detection, and unified gate dispatch for CI pipelines
status: active
version: 3

uses { component:Ci, component:Lint } from cli

References
  $run_context_onboard @file=cli/src/context.rs#run_context_onboard
  $run_context_render @file=cli/src/context.rs#run_context_render
  $run_lint_ci @file=cli/src/lint.rs#run_lint_ci

Targets
  $ci_cmd @file=cli/src/lint.rs
  $run_fmt @file=cli/src/lint.rs#run_lint_fmt
  $run_check @file=cli/src/lint.rs#run_lint_check
  $exit_code @file=cli/src/lint.rs
  $gates_slice @file=cli/src/ci.rs#GATES
  $ci_dispatch @file=cli/src/ci.rs
  $allow_empty_guard @file=cli/src/lint.rs#run_lint_ci_with_opts

Depends on
  cli-fmt >= 1
  lint-link >= 1
  lint-check >= 1
  lang-format >= 1
  index-discovery >= 1
  cli-command-tree >= 1
  context-onboard >= 1
  cli-api-contract >= 1

Define
  ci_mode:
    | the combined one-pass pipeline invoked by the lint ci subcommand , running format-check , then cross-spec lint-check , then AGENTS.md context-drift detection on the same root
  subcommand: the ci node in the lint command tree , accepting at most one positional argument and a format flag
  root_argument: the optional positional path under which discovery runs , defaulting to the string dot when no argument is given
  format_flag: the string-valued flag named format , defaulting to text , forwarded to $run_check for rendering the lint output
  fmt_phase: the first phase of {ci_mode} , invoking $run_fmt in check mode across {root_argument} with output discarded so only its return code matters
  check_phase: the second phase of {ci_mode} , invoking $run_check across {root_argument} with the {format_flag} controlling its output rendering
  context_phase:
    | the third phase of {ci_mode} , invoking $run_context_onboard with check mode (rejects malformed or missing sentinels in any AGENTS.md under {root_argument}) then
    | $run_context_render with check mode (rejects stale zones whose content diverges from the current corpus) ; the phase return code is the maximum of the two sub-checks ; this
    | phase is what guarantees a spec amendment cannot land without a concurrent `mast context render .` to refresh every AGENTS.md zone
  combined_exit:
    | a non-zero exit code when any of {fmt_phase} , {check_phase} , or {context_phase} returns non-zero , or when {ci_mode} discovers zero spec files under {root_argument} without
    | the `--allow-empty` flag (R8 no-vacuous-pass) ; the code produced by $exit_code from the runner return value , so the gate never reports success having verified nothing
  allow_empty_flag:
    | the boolean flag named allow-empty on the lint ci {subcommand} , default false ; it is the operator's explicit affirmation that the repository intentionally has no specs yet
    | , so a discovery of zero spec files exits 0 instead of failing the gate
  stdout_output: text written to the standard output stream of the {subcommand}
  stderr_output:
    | text written to the standard error stream of the {subcommand} , used for all {fmt_phase} and {context_phase} diagnostics and any error-rendered {check_phase} text output
  gates:
    | the byte-pinned ordered set of CI gate identifiers exposed by $gates_slice ; exactly the seven entries `fmt` , `clippy` , `test` , `machete` , `keep-sorted` , `specs` ,
    | `perf` ; iteration order matches the slice declaration ; adding or removing a gate is a one-line edit to $gates_slice paired with a synchronized amendment to the rule that
    | pins the set
  subprocess_dispatch:
    | the mode in which a CI gate is run by spawning external commands via std::process::Command ; used by the six non-specs gates (cargo fmt , cargo clippy , cargo test , cargo
    | machete , keep-sorted , and the perf gate's cargo bench / cargo bloat orchestration) ; this is the one mast subcommand permitted to invoke subprocesses because its role is to
    | orchestrate external toolchain calls
  in_process_dispatch:
    | the mode in which a CI gate is run by calling a mast-internal function directly without spawning a subprocess ; used exclusively by the `specs` gate which calls $run_lint_ci
    | ; no other gate may be dispatched in-process

Boundary
  in:
    | the topology of the lint ci cobra subcommand , its single optional root argument , the format flag , and the three-phase pipeline that combines format-check , cross-spec lint
    | , and AGENTS.md context-drift detection ; the spec amendment guarantee that a stale or malformed AGENTS.md zone fails ci uniformly across the GitHub Actions workflow ,
    | lefthook pre-push , and direct local invocations of `mast lint ci` ; the top-level `mast ci` gate orchestrator with its byte-pinned {gates} set , optional single-gate
    | positional , fail-fast serial dispatch , {subprocess_dispatch} for five gates and {in_process_dispatch} for the specs gate , and the single-source contract that GitHub
    | Actions , lefthook pre-push , and contributor docs delegate to `mast ci <gate>` rather than inlining tool invocations
  out:
    | the per-file and linker semantics of {check_phase} , which belong to lint-link ; the formatter behavior and mode selection of {fmt_phase} , which belong to cli-fmt and
    | lang-format ; the lint debug subcommand , which belongs to cli-debug ; the classification rules and write-routing of {context_phase} , which belong to context-onboard and
    | context-render ; the high-level surface-convention rule that `ci` is a visible top-level verb , which belongs to cli-api-contract R1

Compliance mast-governance
  certified: yes

Invariant I1.exit_max_phases [amended]
  | {combined_exit} equals the maximum of the {fmt_phase} , {check_phase} , and {context_phase} return codes and the R8 no-vacuous-pass guard ; a failure in any phase -- or a
  | discovery of zero spec files without `--allow-empty` -- surfaces a non-zero exit

Invariant I2.no_write_mode [active]
  {ci_mode} never invokes $run_fmt , $run_context_onboard , or $run_context_render in write mode , so no file under {root_argument} is mutated by the ci subcommand

Invariant I3.context_drift_unified [active]
  | {context_phase} is the single source of truth for AGENTS.md drift detection across the GitHub Actions workflow , lefthook pre-push , and direct local `mast lint ci` invocations
  | ; redundant top-level workflow steps that ran $run_context_onboard or $run_context_render outside this phase are removed when this rule lands so the gate definition stays
  | unified

Invariant I4.gates_single_source [active]
  | the {gates} set declared by $gates_slice is the single source of truth for what counts as "ci passing" across GitHub Actions , lefthook pre-push , and local dev ; no call site
  | re-enumerates the gate list independently

Invariant I5.one_in_process_gate [active]
  exactly one gate (`specs`) is dispatched via {in_process_dispatch} ; all other gates are dispatched via {subprocess_dispatch}

Rule R1 [active $ci_cmd]
  Given a user invokes the lint ci {subcommand} with zero or one positional path
  Then
    | the {subcommand} accepts at most one positional argument , parses the {format_flag} , and binds the {root_argument} to the argument when present or to the string dot
    | otherwise
    MUST args: the command declares MaximumNArgs one so cobra rejects two or more positional arguments before invocation
    MUST flag: the flag set contains exactly one string flag named format , with default value the string text and allowed values the strings text and json
    MUST bad_format: when the format value is neither text nor json , print a diagnostic to {stderr_output} and exit with code 1 via $exit_code
    MUST silence: the subcommand uses SilenceUsage and SilenceErrors so cobra does not overlay its own error line on runner diagnostics

Rule R2 [active $ci_cmd $run_fmt]
  Given the {subcommand} begins {ci_mode} with a resolved {root_argument}
  Then
    | run {fmt_phase} by invoking $run_fmt on a single-element path slice containing {root_argument} , with the write flag false and the check flag true , and any stdout output
    | discarded
    MUST discard_stdout: {fmt_phase} stdout is sent to a discard writer so the only surfaced {fmt_phase} output is on {stderr_output}
    MUST check_mode: {fmt_phase} runs $run_fmt in its check mode , so no file is modified during ci
    MUST stderr: diagnostics from {fmt_phase} , including parse errors and non-canonical file listings surfaced through $run_fmt , are written to {stderr_output}

Rule R3 [active $ci_cmd $run_check]
  Given {fmt_phase} has completed with a return code
  Then
    | run {check_phase} by invoking $run_check on {root_argument} with a nil paths slice and the parsed {format_flag} , writing its rendered output to {stdout_output} and its
    | diagnostics to {stderr_output}
    MUST always_run: {check_phase} runs regardless of the {fmt_phase} return code , so both classes of failure are visible in one CI invocation
    MUST full_root: the paths slice passed to $run_check is nil , so per-file lint and the linker both run on every discovered spec under {root_argument}
    MUST format_forward: the parsed {format_flag} is passed through to $run_check unchanged

Rule R4 [amended $ci_cmd $exit_code]
  Given {fmt_phase} returned one code , {check_phase} returned another code , and {context_phase} returned a third code
  Then the {subcommand} returns the largest of the three phase codes and the R8 no-vacuous-pass guard , treating any non-zero value as failure
    MUST combined: the surfaced {combined_exit} equals the maximum of the three phase return codes and the R8 no-vacuous-pass guard
    MUST propagation: the {subcommand} wraps a non-zero value as an exit-code error so $exit_code maps it to the process exit code
    success.exit_matches_max: the process exit code equals the largest of the {fmt_phase} , {check_phase} , and {context_phase} return codes

Rule R5 [active $ci_cmd]
  Given an operator reads the output of a failing lint ci run
  Then the text on {stdout_output} and {stderr_output} lets them distinguish {fmt_phase} failures from {check_phase} failures and {context_phase} failures
    MUST stream_split:
      | {fmt_phase} output is confined to {stderr_output} because its stdout writer is the discard writer ; {check_phase} rendered lint results are written to {stdout_output} by
      | $run_check ; {context_phase} diagnostics (would-render and malformed lines from onboard and render) are written to {stderr_output}
    MUST no_interleave: the {subcommand} runs the three phases in sequence -- {fmt_phase} then {check_phase} then {context_phase} -- so their writes never interleave

Rule R6 [active $ci_cmd]
  Given {check_phase} has completed with a return code
  Then
    | run {context_phase} by invoking $run_context_onboard with check mode on {root_argument} , then invoking $run_context_render with check mode on {root_argument} , aggregating
    | the two return codes into a single phase code via maximum
    MUST always_run: {context_phase} runs regardless of the {fmt_phase} or {check_phase} return codes , so every class of failure surfaces in one CI invocation
    MUST onboard_first:
      | $run_context_onboard runs before $run_context_render so malformed sentinels are reported before stale-zone classification (render would otherwise classify a malformed-outer
      | file and emit a duplicate diagnostic)
    MUST check_mode: both calls run with the check flag true , so no AGENTS.md is mutated during ci
    MUST stderr: diagnostics from both sub-checks are written to {stderr_output} so {fmt_phase} , {check_phase} , and {context_phase} diagnostics all flow through the same stream
    MUST max_phase_code: the phase return code is the maximum of the two sub-check return codes ; a finding from either (would-change zone , malformed sentinels) surfaces non-zero
    MUST unified_gate:
      | any redundant standalone step that invokes $run_context_onboard or $run_context_render with check mode at the GitHub Actions workflow level , at the lefthook pre-push level
      | , or in any other CI-facing harness is removed when this rule lands ; {ci_mode}'s {context_phase} is the single gate

Rule R7 [active $ci_dispatch $gates_slice]
  Given the top-level `mast ci` namespace is invoked
  Then
    | it provides exactly the unified CI gate that GitHub Actions , lefthook pre-push , and local dev all delegate to ; the {gates} set is byte-pinned in $gates_slice and is the
    | single source of truth for what counts as "ci passing"
    MUST gate_set:
      | the {gates} set is exactly the seven entries `fmt` , `clippy` , `test` , `machete` , `keep-sorted` , `specs` , `perf` ; iteration order matches $gates_slice ; adding or
      | removing a gate is a one-line edit to $gates_slice and a synchronized amendment to this rule
    MUST optional_positional:
      | `mast ci` accepts at most one positional argument naming a gate ; when absent or equal to the string `all` , every gate in {gates} runs sequentially with fail-fast ; when
      | present and recognized , that single gate runs
    MUST unknown_gate_rejected:
      | an unrecognized positional value exits with the user-error code from cli-api-contract R7 and prints the available gate list to stderr ; the error MUST NOT silently fall
      | back to running everything
    MUST specs_gate_in_process:
      | the `specs` gate is dispatched via {in_process_dispatch} by calling $run_lint_ci directly ; the other six gates are dispatched via {subprocess_dispatch} (`cargo fmt` ,
      | `cargo clippy` , `cargo test` , `cargo machete` , `keep-sorted` , and the `perf` gate's cargo bench / cargo bloat orchestration) via std::process::Command
    MUST test_phase_flag:
      | the `test` gate accepts an optional `--phase` flag whose closed value set is exactly the four strings `build` , `unit` , `integration` , `doc` ; with no `--phase` the gate
      | runs `cargo test --workspace` unchanged from its historical default (build plus unit plus integration plus doc in one invocation) ; `--phase build` invokes `cargo test
      | --workspace --no-run` so test binaries compile without executing ; `--phase unit` invokes `cargo test --workspace --lib --bins` ; `--phase integration` invokes `cargo test
      | --workspace --tests` ; `--phase doc` invokes `cargo test --workspace --doc` ; the flag is parsed by clap on $ci_dispatch with the closed value set and is silently ignored
      | by every gate other than `test` so CI workflows can pass `--phase` unconditionally ; the rationale is per-phase duration measurement in GitHub Actions which reports
      | per-step timing , so each phase becomes its own workflow step delegating to `mast ci test --phase <p>` while local dev and lefthook continue to invoke `mast ci test` (no
      | flag) for the combined run
    MUST fail_fast_serial:
      | when running every gate sequentially , the first non-zero exit code aborts the remaining gates ; CI workflows that invoke `mast ci <single-gate>` see no fail-fast effect
      | because exactly one gate runs per invocation
    MUST exit_max_severity:
      | when more than one gate runs , the overall exit code equals the maximum gate exit code per cli-api-contract R7 ; combined with fail-fast , this means the overall exit
      | equals the first non-zero gate's code
    MUST single_source_contract:
      | GitHub Actions workflows (.github/workflows/) , lefthook pre-push commands (lefthook.yml) , and contributor docs (CONTRIBUTING.md) MUST invoke `mast ci <gate>` rather than
      | inlining the underlying tool invocation ; this is the contract that makes the gate set unified across the three call sites

Rule R8.no-vacuous-pass [active $allow_empty_guard]
  Given the {subcommand} resolves {root_argument} and discovers the spec files beneath it
  When zero spec files are discovered and the operator did not pass the {allow_empty_flag}
  Then the {subcommand} MUST NOT report success -- a gate that verified nothing exits non-zero instead of passing silently
    MUST fail_closed:
      | a discovery of zero spec files with no `--allow-empty` flag escalates {combined_exit} to the cli-api-contract R7 finding code 2 , never 0 ; this is the single guard that
      | makes a mangled path or an emptied specs_dir fail the gate instead of passing vacuously
    MUST allow_empty_optout:
      | with the {allow_empty_flag} set , zero discovered specs exits 0 and the runner prints a note to {stderr_output} recording that an empty discovery was explicitly permitted
    MUST resolved_report:
      | the failure diagnostic on {stderr_output} names the resolved discovery root so a mangled path or a moved specs_dir is visible to the operator , not silently green
    MUST defer_to_real_failure:
      | the guard escalates only an otherwise-zero exit ; when a phase already failed (for example a bare repo with no mast.toml exits 3 via {context_phase}) that failure's code
      | and message stand , because the maximum of that code and the guard's 2 is the larger phase code
    success.empty_fails: `mast lint ci` over an initialized project whose specs_dir holds zero `.mspec` files exits 2
    success.allow_empty_passes: `mast lint ci --allow-empty` over that same empty project exits 0
