spec: diagnostic-surface
title: Diagnostic surface: lint Result as the narrow waist for validator, LSP, and auto-fixer clients
status: active
version: 2

References
  $result_type @file=lint/src/lib.rs#Result
  $pos_type @file=lang/ast/src/lib.rs#Pos
  $cli_lint_check @file=cli/src/lint.rs#run_lint_check
  $cli_outcome @file=cli/src/outcome.rs#CliOutcome
  $spec_patch_enum @file=cli/src/spec_patch.rs#Patch

Depends on
  cli-api-contract >= 2
  lang-ast >= 2
  lang-format >= 1
  lang-march >= 1
  lint-check >= 1
  lint-per-file >= 2
  projection-schema >= 5
  spec-access >= 1

Define
  result_waist:
    | the lint Result record produced by every validator and verifier in the lint family ; the single typed value that every downstream client of a finding consumes ; widened by
    | this spec to carry hint , example , a typed Range span , related positions , and an optional typed fix
  hint_field:
    | a short one-line explanation field added to result_waist that names the likely root cause of the finding ; intended for humans reading a terminal and for LLM-style consumers
    | that benefit from a one-shot diagnosis without needing to load the spec source
  example_field:
    | a short multi-line example field added to result_waist that shows a minimal correct and incorrect form of the construct the finding flags ; intended to be copy-pastable into
    | a spec body
  span_field:
    | the source extent attached to result_waist as a typed Range value ; Range is the named pair of a start Pos and an end Pos , where each Pos is the existing pos_type
    | line-and-col shape and end points one position past the last character covered ; the v1 wording on this spec extended pos_type additively with a flat `len` , which conflated
    | point (a position) with extent (a range over positions) and produced a duplicate-shape Span newtype in lint ; v2 retires that wording and the lint::Span newtype in favor of
    | the single Range type so the diagnostic positional vocabulary is one type , not two with identical shapes
  related_field:
    | a vector of additional span_field positions on result_waist that point at supporting locations for the primary finding ; for example the line of a first occurrence when
    | reporting a duplicate
  fix_field:
    | an optional typed value on result_waist describing a machine-applicable correction for the finding ; a closed sum of replacement edits keyed on file path and span ; the field
    | is absent on findings that admit no mechanical fix
  finding_code_type:
    | the closed FindingCode enum that classifies every result_waist value ; every variant of this enum MUST carry a hint_field and an example_field before the
    | patch_surface_frozen_set is permitted to grow
  diagnostic_client:
    | a consumer of result_waist values ; the closed set is the cli validator surface , the future lsp adapter , and the optional auto-fixer surface ; every diagnostic_client
    | consumes result_waist verbatim and adds no parallel finding shape
  cli_validator_surface:
    | the existing mast lint check and mast lint ci subcommands that render result_waist values to text or json and apply the cli_api_contract R7 exit-code mapping
  lsp_adapter:
    | a thin lsp-server -shaped adapter crate or sub-crate that runs the lint check entry over an open document and emits LSP diagnostic records by projecting each result_waist
    | value into the LSP wire shape ; owns no validation logic of its own ; defers parse and lint to lang/parser and lint ; lsp-server is rust-analyzer's synchronous JSON-RPC
    | transport crate paired with lsp-types for wire shapes , named in preference to the async tower-lsp shape because the existing lint check API is synchronous and
    | rust-analyzer's transport keeps the shim within the size_budget without forcing tokio into the dep tree
  auto_fixer_surface:
    | the optional mast lint fix subcommand that consumes only result_waist values whose fix_field is populated and applies each fix as a buffer edit ; sequencing , conflict
    | resolution , and write-back semantics are out of scope for this spec
  patch_surface_frozen_set:
    | the closed set of mast spec patch kinds in v1 -- exactly rule and boundary as enumerated by spec_patch_enum ; this set is frozen until the quality_gate is met
  quality_gate:
    | the precondition for any future addition to patch_surface_frozen_set ; every finding_code_type variant emitted by the lint family carries a non-empty hint_field and a
    | non-empty example_field that have shipped on a tagged release and survived two consecutive releases without amendment
  whole_file_write_path:
    | the unified write pipeline contracted by spec-access R8 that handles every byte-level mutation of every spec file in the workspace ; parse , per-file lint , canonical format
    | , tempfile-plus-atomic-rename ; the path is uniform across mspec , march , and mtypes per the lang-march unified parser entry
  no_mutation_root_invariant:
    | the projection-schema invariant.no_mutations commitment that the GraphQL schema declares no Mutation root ; reads land on the schema , writes land on the cli through
    | whole_file_write_path

Boundary
  in:
    | the widened result_waist shape with hint_field , example_field , span_field as a typed Range value , related_field as a Vec of Range , and optional fix_field ; the
    | introduction of the Range type at lang-ast as the single positional-extent vocabulary across lexer , parser , AST , lint , and downstream diagnostic clients ; the retirement
    | of lint::Span in favor of Range so the diagnostic positional vocabulary is exactly one type ; the exit-code semantics of cli_validator_surface on a per-file invocation
    | including the EXIT-on-error-finding requirement that today's mast lint check on a single broken file silently violates ; the contract that lsp_adapter consumes result_waist
    | without re-implementing diagnostics ; the freeze on patch_surface_frozen_set at rule and boundary ; the rule that mutating any spec file byte goes through
    | whole_file_write_path ; the quality_gate that conditions any future unfreeze ; the auto_fixer_surface contract that the optional fixer consumes result_waist verbatim
  out:
    | the LSP wire protocol details including capability negotiation , document-sync semantics , and request handler shapes which are deferred to a future lsp-adapter spec ; the
    | on-disk shape of any auto-fix queue or batch which is deferred to the future fixer spec ; the GraphQL schema mutation surface which is out of scope per
    | no_mutation_root_invariant ; the web frontend write surface which stays read-only per projection-schema R8 ; the patch-surface unfreeze itself which requires an amendment to
    | this spec and an amendment to spec-access R10 ; the choice of UTF-16 versus UTF-32 versus byte units for Pos.col which is delegated to the lang-ast Range amendment (the
    | corpus is ASCII-flat by convention so the unit choice is observably equivalent today)

Invariant I1.single_diagnostic_waist [active]
  | every diagnostic_client consumes the same result_waist value ; no diagnostic_client maintains a parallel finding shape ; an lsp_adapter or auto_fixer_surface that builds a
  | separate diagnostic record from the AST directly is a violation

Invariant I2.no_severity_rewriting [active]
  | the widened result_waist preserves the existing severity_passthrough rule from lint-check ; adding hint_field , example_field , span_field , related_field , or fix_field MUST
  | NOT permit any downstream stage to rewrite severity based on the new fields

Invariant I3.fix_is_optional [active]
  | fix_field is Option-typed ; every existing emit site is permitted to set fix_field to absent during the migration ; the absence of a fix MUST NOT be treated as a finding shape
  | error by any diagnostic_client

Invariant I4.no_graphql_mutations [active]
  | this spec ratifies no_mutation_root_invariant ; the diagnostic surface is the scalable interface ; the GraphQL schema MUST NOT grow a Mutation root as a substitute for granular
  | CLI writes

Invariant I5.patch_surface_freeze [active]
  | patch_surface_frozen_set has exactly two members , rule and boundary ; growing the set requires both an amendment to this spec satisfying quality_gate and an amendment to
  | spec-access R10 ; no march or mtypes patch kind is permitted in v1

Invariant I6.single_positional_vocabulary [active]
  | Pos is a point and Range is an extent ; the two are distinct types ; no third positional shape may live in the workspace ; in particular the v1 lint::Span newtype with the flat
  | `line + col + len` shape is retired by this v2 in favor of the single Range type defined at lang-ast

Rule R1 [active $result_type]
  Cites lint-per-file.R1
  Given the existing result_type carries severity , code , message , a line-and-col Pos , file , and spec_id
  When a validator or verifier emits a finding
  Then
    | the result_type MUST be widened to additionally carry hint_field , example_field , span_field as a Range value with start and end Pos , related_field as a Vec of Range , and
    | fix_field as an Option of a typed Fix value
    MUST hint_present:
      | every variant of finding_code_type MUST carry a non-empty hint_field at the emit site once the {quality_gate} is met ; an empty hint is permitted during migration and is
      | surfaced by the gate test that conditions any future unfreeze
    MUST example_present:
      | every variant of finding_code_type MUST carry a non-empty example_field at the emit site once the {quality_gate} is met ; the example MUST show a minimal correct form and a
      | minimal incorrect form of the flagged construct
    MUST range_type:
      | span_field is a Range value defined at lang-ast as the named pair of a start Pos and an end Pos , where Pos is the existing line-and-col shape ; end is one position past
      | the last character covered , matching LSP `Range` exclusive-end semantics so the projection at R4 is mechanical ; the v1 wording that extended pos_type additively with
      | `len` is retired because it conflated point with extent and produced a duplicate-shape Span newtype in lint ; the v1 lint::Span newtype is removed in lockstep
    MUST range_threading:
      | the lexer emits a Range per token where start is captured at the first character and end is captured at the position one past the last character ; the parser threads token
      | Range values into AST node Range fields for block-level , rule-level , and other constructs that benefit from extent ; identifier-level AST fields keep the single Pos shape
      | they have today since an identifier diagnostic underlines a point anchor , not a region
    MUST single_positional_vocabulary:
      | per `invariant.single_positional_vocabulary` , Pos and Range are the only positional types in the workspace ; no third positional shape is admitted ; in particular `Range =
      | Pos + len` is not a valid alternative because it reintroduces the point-vs-extent conflation v2 retires
    MUST related_default_empty:
      | related_field defaults to the empty Vec when the finding has no supporting positions ; the field is non-Option for ergonomic iteration on the consumer side
    MUST fix_default_none: fix_field defaults to None ; populating it is opt-in per emit site and never required by a validator's contract
    MUST severity_passthrough:
      | the widened result_type preserves the existing severity-passthrough rule per `lint-check.invariant.no_severity_rewriting` ; no downstream stage may rewrite severity based
      | on hint_field , example_field , related_field , or fix_field
    success.shape:
      | a result_type value emitted by `mast lint check` for an empty Define block carries severity Error , a non-empty hint such as `"the block was declared but has zero entries"`
      | , an example such as `"Define\n term_a: a brief description"` , a span_field whose Range start.line is positive and whose end is strictly greater than start (single-line
      | tokens satisfy this by end.col > start.col ; multi-line tokens by end.line > start.line) , an empty related_field , and a None fix_field

Rule R2 [active $cli_lint_check]
  Cites cli-api-contract.R7
  Given the cli_validator_surface invokes lint check on a single file via the path-argument form `mast lint check <file>`
  When the invocation produces at least one result_waist value of severity Error attributable to the named file
  Then
    | the process MUST exit with cli_api_contract R7 `exit_finding` (code 2) and the cli_validator_surface MUST surface every error finding for the named file to stderr in the same
    | text shape it uses today for the no-path invocation
    MUST per_file_routing:
      | today's `mast lint check <broken-file>.mspec` silently returns exit 0 because the per-file routing inside the check entry filters per-file Result entries by exact path
      | match before the outcome stage sees them ; the fix routes the named file's findings into CliOutcome::Findings before exit_code is computed
    MUST scope_alignment:
      | when the cli is invoked with a single file path , both the per-file Lint pass and the linker pass MUST run with that file in scope so the outcome stage sees every error
      | finding that any non-path invocation would surface on the same file
    MUST strict_flag_unchanged: the global `--strict` flag continues to escalate warnings to `exit_finding` per cli-api-contract R8 ; this rule does not change that behavior
    MUST no_silent_pass:
      | no shape of the cli_validator_surface (single file , multiple files , directory , or empty path list) MUST silently exit 0 when the underlying check entry produced at least
      | one error finding attributable to a file in scope
    success.regression:
      | a broken `.mspec` file with a missing `lang` header passed as a single positional argument to `mast lint check` exits with code 2 and writes at least one `error: missing
      | required field: lang` line to stderr , matching the byte shape of today's `mast lint check .` invocation on the same file
    success.warning_only:
      | a `.mspec` file that produces only warning-severity findings (such as an open marker) under the same single-file invocation exits with code 0 without `--strict` , matching
      | the no-path invocation's behavior

Rule R3 [active $cli_outcome]
  Given the diagnostic_client closed set comprises cli_validator_surface , lsp_adapter , and auto_fixer_surface
  When any new consumer of lint findings is added to the workspace
  Then
    | the consumer MUST be a thin projection over result_waist , delegating parse to `lang/parser` and validation to the lint `check` entry , and adding no parallel diagnostic
    | shape
    MUST single_waist:
      | per `invariant.single_diagnostic_waist` , no diagnostic_client may build a finding record from the AST directly , bypass `lint::check` , or wrap result_waist in a renamed
      | type that loses fields
    MUST no_validator_duplication:
      | a diagnostic_client MUST NOT reimplement any validator from `lint-per-file` or any verifier from `lint-linker-verify` ; gaps in the diagnostic surface are closed by
      | widening result_waist and amending the owning lint spec , not by per-client patches
    MUST severity_preservation:
      | each diagnostic_client preserves severity verbatim ; transports that have no Warning level (such as an LSP client that only renders Errors) MUST drop warnings rather than
      | rewrite severity

Rule R4 [active $result_type]
  Cites spec-access.R8
  Given the lsp_adapter is the second diagnostic_client beyond cli_validator_surface
  When an editor opens or modifies a `.mspec` , `.march` , or `.mtypes` buffer through the LSP server
  Then
    | the lsp_adapter MUST run the lint `check` entry over the buffer's containing root and project each result_waist value into an LSP diagnostic record without inventing
    | additional checks
    MUST lsp_server_shape:
      | the adapter is implemented atop the `lsp-server` crate (rust-analyzer's synchronous JSON-RPC transport) plus `lsp-types` for wire shapes ; the synchronous transport matches
      | the existing synchronous `lint::check` API so handlers invoke it directly without `spawn_blocking` and without forcing tokio into the dep tree ; the wire-protocol contract
      | (the LSP request and response shapes) is out of scope and deferred to a future lsp-adapter spec
    MUST projection_only:
      | the adapter's projection of result_waist into an LSP diagnostic record is mechanical ; severity maps to LSP severity , span_field as a Range pair maps directly to LSP
      | `Range` (the v2 shapes are isomorphic : Range.start to lsp_types::Range.start and Range.end to lsp_types::Range.end with no length-to-end computation needed) , hint_field
      | appends to the diagnostic message , example_field is exposed via the LSP code-action attachment when fix_field is populated , and related_field maps to LSP
      | related-information
    MUST share_pipeline:
      | the adapter uses the unified parser entry per lang-march and the existing lint `check` library ; it MUST NOT carry its own parser , its own validator catalog , or its own
      | discovery walker
    MUST size_budget:
      | the adapter crate is a thin shim , target size 300 lines of Rust , no more than 500 lines excluding tests ; growth beyond that bound is a signal that the adapter is
      | reimplementing logic that belongs in lint or lang

Rule R5 [active $spec_patch_enum]
  Cites spec-access.R10
  Given patch_surface_frozen_set is exactly `rule` and `boundary` in v1 per spec_patch_enum
  When a contributor proposes extending the patch surface to a new AST kind such as `component` , `edge` , or `edge-type`
  Then the proposal MUST be rejected until quality_gate is met and MUST instead route through whole_file_write_path which already works uniformly for every file kind
    MUST no_march_patch:
      | the patch tree MUST NOT grow a `march` subtree or per-construct ops on `.march` files ; component and edge mutation rides on `mast spec write <id>` with the full file body
      | on stdin
    MUST no_mtypes_patch:
      | the patch tree MUST NOT grow an `mtypes` subtree or per-edge-type ops on `.mtypes` files ; edge-type mutation rides on `mast spec write <id>` with the full file body on
      | stdin
    MUST freeze_until_gate:
      | the freeze persists until `quality_gate` is met ; an amendment to this spec satisfying that gate is a prerequisite for any future patch-surface growth , in lockstep with an
      | amendment to `spec-access` R10
    MUST addressing_per_kind_preserved:
      | when the freeze lifts , the per-kind addressing scheme rule from `spec-access` R10 `addressing_per_kind` survives the unfreeze ; new kinds MUST declare their own addressing
      | rather than share a generic one
    success.scope:
      | `mast spec patch --help` lists exactly two nested subtrees , `rule` and `boundary` , and no other AST kind ; the listing is byte-identical across the freeze window

Rule R6 [active $spec_patch_enum]
  Cites lang-march.R10, spec-access.R3
  Given the lang-march unified parser entry handles `.mspec` , `.march` , and `.mtypes` via a `FileKind` parameter
  When any operation persists bytes for any of the three file kinds
  Then the operation MUST flow through whole_file_write_path which runs parse , per-file lint , canonical format , and tempfile-plus-atomic-rename uniformly across kinds
    MUST uniform_pipeline:
      | there is one write pipeline , not three ; per `spec-access.invariant.unified_write_pipeline` the lint and format gates are mandatory and never skipped on the assumption
      | that synthesized content is valid by construction
    MUST file_kind_dispatch:
      | the parse step inside the pipeline dispatches on `FileKind` per lang-march so the same pipeline accepts `.mspec` , `.march` , and `.mtypes` bytes without per-kind branching
      | above the parse layer
    MUST no_partial_writes: the atomic-rename guarantee from `spec-access` R8 `atomic_rename` applies to every kind ; partial-write states MUST NOT be observable by readers
    MUST format_gate_uniform: every kind passes through the canonical formatter ; no kind admits a bypass mode that writes non-canonical bytes
    success.uniform:
      | a write of a `.march` file with a malformed `component` line is rejected by the same lint gate that rejects a `.mspec` file with a missing required header field , and
      | neither operation leaves a partial file on disk

Rule R7 [pending]
  Given quality_gate conditions any future growth of patch_surface_frozen_set on every finding_code_type variant carrying a non-empty hint_field and a non-empty example_field
  When a contributor proposes lifting the freeze
  Then a test under `lint/tests/` MUST enumerate every finding_code_type variant , assert hint and example are non-empty , and pass on the tagged release that precedes the lift
    MUST exhaustive_variant_enumeration:
      | the test MUST iterate the closed `FindingCode` enum exhaustively , so a newly added variant without hint or example causes the test to fail rather than slipping through
    MUST two_release_dwell:
      | the gate test MUST have passed on at least two consecutive tagged releases without amendment before the lift is permitted ; the dwell guards against last-minute placeholder
      | hints
    MUST lockstep_amendment:
      | lifting the freeze requires an amendment to this spec that flips `quality_gate` to met , an amendment to `spec-access` R10 that names the new addressing scheme , and a
      | `feat:` Conventional Commits entry per `release-conventions` so the lift triggers a release PR
    open: whether the gate also requires hint and example to be checked into the per-validator unit test golden , so the same prose is grep-able from a single source of truth ;
    open: deferred to the lift PR

Rule R8 [pending]
  Given the optional auto_fixer_surface is the third diagnostic_client beyond cli_validator_surface and lsp_adapter
  When a user invokes `mast lint fix` or the LSP code-action handler accepts a fix suggestion
  Then
    | the implementation MUST consume the same result_waist value the cli and lsp emit , reading only its fix_field , and MUST share the apply step between cli and lsp so a fix
    | shown in one client behaves identically when applied in the other
    MUST optional_subcommand:
      | `mast lint fix` is a new optional subcommand under the existing `lint` namespace per cli-api-contract R1 ; it is not added to the visible verb set since `lint` is already
      | visible
    MUST consumes_fix_field_only: the fixer MUST read only fix_field from result_waist ; it MUST NOT re-parse the source , re-run validators , or build a separate AST projection
    MUST shared_apply:
      | the apply logic (read file , apply edit at span , write through whole_file_write_path) is a single function consumed by both `mast lint fix` and the LSP code-action handler
      | ; no diagnostic_client carries a private apply path
    MUST atomic_per_file:
      | each fix application goes through whole_file_write_path so the canonical-format and atomic-rename invariants hold ; a fix that would produce a file failing per-file lint
      | MUST be rejected and surfaced as a finding with severity Error
    MUST opt_in_v1: the fixer is opt-in in v1 ; landing the subcommand is permitted but not required by this spec ; the LSP code-action surface is similarly opt-in
    open: whether multi-finding batched fixes are atomic across findings within a single file or applied finding-at-a-time ; deferred to the fixer-implementation PR
