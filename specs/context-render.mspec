spec: context-render
title: CLI context render: deterministic AGENTS.md zone population from corpus state
status: active
version: 5
extends: context-render-layout >= 1

uses { component:ContextRender } from agent-experience
uses { component:Context } from cli

References
  $discover_with_filter @file=index/src/lib.rs#discover_with_filter
  $compare_and_maybe_write @file=cli/src/fs_write.rs#compare_and_maybe_write
  $context_error @file=cli/src/context.rs#ContextError
  $sentinel_begin @file=cli/src/context.rs#SENTINEL_BEGIN
  $sentinel_end @file=cli/src/context.rs#SENTINEL_END
  $placeholder_marker @file=cli/src/context.rs#PLACEHOLDER_MARKER
  $ensure_within_root @file=internal/utils/src/path.rs#ensure_within_root

Targets
  $context_render @file=cli/src/context.rs#run_context_render
  $build_zone_content @file=cli/src/context.rs#build_zone_content
  $generated_marker @file=cli/src/context.rs#GENERATED_MARKER

Depends on
  cli-api-contract >= 1
  spec-access >= 1
  index-discovery >= 1
  agents-import >= 1
  context-onboard >= 1
  data-plane >= 1

Exports
  mast_managed_zone
  zone_state
  placeholder_zone
  generated_zone
  foreign_zone
  malformed_outer

Define
  agents_md_file:
    | a regular file whose base name is exactly `AGENTS.md` (case-sensitive), discovered under the operation's positional root using the same walker semantics as context-onboard
  mast_managed_zone:
    | the byte range strictly between $sentinel_begin and $sentinel_end inside an {agents_md_file} ; the sentinel lines themselves are NOT part of the zone and are immutable to
    | this operation
  zone_state:
    | structural classification of an {mast_managed_zone}'s current content by literal marker scan -- {placeholder_zone} when $placeholder_marker is present on its own line at
    | column 0 ; {generated_zone} when $generated_marker is present on its own line at column 0 (and $placeholder_marker is absent) ; {foreign_zone} when neither marker is present
    | ; {malformed_outer} when the surrounding sentinels themselves are in context-onboard's `malformed_state`
  placeholder_zone:
    | an {mast_managed_zone} containing $placeholder_marker ; render treats it as equivalent to empty for first-populate per context-onboard invariant.placeholder_structural
  generated_zone:
    | an {mast_managed_zone} containing $generated_marker and not $placeholder_marker ; render re-generates content and writes if and only if the bytes differ from the current
    | run's output
  foreign_zone:
    | an {mast_managed_zone} containing neither $placeholder_marker nor $generated_marker ; the zone has been hand-edited by a human after onboard and before render ; render
    | REFUSES to mutate the file
  malformed_outer:
    | an {agents_md_file} whose sentinel pair fails context-onboard's well-formed test ; render skips the file and emits a malformed diagnostic , deferring repair to
    | context-onboard

Boundary
  in:
    | the `mast context render` operation surface ; discovery of {agents_md_file} via $discover_with_filter ; structural classification of {mast_managed_zone} into one of
    | {placeholder_zone} , {generated_zone} , {foreign_zone} , or {malformed_outer} ; layout selection and body emission per the context-render-layout DSL (the {root_layout} versus
    | {per_domain_layout} dispatch, the {sparse_form} threshold, the {target_section} and {target_file_block} shapes, the {footer_template} with its {help_discovery_block} and
    | {discovery_pointers_block} sub-blocks) ; zone-bounded write routing via $compare_and_maybe_write ; the `--check` drift-detection mode
  out:
    | modifying any byte outside {mast_managed_zone} -- the sentinel lines themselves AND all surrounding human-authored content are byte-identical to input ; inserting or
    | repairing missing or malformed sentinels (context-onboard owns that surface) ; creating a new {agents_md_file} where none exists (render assumes the file already exists with
    | a well-formed sentinel pair) ; localization of any rendered byte (the layout DSL in context-render-layout pins those bytes ASCII-only and version-locked) ; running any .mspec
    | parser or formatter against the AGENTS.md content (the rendered zone is markdown , not .mspec , and bypasses every .mspec lint and format path) ; pre-caching inbound cite
    | tables , outbound cite tables , inbound ref tables , or a spec roster into {per_domain_layout} (these were emitted in v3 but ablated in v4 -- agents reach them via the
    | {footer_template} CLI pointers) ; rule-level target granularity in {target_file_block} (today targets bind to spec-level symbols ; rule-level binding requires a
    | constraint-text scan join that is tracked by the context-render-layout R3 open marker)

Invariant I1.deterministic_offline [active]
  | $context_render performs no network I/O , no subprocess execution beyond the in-process atomic rename , no clock reads , and no RNG ; identical corpus state plus identical
  | input file bytes produce byte-identical output bytes across runs , machines , and locales

Invariant I2.zone_bounded [active]
  | for every {agents_md_file} the operation processes , every byte outside {mast_managed_zone} appears at the same byte offset in the output as in the input , unchanged ; the
  | sentinel lines themselves are byte-identical to input ; only the bytes strictly between $sentinel_begin and $sentinel_end can change

Invariant I3.idempotent [active]
  | re-running $context_render over a {generated_zone} whose existing content equals the bytes the current run would produce leaves the file byte-identical and is reported as
  | `unchanged`

Invariant I4.placeholder_replaces [active]
  | an {mast_managed_zone} in {placeholder_zone} is treated as equivalent to empty for the first-populate decision per context-onboard invariant.placeholder_structural ; render
  | replaces the placeholder content with the generated content and reports the outcome as `wrote`

Invariant I5.foreign_refuses [active]
  | an {mast_managed_zone} in {foreign_zone} is NEVER overwritten ; render refuses to mutate the file , exits with the user-error code from cli-api-contract R7 user_error_path ,
  | and the diagnostic instructs the operator to inspect the zone and either delete its content manually or replace the foreign content with $placeholder_marker before re-running

Invariant I6.sentinels_untouched [active]
  | the $sentinel_begin and $sentinel_end lines themselves are NEVER written by render ; the operation reads them to locate the zone boundaries and treats their byte positions as
  | immutable

Rule R1 [active $context_render]
  Given a user invokes `mast context render` with at most one positional path and an optional `--check` flag
  Then the operation accepts no flags beyond `--check` and the globals inherited from cli-api-contract
    MUST one_positional: passing two or more positional paths exits with the user-error code from cli-api-contract R7 before any walk begins
    MUST no_force_no_dry_run:
      | no `--force` and no `--dry-run` flags exist ; `--check` is the sole non-writing mode , matching the sibling `mast context import` and `mast context onboard` flag surfaces
    MUST surface_enumerated: cli-api-contract R21 enumerates `render` as a visible context subcommand ; the render clap variant ships without a hide attribute

Rule R2 [active $context_render]
  Given the operation resolves the positional path (defaulting to `.`)
  Then
    | it dispatches by path kind and validates containment before any classification , mirroring context-onboard R2 exactly so the three context subcommands share one surface
    | contract
    MUST within_root:
      | every {agents_md_file} the operation touches MUST pass $ensure_within_root against the configured root ; positional paths that resolve outside the root exit with the
      | user-error code naming the path
    MUST file_short_circuit:
      | a positional path that resolves to a regular file is processed as a single-element set without invoking $discover_with_filter ; the file's base name is not required to
      | equal `AGENTS.md` so operators may target a renamed fixture explicitly
    MUST file_missing_error: a positional path that does not exist exits with the user-error code from cli-api-contract R7 with a diagnostic naming the path
    MUST dir_via_shared_walker:
      | a positional path that resolves to a directory is walked via $discover_with_filter with a filename predicate matching `AGENTS.md` , in byte-wise ascending path order ; the
      | operation MUST NOT inline a walker or copy ignore-rule logic from index-discovery
    MUST sorted_consumption: discovered paths are consumed in the ascending order $discover_with_filter returns ; no re-sort

Rule R3 [active $context_render]
  Given $context_render has read the bytes of one {agents_md_file}
  Then it classifies the file's {mast_managed_zone} into exactly one of {placeholder_zone} , {generated_zone} , {foreign_zone} , or {malformed_outer} by structural marker scan
    MUST locate_sentinels:
      | classification first locates the line matching context-onboard's {sentinel_begin_grammar} at column 0 outside any code-block context , and the line matching
      | {sentinel_end_grammar} at column 0 outside any code-block context , with the BEGIN line at a lower byte offset than the END line ; failure to find this pair (per
      | context-onboard's {malformed_state}) classifies the file as {malformed_outer}
    MUST marker_priority:
      | when both $placeholder_marker and $generated_marker appear inside the zone , the file is classified as {placeholder_zone} ; this priority matches
      | invariant.placeholder_replaces and handles the edge case of a malformed first-populate
    MUST classify_generated:
      | an {mast_managed_zone} containing $generated_marker on its own line at column 0 and NOT containing $placeholder_marker is classified as {generated_zone}
    MUST classify_foreign: an {mast_managed_zone} containing neither $placeholder_marker nor $generated_marker is classified as {foreign_zone}
    MUST malformed_outer_skip:
      | a file in {malformed_outer} is left untouched , the operation continues processing subsequent files , aggregates the malformed cases into the per-file diagnostic list , and
      | exits the overall run with the user-error code from cli-api-contract R7 ; the diagnostic for each malformed file names the path and the specific malformation kind , reusing
      | context-onboard's diagnostic vocabulary

Rule R4 [retired]
  Given the layout DSL has been extracted into context-render-layout R1
  Then this rule is retired in favor of context-render-layout R1 (target_specs selection , canonical_sort , sparse_form_threshold)
    MAY pointer: see context-render-layout R1 for the {target_specs} computation and canonical sort that previously lived in this rule

Rule R5 [retired]
  Given the layout DSL has been extracted into context-render-layout R2
  Then this rule is retired in favor of context-render-layout R2 (layout dispatch , root heading , root grouped and sparse bodies , overflow emission , footer emission)
    MAY pointer:
      | see context-render-layout R2 for the {root_layout} body construction that previously lived in this rule ; $build_zone_content remains owned by this spec and consumes the
      | layout DSL primitives the child defines

Rule R6 [active $build_zone_content]
  Given $build_zone_content has produced the post-mutation zone bytes for one {agents_md_file}
  Then
    | $context_render constructs the full post-mutation file bytes by splicing the new zone content between the existing sentinel lines , and the resulting bytes are routed through
    | $compare_and_maybe_write
    MUST splice_only:
      | post-mutation bytes equal -- pre-sentinel-BEGIN bytes (verbatim) , the $sentinel_begin line (verbatim) , a newline (verbatim) , the new zone bytes , a newline (verbatim) ,
      | the $sentinel_end line (verbatim) , post-sentinel-END bytes (verbatim) ; no other transformation
    MUST via_compare_helper:
      | write classification MUST come from $compare_and_maybe_write ; the operation MUST NOT inline a read-then-compare-then-write loop ; the verdict variants exposed by the
      | helper today are `Unchanged` , `Wrote` , and `WouldChange` (a `Missing` verdict was considered but not landed) -- these three are the sole drift surface
    MUST check_no_tempfile:
      | with `--check` set , the operation MUST NOT create temporary files , MUST NOT call any atomic_write helper , and MUST NOT open any {agents_md_file} for writing ;
      | classification reads only ; the on-disk state is provably unchanged after the run
    MUST exit_code_table:
      | the exit code from $context_render is the maximum severity of any per-file outcome , per the following table -- `unchanged` exits with the success code , `wrote` exits with
      | the success code , `WouldChange` (under --check) exits with the finding code from cli-api-contract R7 , {foreign_zone} refusal exits with the user-error code ,
      | {malformed_outer} refusal exits with the user-error code , filesystem I/O failure exits with the internal-error code from cli-api-contract R7 internal_path
    MUST error_type:
      | errors surfaced by this operation are variants on $context_error so the `mast context` family presents one error surface to the top-level CLI ; the variants added for
      | render are `RenderForeignZone` (user-error per invariant.foreign_refuses) , `RenderWouldChange` (finding under --check) , and `CorpusLoad` (internal per cli-api-contract R7
      | internal_path)

Rule R7 [active $context_render]
  Given this spec adds a third operation to the `mast context` family
  Then it MUST NOT regress the behavior of the two sibling specs that already merged
    MUST sentinel_compatibility:
      | render and onboard share the same $sentinel_begin , $sentinel_end , and $placeholder_marker constants ; if onboard inserts the canonical placeholder zone , render's
      | classifier MUST recognize it as {placeholder_zone} on the first pass ; the round-trip onboard then render is byte-stable
    MUST import_unaffected:
      | $context_render MUST NOT read , modify , or delete any `.mspec` file ; the import operation's invariant.agents_md_read_only is preserved (import never writes AGENTS.md ;
      | render only writes inside the sentinel zone ; the two operations have disjoint write surfaces)
    MUST shared_helpers_unchanged:
      | the helpers reused by all three operations ($discover_with_filter , $compare_and_maybe_write , $ensure_within_root) are NOT modified by this spec ; render is a pure
      | consumer

Rule R8 [retired]
  Given the layout DSL has been extracted into context-render-layout R3
  Then this rule is retired in favor of context-render-layout R3 (target_section emission , target_file_block format , per-domain no-count-column restatement)
    MAY pointer:
      | see context-render-layout R3 for the {per_domain_layout} emission rules that previously lived in this rule ; the corpus-facet and rule-level-granularity open markers have
      | moved with it
