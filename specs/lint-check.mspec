spec: lint-check
title: Unified Check library API: per-file lint plus cross-spec linker with shared parsing
status: active
version: 1

uses { component:Check } from lint

Targets
  $check_entry @file=lint/src/lib.rs#check
  $result_type @file=lint/src/lib.rs#Result

Depends on
  index-discovery >= 1
  lang-parser >= 1
  lint-link >= 1
  lint-linker-phases >= 1
  lint-linker-verify >= 1
  lint-per-file >= 1

Exports
  check_entry
  check_result

Define
  check_entry:
    | the library function check in lint/src/lib.rs that accepts a repository root and an optional slice of paths and returns a flat Vec of Result values covering both per-file and
    | linker findings
  check_result:
    | a single entry in the Check return slice carrying Severity , Message , Line , a File field populated on per-file findings , and a SpecID field populated on linker findings
  per_file_scope:
    | the subset of spec files that receive per-file Lint validators on this Check invocation ; equal to every discovered spec when paths is nil and equal to the intersection of
    | paths with discovered specs when paths is non-nil
  linker_scope: the set of spec files visible to the linker ; always equal to every spec discovered under root regardless of whether paths is nil or non-nil
  shared_parse:
    | the invariant that each spec file is parsed exactly once per Check invocation and the resulting AST is shared between the per-file validators and the linker collect phase
  file_spec_id_exclusivity: the rule that a single check_result sets at most one of File or SpecID ; per-file validators populate File and linker verifiers populate SpecID
  result_ordering:
    | the ordering constraint that per-file check_result entries appear before linker check_result entries within the returned slice ; per-file entries are grouped by file in
    | discovery order and linker entries follow in the order produced by the linker phases
  severity_passthrough:
    | the rule that Check never rewrites the Severity of a Result based on message content ; the Severity emitted by a validator or verifier is copied unchanged into the returned
    | check_result
  check_short_circuit:
    | the behavior where a phase one collect error produced while preparing the linker input causes the linker resolve and verify phases to be skipped for this invocation , while
    | per-file results still appear in the return slice
  discovery_error_result:
    | a check_result with empty File and empty SpecID produced when index discovery fails before any spec is parsed ; carries Severity error and the discovery error message

Boundary
  in:
    | the signature and contract of Check ; the meaning of a nil paths slice versus a populated paths slice ; the invariant that the linker always sees the full repository ; the
    | population of File versus SpecID on Result values ; the severity passthrough rule ; the single-parse optimization shared with the linker ; the ordering of per-file and linker
    | entries in the returned slice ; the handling of parse failures , collect errors , and discovery errors
  out:
    | the individual per-file validators and their severities , which are governed by lint-per-file ; the three-phase linker internals , which are governed by lint-linker-phases ;
    | the verify-phase sub-check catalog , which is governed by lint-linker-verify ; CLI wiring that turns Result values into text or JSON output and computes an exit code , which
    | is governed by lint-link ; spec file discovery semantics , which are governed by index-discovery

Compliance mast-governance
  certified: yes

Invariant I1.non_nil_slice [active]
  Check returns a slice value that may be empty but is never nil for callers to iterate

Invariant I2.linker_sees_full_root [active]
  the linker receives every spec discovered under root even when the caller supplies a non-nil paths slice

Invariant I3.mutually_exclusive_fields [active]
  for every Result returned by Check at most one of Result.File or Result.SpecID is non-empty ; per-file findings set File and linker findings set SpecID

Invariant I4.no_severity_rewriting [active]
  Check copies the Severity produced by Lint and by the linker into the returned Result unchanged and does not inspect the Message to downgrade or upgrade severity

Invariant I5.single_parse_per_file [active]
  each spec file under root is parsed exactly once per Check invocation and the resulting AST is shared between per-file Lint and the linker collect phase

Rule R1 [active $check_entry]
  Given a caller invokes Check with root and a paths slice
  Then Check discovers every spec under root , parses each file once , runs per-file Lint on the {per_file_scope} , and runs the linker over the full {linker_scope}
    MUST discovery_delegation: discovery uses the shared mast_index::discover helper so check never walks the filesystem directly
    MUST parse_delegation: parsing uses mast_lang_parser::parse and the resulting parsed Spec is shared by both layers to honor {shared_parse}
    MUST order_of_work: per-file lint runs while iterating the discovered paths and the linker runs afterward via link_pure

Rule R2 [active $check_entry]
  Given the caller passes a nil paths slice
  Then every discovered spec file is included in {per_file_scope} and receives per-file Lint results
    MUST full_sweep: the per-file pass covers the same set the linker sees
    MUST equivalence: the semantics are equivalent to passing a paths slice containing every discovered spec file

Rule R3 [active $check_entry]
  Given the caller passes a non-nil paths slice
  Then {per_file_scope} is restricted to the intersection of paths with discovered specs but {linker_scope} remains the full root
    MUST subset_linting: a spec file not listed in paths is parsed and fed to the linker but contributes no per-file Result to the return slice
    MUST full_graph: cross-spec validation requires the complete dependency graph so the linker never narrows to the provided paths , enforcing invariant linker_sees_full_root
    MUST empty_paths: a paths slice of length zero produces no per-file results but still runs the linker over the full root

Rule R4 [active $check_entry]
  Cites lint-per-file.R1
  Given per-file Lint and the linker produce Result and LinkError values
  Then Check assembles a single flat slice that honors {file_spec_id_exclusivity} , {result_ordering} , and {severity_passthrough}
    MUST file_field_population: per-file Result values get the absolute or relative path of the spec file assigned to Result.File and leave Result.SpecID empty
    MUST spec_id_field_population: linker Result values get the attributed spec ID assigned to Result.SpecID and leave Result.File empty
    MUST severity_copy: each LinkError Severity is copied into the resulting Result Severity without inspection of Message

Rule R5 [active $check_entry]
  Given parsing a spec file fails
  Then the parse errors surface as per-file Results when the file is in {per_file_scope} and as linker collect errors otherwise
    MUST in_scope_routing: a parse failure on a file in per_file_scope produces per-file Result entries with File set and the spec is skipped in the linker collect step
    MUST out_of_scope_routing:
      | a parse failure on a file outside per_file_scope is attributed to the file basename as a linker-phase error so the caller still learns the repository has a broken spec
    MUST severity: every parse-failure Result carries Severity error

Rule R6 [active $check_entry]
  Given the linker collect phase reports a duplicate Define name or duplicate spec ID
  Then Check surfaces every collect error as a linker Result and skips the linker resolve and verify phases for this invocation to implement {check_short_circuit}
    MUST attribution: duplicate Define errors are attributed to the file basename and duplicate spec ID errors are attributed to the spec ID
    MUST per_file_preserved: per-file Lint results already accumulated remain in the returned slice alongside the collect errors

Rule R7 [active $check_entry]
  Given mast_index::discover returns an error before any spec is parsed
  Then Check returns a slice containing a single {discovery_error_result} and no other entries
    MUST severity: the {discovery_error_result} carries Severity error
    MUST empty_fields: both File and SpecID are empty on the discovery_error_result
    MUST early_exit: Check does not attempt to parse any file or run the linker after a discovery failure

Rule R8 [active $check_entry]
  Cites lint-linker-verify.R7
  Given the linker runs on the already-parsed unlinked set via link_pure
  Then Check uses the root directory as the linker dir argument so file_ref_path checks resolve paths relative to the repository root
    MUST dir_argument: the root parameter of check is forwarded verbatim to link_pure as the dir argument
    MUST no_reparse: link_pure never re-parses the spec files because the already-collected parsed Spec set is provided

Rule R9 [active $check_entry]
  Given the caller wishes to compute an exit code or produce formatted output
  Then Check returns only the aggregated Result slice and the CLI layer governed by lint-link is responsible for formatting and exit code logic
    MUST library_role: Check is a pure library function and performs no printing , no JSON emission , and no process exit
    MUST cli_delegation: the run_lint_check entry in cli/src/lint.rs consumes the Vec returned by check and applies the output format and exit code rules defined by lint-link
