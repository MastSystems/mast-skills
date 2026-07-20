spec: spec-access
title: CLI-mediated spec access: CRUD commands , augmented reads , and the unified write pipeline
status: active
version: 2

uses { component:SkillSpec } from agent-experience

References
  $parser_parse @file=lang/parser/src/lib.rs#parse
  $format_spec @file=lang/format/src/lib.rs#spec
  $lint_lint @file=lint/src/lib.rs#lint
  $lint_check @file=lint/src/lib.rs#check

Targets
  $spec_cmd @file=cli/src/spec.rs
  $spec_test @file=cli/tests/it/cli_spec.rs

Depends on
  cli-api-contract >= 1
  data-plane >= 1
  lang-format >= 1
  lint-per-file >= 1

Define
  spec_crud: the `mast spec` subcommand tree providing create , read , write , and delete operations on `.mspec` files through the CLI rather than direct filesystem access
  spec_create:
    | the `mast spec create` operation that scaffolds a minimal valid `.mspec` file with spec ID , title , status , and version fields ; mast/3 emits no `lang:` header (kind is
    | inferred from the file extension)
  spec_read: the `mast spec read` operation that outputs formatted spec content to stdout with optional augmented context sections composed from the corpus
  spec_write:
    | the `mast spec write` operation that accepts spec content as input , parses it into an AST , validates it via {lint_pipeline} , formats it canonically , and writes it to disk
    | only if validation passes
  spec_delete: the `mast spec delete` operation that removes a `.mspec` file when explicit confirmation is supplied
  lint_pipeline: the in-memory validation path that chains $parser_parse , $lint_lint , and $format_spec to produce canonical output from raw text without creating temporary files
  cross_spec_validation:
    | the opt-in post-write validation path that runs $lint_check over the full root directory after {spec_write} has persisted a file ; on any error-severity finding the newly
    | written file is rolled back to its prior contents , or removed if the write created a new file ; warnings never trigger rollback
  augmented_read:
    | the capability of {spec_read} to append contextual sections to spec output ; inbound relationships are included by default since they are not visible from the file itself ;
    | additional opt-in augmentations append further sections such as corpus statistics , rules citing a named define , or a rule summary
  atomic_write:
    | the property that {spec_write} never writes invalid or unformatted content to disk ; if parsing or validation fails the file is unchanged and diagnostics go to stderr
  spec_id_resolution:
    | the mechanism by which {spec_read} , {spec_write} , and {spec_delete} resolve a spec ID to a file path ; the primary lookup is via the corpus SpecByID method ; if the spec is
    | not in the corpus (for example due to parse errors) the operation falls back to `specs/<spec-id>.mspec` ; {spec_create} always uses the convention path
  spec_id_format:
    | the syntactic constraint that spec IDs match the regular expression `^[a-z0-9][a-z0-9-]*$` -- lowercase letters , digits , and hyphens , starting with an alphanumeric
    | character ; any other input (including path separators , parent-directory references , or uppercase) is rejected with a non-zero exit before any filesystem operation ;
    | applied by {spec_create} , {spec_write} , and {spec_delete} to prevent writes or deletes outside `specs/`
  merge_mask:
    | the GraphQL-transport patch shape introduced by ADR-015 : a selected merge-mask , i.e. a pair (selector , mask) applied as one atomic masked merge over the current AST ; the
    | selector is (specId , baseFingerprint) and the mask is a uniform recursive {field_update} bottoming out at opaque-text leaves for the keyed collections (rules , invariants ,
    | defines , dependsOn) with a single structured exception , the Compliance ratchet ; it supersedes the {oneof_patch} as the wire patch shape while the typed Patch sum remains
    | the CLI op vocabulary and the internal apply target
  field_update:
    | the tri-state update abstraction at every node of the mask , FieldUpdate = Unchanged | Clear | Set(value) , following JSON Merge Patch (RFC 7386) : Unchanged (the field or
    | entry is omitted) leaves it untouched , Set(x) sets it to x , and Clear removes it ; Clear is a structural token ({ clear : true } xor { set : x }) , never a bare wire null ,
    | so an LLM cannot clear a field by accident ; Clear is legal only on genuinely-optional fields and is rejected at the gate on required fields (title , status , version)
  oneof_patch:
    | the ADR-014 D2 wire patch shape -- a @oneof PatchInput whose variants are one-to-one with the Rust Patch enum so the executor enforces exactly one discrete operation per
    | mutation ; superseded by the {merge_mask} per ADR-015 D2 for the GraphQL transport (one mask , many coherent field changes , applied atomically) ; retained here only as the
    | named predecessor the merge-mask replaces

Boundary
  in:
    | the {spec_crud} operations with four behaviors ; the {lint_pipeline} for in-memory validation ; the {cross_spec_validation} opt-in rollback path on {spec_write} ; the
    | {augmented_read} capability with composable augmentations ; the {atomic_write} guarantee ; {spec_id_resolution} via corpus lookup or convention ; {spec_id_format} validation
    | at the operation boundary
  out:
    | the content and structure of `.mspec` files themselves ; the grammar and parser internals ; the store and query internals beyond SpecByID and the facet methods composed by
    | augmented read ; PreToolUse hook enforcement and the skill files that nudge agents toward these CLI operations , contracted by spec-access-enforcement ; the graduation
    | workflow that batches typed update-rule-status patches through the unified write pipeline , contracted by spec-graduate ; the surface by which spec CRUD is exposed at the
    | command line , contracted by cli-api-contract and per-namespace CLI specs

Compliance mast-governance
  certified: yes

Invariant I1.atomic_writes [active]
  {spec_write} never persists content that fails parsing or validation ; the {lint_pipeline} runs entirely in memory

Invariant I2.cli_is_contract [active]
  the CLI operations are the stable interface ; the file format and internal pipeline are implementation details that may change

Invariant I3.path_containment [active]
  | {spec_create} , {spec_write} , and {spec_delete} never touch paths outside `specs/` under the configured root ; the {spec_id_format} constraint rejects inputs that would escape
  | the directory via path separators or parent-directory references

Invariant I4.unified_write_pipeline [active]
  | every spec-mutating operation under {spec_crud} flows through the same parse, per-file lint, canonical format, and atomic rename pipeline ; no operation persists on-disk
  | content by any other path

Rule R1 [active $spec_cmd]
  Given an agent or contributor wants to create a new spec
  Then {spec_create} scaffolds a minimal valid `.mspec` file
    MUST spec_id_arg: the operation accepts a required spec ID identifying the new spec
    MUST valid_id: the spec ID MUST match {spec_id_format} ; invalid IDs exit non-zero with a diagnostic and no file is created
    MUST title_required:
      | the create operation requires a title to be supplied for the new spec ; the surface by which the title is supplied is contracted by cli-api-contract and per-namespace CLI
      | specs
    MUST status_default:
      | the generated file defaults to status draft unless an explicit status is supplied ; the surface by which the override is supplied is contracted by cli-api-contract and
      | per-namespace CLI specs
    MUST version_default: the generated file sets `version 1`
    MUST no_lang_header:
      | the generated file carries NO `lang:` header ; in mast/3 the file kind is inferred from the extension and the scaffold lang is controlled by the manager scaffold function
      | (per serve-daemon R7 no_hardcoded_lang) , not hardcoded by the create path
    MUST output_path: the file is written to `specs/<spec-id>.mspec` relative to the configured root
    MUST no_overwrite: if the target file already exists the operation exits non-zero with a diagnostic
    MUST valid_output: the generated file passes $lint_lint without errors
    success.scaffold: scaffolding "auth-middleware" with title "Auth middleware" produces a valid `.mspec` at `specs/auth-middleware.mspec`

Rule R2 [active $spec_cmd]
  Given an agent or contributor wants to read a spec with optional contextual augmentation
  Then {spec_read} outputs the formatted spec content to stdout with composable augmentation sections
    MUST spec_id_arg: the operation accepts a required spec ID ; an unknown spec ID produces a non-zero exit with a diagnostic to stderr
    MUST raw_content: the operation outputs the spec file content formatted via $format_spec
    MUST inbound_default:
      | by default the read operation includes an inbound-relationships section composed via the inbound facet methods on the corpus (DirectImporters , Descendants ,
      | SpecsTargetingFile , SpecsByFile) ; the surface by which suppression is requested is contracted by cli-api-contract and per-namespace CLI specs
    MUST with_stats: an opt-in augmentation may append corpus-level statistics ; the flag surface is contracted by cli-api-contract and per-namespace CLI specs
    MUST with_cited_by: an opt-in augmentation may append rules citing a named define ; the flag surface is contracted by cli-api-contract and per-namespace CLI specs
    MUST with_rules:
      | an opt-in augmentation may append a rule summary listing rule IDs , statuses , and constraint counts ; the flag surface is contracted by cli-api-contract and per-namespace
      | CLI specs
    MUST composable: multiple augmentations combine ; each appends its section in the order documented by per-namespace CLI specs
    success.augmented: `mast spec read ci-gates --with-rules` outputs the spec content followed by an `--- Inbound ---` section and a `--- Rules ---` summary

Rule R3 [active $spec_cmd]
  Cites lang-format.R1, lint-per-file.R1
  Given an agent or contributor wants to update a spec through validated CLI access
  Then {spec_write} accepts replacement content and writes it to disk only after successful validation
    MUST spec_id_arg: the operation accepts a required spec ID ; an unknown spec ID produces a non-zero exit with a diagnostic to stderr
    MUST valid_id: the spec ID MUST match {spec_id_format} ; invalid IDs exit non-zero with a diagnostic and no file is written
    MUST stdin_input:
      | the write operation reads the full replacement content via the stdin convention contracted by cli-api-contract R6 ; per-namespace CLI specs may add an explicit --from-file
      | alternative
    MUST id_match: the spec ID in the parsed content must match the spec ID argument ; a mismatch produces a non-zero exit with a diagnostic
    MUST parse_validate:
      | the content is parsed via $parser_parse and validated via $lint_lint (per-file checks only , not cross-spec linking) entirely in memory ; only errors block the write ,
      | warnings are passed through to stderr
    MUST format_canonical: if validation passes the content is formatted via $format_spec before writing
    MUST atomic: if parsing or validation fails the existing file is unchanged and all diagnostics are written to stderr with a non-zero exit
    MUST optional_cross_spec:
      | an opt-in mode runs cross-spec validation after the atomic per-file write ; on any error-severity finding the prior file contents are restored (or the newly created file is
      | removed) and the command exits non-zero ; warnings never trigger rollback ; the surface for this opt-in is contracted by cli-api-contract and per-namespace CLI specs
    MUST success_confirm: on successful write the operation prints the file path to stdout ; the exit code is per cli-api-contract R7
    success.round_trip:
      | piping a spec through the read operation in raw mode and back through the write operation produces an identical file ; raw mode is required to suppress augmentation
      | sections that would fail parsing
    invariant.no_temp_file: the {lint_pipeline} operates entirely in memory ; no temporary file is created during validation

Rule R4 [active $spec_cmd]
  Given an agent or contributor wants to remove a spec
  Then {spec_delete} removes the `.mspec` file with an explicit confirmation guard
    MUST spec_id_arg: the operation accepts a required spec ID ; an unknown spec ID produces a non-zero exit with a diagnostic to stderr
    MUST valid_id: the spec ID MUST match {spec_id_format} ; invalid IDs exit non-zero with a diagnostic and no file is removed
    MUST confirm_required: destructive removal requires explicit confirmation per cli-api-contract R13 ; without it the command exits non-zero with a diagnostic
    MUST file_removal: the `.mspec` file at the path resolved by {spec_id_resolution} is deleted
    success.safe_delete: `mast spec delete old-spec --confirm` removes the file ; the same invocation without `--confirm` exits non-zero and leaves the file in place

Rule R8 [amended $spec_cmd]
  Given any operation that produces or modifies the on-disk content of a `.mspec` file under {spec_crud}
  Then
    | the operation MUST flow through a single shared validation-and-write pipeline that runs parse, per-file lint, canonical formatting, and atomic rename, with optional
    | cross-spec verification as a final stage
    MUST single_pipeline:
      | every spec-mutating operation under {spec_crud} including {spec_create} converges at the parsed-AST stage and shares the downstream lint, format, and write phases ; no
      | operation may write canonical bytes to disk by any path that bypasses this pipeline
    MUST lint_gate_uniform:
      | the per-file lint stage is mandatory for every operation including {spec_create} ; the gate is not skipped on the assumption that synthesized content is valid by
      | construction
    MUST format_gate_uniform: every operation produces canonical formatted output before the disk write ; no operation may persist non-canonical bytes
    MUST distinct_provenances:
      | the operation surface admits exactly three provenance shapes for content entering the pipeline, namely synthesizing a new spec from header arguments, receiving complete
      | replacement bytes, and applying a patch against the loaded existing spec ; each provenance is typed at its entry so callers cannot mix arguments across provenance kinds
    MUST patch_purity:
      | the patch provenance is a pure function from the parsed AST and a patch payload to the next parsed AST or a typed patch error , and performs no I/O of its own ; the CLI and
      | internal apply target is the closed typed Patch sum over the addressable constructs (artisanal , unchanged) , while the GraphQL transport patch is the {merge_mask} -- a
      | selected partial-entity input applied as one atomic masked merge , NOT a {oneof_patch} of discrete ops
    MUST merge_mask_wire_shape:
      | per ADR-015 the GraphQL patch is the {merge_mask} PatchInput : a pair of (1) a selector -- specId plus baseFingerprint (the CAS token) that names the file and pins the
      | exact version the mask was computed against , distinct from and never mutated by the payload (no op mutates specId -- a rename is delete + create) -- and (2) a mask of
      | tri-state {field_update} fields (Unchanged on omission , Set , or Clear -- rejected at the gate on required fields title , status , version) over the top-level scalars and
      | headers plus the keyed opaque-leaf collections (rules , invariants , defines , dependsOn , and the compliance structured exception)
    MUST mask_atomic_merge:
      | the masked merge applies as ONE all-or-nothing operation in fixed order -- top-level field merge , then collection upsert or tombstone -- landing through one transact ; a
      | valid field-set plus an illegal entry rolls back both , and empty masks are client errors ; because async-graphql nested inputs are products not sums , gate checks reject
      | both a key-only entry and a delete-plus-body entry
    MUST atomic_rename: every disk write goes through tempfile and atomic rename ; partial-write states are not observable by readers
    MUST cross_spec_uniform:
      | the optional cross-spec verification stage applies uniformly to every provenance ; rollback semantics on cross-spec failure are identical regardless of which provenance
      | produced the content
    MUST shared_error_vocabulary:
      | failures across all three provenances and all pipeline stages surface through a single error vocabulary so callers do not discriminate failure modes by provenance kind
    success.lint_uniform: an invalid synthesized `mast spec create` is rejected with the same finding code `mast spec write` emits for the same invalid bytes
    success.no_bypass: every `mast spec` mutation routes through parse -> lint -> format before the atomic rename ; `mast lint fmt --check .` passes right after any mutation
    open: whether the patch provenance exposes batched-edit semantics (multiple typed patches applied in order with all-or-nothing atomicity within a single write) ; if so the
    open: batch step is part of the patch provenance, not a fourth provenance
    open: whether a future fourth provenance such as fork-of-existing or template-instantiation would be added by extending the typed entry surface or by composing existing
    open: provenances

Rule R10 [amended $spec_cmd]
  Cites cli-api-contract.R16
  Given the spec patch subcommand exposes apply-typed-patch CRUD across multiple AST kinds
  Then
    | the surface is nested by AST kind , every nested op flows through one shared dispatcher per R8 single_pipeline and R8 distinct_provenances , and addressing schemes are
    | per-kind not unified
    MUST nested_subtree:
      | the patch surface is nested by AST kind ; second-level subcommands group operations by the construct they mutate (rule , boundary , and similar future kinds) ; this
      | contracts the example list in cli-api-contract patch_subcommand
    MUST shared_dispatcher:
      | every nested operation flows through one shared dispatcher that runs the unified parse-on-disk to typed-patch-apply to lint to format to atomic-rename pipeline per R8
      | single_pipeline
    MUST addressing_per_kind:
      | each AST kind defines its own addressing scheme ; rules use RuleId ; boundary entries use (direction , index) where index counts only entries in the matching direction ;
      | this contract is per-kind and exposed at the CLI boundary , not unified across kinds
    MUST march_mask_addressing:
      | per ADR-015 the {merge_mask} addressing extends to the L6 `.march` and `.mtypes` kinds : a component is addressed by its component name and an edge by its edge id , and a
      | `.mtypes` edge-type or component-type by its type name -- each is a mask collection key reusing the keyed opaque-leaf upsert / tombstone pattern of the rules collection ;
      | these keys are the natural-identity addresses for the L6 collections in the same way RuleId addresses rules , so the per-kind addressing contract spans the three kinds
      | without unifying the schemes
    MUST boundary_update_deferred:
      | boundary entry update is intentionally not exposed in v1 ; remove-then-add is the supported pattern ; revisiting requires a typed-key addressing scheme (for example
      | content-hash matching) that is out of scope for this rule
    success.round_trip:
      | rule add of R5 followed by rule remove of R5 yields a file byte-identical to the pre-add file ; boundary add followed by boundary remove of the same per-direction index
      | yields the same property
