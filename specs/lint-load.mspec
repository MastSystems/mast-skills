spec: lint-load
title: Unified single-parse load entry point: load returns both the spec graph and per-file results from one pass
status: active
version: 1

uses { component:Check } from lint

Targets
  $load_entry @file=lint/src/lib.rs#load

Depends on
  lint-check >= 1
  lint-linker-phases >= 1
  lang-parser >= 1
  index-discovery >= 1

Define
  load_entry:
    | the library function load in lint/src/lib.rs that accepts a repository root and returns a 2-tuple of the resolved SpecGraph and a flat Vec of per-file and linker Result
    | values ; there is no separate error return -- a pre-parse config or discovery failure is folded into the returned SpecGraph as a graph-level LinkError
  load_return:
    | the return shape of {load_entry} , namely the SpecGraph for cross-spec consumers and the Vec of Result for diagnostic consumers ; the SpecGraph is always returned by value
    | and is never optional , and a pre-parse failure is carried as a FindingCode::FileIo LinkError inside SpecGraph.errors rather than as a Rust Err
  graph_with_error:
    | the helper that wraps a single graph-level LinkError into an otherwise-empty SpecGraph , used by {load_entry} when mast.toml resolution fails before any spec is parsed so the
    | caller still receives a non-nil SpecGraph to iterate
  pure_io_split:
    | the M8 factoring of the load pipeline into link_pure (the total analytical core over a pre-collected Vec of parsed specs , no filesystem access) and load_io (the IO shell
    | that walks the filesystem , reads each .mspec , runs per-file lint , and layers the one IO-touching verifier on top) ; load and load_with_schema are thin wrappers over this
    | split
  single_parse_scope:
    | the property that every .mspec file discovered under root is parsed exactly once per {load_entry} invocation and the resulting parsed Spec is shared between the per-file
    | validators , the linker collect phase , and any downstream consumer of {load_return}

Boundary
  in:
    | the signature and contract of {load_entry} ; the guarantee that the same parsed Spec is shared across per-file validation and cross-spec linking inside one invocation ; the
    | behavior when a config or discovery error occurs before any spec is parsed ; the Result ordering and attribution inherited from lint-check
  out:
    | deprecation or removal of check and link , which remains explicitly deferred and would require a new spec ; changes to the per-file validator catalog , which is governed by
    | lint-per-file ; changes to the three-phase linker , which is governed by lint-linker-phases ; CLI output and exit-code handling , which is governed by lint-link

Compliance mast-governance
  certified: yes

Invariant I1.single_parse_across_stack [active]
  | each .mspec file under the root passed to {load_entry} is parsed exactly once per invocation , and every downstream artifact of {load_entry} , including the returned SpecGraph
  | , the returned Result Vec , and any call to check that delegates to {load_entry} within the same invocation , is derived from that single parse

Invariant I2.graph_result_coherence [active]
  within a single {load_entry} invocation , the Result entries attributed to a given SpecId reference the same linked Spec instance that appears in the returned SpecGraph

Rule R1 [active $load_entry]
  Given a caller invokes {load_entry} with a repository root
  Then the call returns a non-optional SpecGraph populated from the specs that parsed and linked , and a flat Result Vec covering both per-file findings and linker findings
    MUST tuple_return: the Rust signature of {load_entry} is load(root: &str) -> (SpecGraph , Vec<Result>) and no error channel and no other public shape is introduced
    MUST always_graph:
      | the SpecGraph return value is always returned by value ; a pre-parse config or discovery failure is folded into SpecGraph.errors as a single graph-level FindingCode::FileIo
      | LinkError via {graph_with_error} rather than surfaced as a Rust Err
    MUST non_nil_slice: the Result Vec is always returned even when empty , matching the non_nil_slice invariant of lint-check
    MUST no_early_exit: a per-spec parse or link failure does not abort {load_entry} ; the failure is recorded in the Result Vec or SpecGraph.errors and iteration continues

Rule R2 [active $load_entry]
  Cites lint-check.R1
  Given {load_entry} runs against a repository root
  Then every .mspec file under root is parsed exactly once and the resulting parsed Spec is shared between per-file lint , the linker collect phase , and any downstream consumer
    MUST one_parse_per_file: the number of times a given spec file is parsed inside {load_entry} per invocation is exactly one
    MUST shared_ast: the parsed Spec used by per-file lint , by the linker , and by the SpecGraph.specs registry for a given file is the same value threaded through , not re-parsed
    MUST no_internal_check_call:
      | the body of {load_entry} does not invoke check ; cross-entry delegation routes from check into {load_entry} , never the reverse , so {load_entry} stays the single parse
      | site

Rule R3 [retired]
  Given the lint crate historically split parse plumbing across check and link in the retired Go port
  Then this rule recorded the one-time refactor that turned both into facades over {load_entry} ; the refactor has shipped and the constraint is retained only as a tombstone
    MUST historical_only:
      | this rule is retired and imposes no live obligation on the lint crate ; the steady-state single-parse guarantee is carried by invariant.single_parse_across_stack and Rule
      | R2

Rule R4 [active $load_entry]
  Cites lint-check.R4
  Given {load_entry} completes with or without per-spec failures
  Then
    | the Result Vec populates file for per-file findings , populates spec_id for linker findings , preserves severity without rewriting , and orders per-file entries before
    | linker entries
    MUST file_spec_id_exclusivity: every Result in the Vec sets at most one of file or spec_id , matching invariant.mutually_exclusive_fields of lint-check
    MUST severity_passthrough: {load_entry} copies Severity from per-file lint and from the linker verify phase without inspection of the message
    MUST ordering_inherited: the ordering rule of lint-check applies , so per-file Result entries precede linker Result entries in the returned Vec

Rule R5 [active $load_entry]
  Cites lint-check.R7
  Given a config or discovery error occurs before any spec is parsed
  Then {load_entry} returns a SpecGraph carrying a single graph-level FindingCode::FileIo LinkError in its errors and an empty Result Vec , and never a Rust Err
    MUST graph_carries_error: a pre-parse failure is recorded as one LinkError with empty spec_id and Severity error inside the returned SpecGraph.errors via {graph_with_error}
    MUST error_message: the LinkError message is the to_string of the underlying config error so the caller learns why resolution failed
    MUST empty_non_nil_results: the Result Vec is empty but still returned so callers can iterate it uniformly
