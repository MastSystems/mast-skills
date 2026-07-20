spec: cli-fmt
title: CLI lint fmt subcommand: canonical formatting with stdout, write, and check modes
status: active
version: 1

uses { component:Lint } from cli

References
  $discover @file=index/src/lib.rs#discover

Targets
  $fmt_cmd @file=cli/src/lint.rs
  $run_fmt @file=cli/src/lint.rs#run_lint_fmt
  $exit_code @file=cli/src/lint.rs

Depends on
  lang-format >= 1
  lang-parser >= 1
  index-discovery >= 1
  cli-command-tree >= 1

Define
  subcommand: the fmt node in the lint command tree constructed by $fmt_cmd and wired with positional paths plus two boolean flags
  fmt_mode: the default behavior selected when neither the write nor the check flag is set , emitting canonical text for each input file to stdout
  write_mode: the behavior selected by the write flag , overwriting each input file in place with its canonical bytes
  check_mode: the behavior selected by the check flag , comparing canonical bytes to file bytes and listing every non-canonical file on stdout
  stdout_output: text written to the standard output stream passed into $run_fmt as the first writer argument
  stderr_output: text written to the standard error stream passed into $run_fmt as the second writer argument
  exit_code_exception: a non-zero return value produced by $run_fmt and lifted into a process exit code by $exit_code , signalling at least one error or one non-canonical file
  canonical_bytes:
    | the exact output string produced by invoking the formatter on a parsed spec file , compared byte-for-byte against the on-disk content in {check_mode} and {write_mode}
  directory_argument: a positional path whose std::fs::metadata reports a directory , expanded via $discover into the list of .mspec files underneath it
  file_argument: a positional path whose std::fs::metadata does not report a directory , passed directly to the parser without a spec file signature check

Boundary
  in: the topology of the lint fmt clap subcommand , the flag set , positional argument expansion , the three output modes , and the exit code contract
  out:
    | the canonical emission rules that define {canonical_bytes} , which belong to lang-format ; the lint check subcommand , which belongs to lint-link ; the lint ci subcommand ,
    | which belongs to cli-ci ; the lint debug subcommand , which belongs to cli-debug

Compliance mast-governance
  certified: yes

Invariant I1.three_modes_only [active]
  {fmt_mode} and {write_mode} and {check_mode} are the only three modes the subcommand can enter for a given invocation

Invariant I2.clean_stderr [active]
  a successful invocation of $run_fmt in {fmt_mode} writes zero bytes to {stderr_output}

Rule R1 [active $fmt_cmd]
  Given a user invokes the lint fmt {subcommand} with zero or more positional paths
  Then the {subcommand} accepts the paths as a variadic argument list and forwards them to $run_fmt along with the write , check , diff , and stdout boolean flags
    MUST flags:
      | the flag set contains exactly four booleans , named `--write` , `--check` , `--diff` , and `--stdout` , each defaulting to false ; when all four are false the {subcommand}
      | enters {fmt_mode}
    MUST exclusivity:
      | `--check` , `--diff` , and `--stdout` are pairwise mutually exclusive per cli-api-contract R5 `fmt_three_way` ; `--write` additionally conflicts with each of the other
      | three ; clap surfaces the conflict at help-render time and rejects offending invocations at parse time
    MUST exit_codes:
      | the {subcommand}'s exit code follows cli-api-contract R7 ; a successful pass returns 0 (success), parse or IO errors return 1 (user_error_path), and `--check` reporting a
      | non-canonical file returns 1 because the file-not-canonical signal is treated as a user-error

Rule R2 [active $run_fmt]
  Given $run_fmt receives a {directory_argument}
  Then expand the directory by delegating to $discover and append the returned .mspec paths to the list of files to process
    MUST delegation: use $discover rather than walking the filesystem directly
    MUST ordering: the order of expanded files follows the order produced by $discover
    MUST io_error: if std::fs::metadata or $discover returns an error for any path , write a diagnostic to {stderr_output} and return {exit_code_exception} with code 1 immediately

Rule R3 [active $run_fmt]
  Given $run_fmt receives a {file_argument}
  Then pass the path directly to the parser without any signature or extension check
    MUST parser_errors:
      | if the parser returns one or more errors for the path , write each error to {stderr_output} prefixed with the path , set the return code to 1 , and continue processing the
      | remaining files
    no_signature: a non-spec file passed to fmt surfaces as a parser error rather than a pre-flight rejection

Rule R4 [active $run_fmt]
  Given neither the write flag nor the check flag is set and a file parses successfully
  Then $run_fmt enters {fmt_mode} and writes the {canonical_bytes} for that file to {stdout_output}
    MUST no_read: do not read the original file contents in this mode
    MUST exit_zero: a successful {fmt_mode} pass over every file returns 0
    success.stdout_matches_canonical: the bytes written to {stdout_output} equal the {canonical_bytes} produced by the formatter on the parsed file

Rule R5 [active $run_fmt]
  Given the write flag is set and a file parses successfully
  Then $run_fmt enters {write_mode} , compares the {canonical_bytes} to the on-disk content , and overwrites the file when they differ
    MUST compare_first: read the file once and skip the write when the content already equals {canonical_bytes}
    MUST overwrite: when the content differs , write the {canonical_bytes} to the file in place and emit a reformatted notice to {stdout_output}
    MUST io_error:
      | a read or write error for a single file is recorded as an error for that file and causes the final return code to be 1 , but processing continues for remaining files

Rule R6 [active $run_fmt]
  Given the check flag is set and a file parses successfully
  Then $run_fmt enters {check_mode} , compares the {canonical_bytes} to the on-disk content , and lists non-canonical files
    MUST compare_only: never modify any file in {check_mode}
    MUST listing: for each file whose content differs from its {canonical_bytes} , print the path on its own line to {stdout_output} and set the return code to 1
    MUST io_error: a read error for a single file causes the final return code to be 1 ; processing continues for remaining files

Rule R7 [active $run_fmt $exit_code]
  Given $run_fmt completes for all files
  Then the {subcommand} converts a non-zero return value into an {exit_code_exception} so $exit_code surfaces the correct process exit code
    MUST propagation: a return of 0 yields no exception and a return of 1 yields an exception with code 1
    MUST stderr_only_errors: diagnostics describing parse , read , or write failures appear on {stderr_output} , not {stdout_output}
    success.exit_matches_return: the process exit code equals the value returned by $run_fmt

Rule R8 [pending]
  Given the `--diff` flag is set and a file parses successfully
  Then $run_fmt compares {canonical_bytes} to the on-disk content and , when they differ , emits a line-by-line diff of the file to {stdout_output} ; the file itself is not modified
    MUST compare_only: $run_fmt MUST NOT write to the file in diff mode , preserving the read-only contract of {check_mode}
    MUST diff_format:
      | each non-canonical file produces a diff prefixed with its path on {stdout_output} ; the diff format is the same one emitted by the workspace's internal `fmt_diff` helper
    MUST exit_one: any file whose content differs from its {canonical_bytes} causes the final return code to be 1 ; the listing on {stdout_output} is itself the signal of drift

Rule R9 [pending]
  Given the `--stdout` flag is set and a file parses successfully
  Then $run_fmt writes {canonical_bytes} to {stdout_output} without consulting or modifying the on-disk content
    MUST behavior_equivalence:
      | `--stdout` is semantically equivalent to the default {fmt_mode} ; the flag exists for explicit-intent invocations (e.g. `mast lint fmt --stdout file.mspec | ...`) where
      | omitting it would feel ambiguous
    MUST no_read: $run_fmt does NOT read the existing on-disk content in `--stdout` mode
    success.stdout_matches_canonical: bytes written to {stdout_output} equal {canonical_bytes} for the parsed file
