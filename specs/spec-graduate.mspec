spec: spec-graduate
title: Graduation workflow: batched typed update-rule-status patches under the unified write pipeline
status: active
version: 1

uses { component:SpecPatch, component:Spec } from cli

Targets
  $graduate_fn @file=inspect/src/lib.rs#graduate
  $rule_set_status @file=manager/core/src/patch.rs#RuleSetStatus

Depends on
  cli-api-contract >= 1
  design-lifecycle >= 4
  spec-access >= 1

Define
  graduate_op:
    | the graduation operation invoked on a spec under the spec CRUD subcommand tree contracted by spec-access ; it transitions every rule chip from new to active with appropriate
    | anchors and applies the result through the patch provenance contracted by spec-access R8 distinct_provenances

Boundary
  in: the {graduate_op} operation including its batch-of-typed-update-rule-status composition , atomicity guarantee , no-text-pipe contract , and anchor-resolution timing
  out:
    | the underlying unified write pipeline itself , contracted by spec-access R8 ; the typed patch surface for individual rule mutations , contracted by spec-access R10 ; the CLI
    | surface flag set , contracted by cli-api-contract and per-namespace CLI specs ; the AnchorKind graduation gate that rejects Design and Plan anchors , contracted by
    | design-lifecycle R6

Invariant I1.atomic_batch [active]
  the patches that make up a single {graduate_op} invocation are applied as a single all-or-nothing batch ; partial graduation states are not observable on disk

Rule R1 [active $graduate_fn]
  Given a graduation operation is invoked on a spec under the spec CRUD subcommand tree contracted by spec-access
  Then
    | {graduate_op} flips every rule chip from new to active with appropriate anchors and applies the result through the patch provenance contracted by spec-access R8
    | distinct_provenances
    MUST patch_composer:
      | the graduate operation constructs a batch of typed update-rule-status patches (one per graduating rule) plus any spec-status header transition, and submits them through the
      | unified write pipeline ; no separate canonical-text-to-stdout path is exposed
    MUST atomic_batch: the patches are applied as a single batch with all-or-nothing atomicity ; partial graduation states are not observable on disk
    MUST no_text_pipe:
      | the operation MUST NOT emit canonical text to stdout for pipe-through composition with the receive-bytes provenance ; the previous pipe-and-rewrite pattern is retired
    MUST anchor_resolution:
      | anchors are caller-supplied per rule at the time of graduation ; the graduate function takes an anchor map keyed by rule ID and performs no automatic inference from
      | References or Targets entries
    MUST status_auto_flip:
      | when the batch graduates the last new-chipped rule (and every new invariant entry) of a spec whose status is new , the spec-level status flips to active in the same atomic
      | write , per spec-access R10
    MUST validation_uniform:
      | the resulting batch passes per-file lint and produces canonical formatted output before disk write , per spec-access R8 lint_gate_uniform and spec-access R8
      | format_gate_uniform
    success.single_invocation:
      | `graduate()` on a spec with N new rules either flips all N (plus the spec status) in one returned result or fails with `GraduateError::MissingAnchors` naming every
      | anchorless rule ; there is no partial-result mode

Rule R2 [active $rule_set_status]
  Given each typed update-rule-status patch composing {graduate_op} addresses a single rule and carries that rule's anchor set
  Then the operation MUST construct one such patch per graduating rule and submit them as a single batch through the unified write pipeline contracted by spec-access R8
    MUST one_patch_per_rule:
      | every rule transitioning from new to active in this invocation has exactly one corresponding update-rule-status patch in the batch ; rules already in active or retired
      | states are not re-patched ; rules in draft or queued states are not transitioned by this operation
    MUST typed_patch_payload:
      | each patch is a typed update-rule-status payload over the patch sum surfaced by spec-access R8 distinct_provenances ; no free-text replacement leg is exposed
    MUST anchors_carried:
      | each patch carries the resolved anchors for its target rule as inputs to the typed payload ; the rule's lifecycle field becomes active and its anchor list is populated
      | atomically with the lifecycle transition
    MUST batch_order_deterministic: patches are ordered by ascending rule ID within the batch so a dry-run preview is stable across invocations
    MUST public_surface:
      | the typed update-rule-status patch is independently exposed as `mast spec patch <id> rule set-status` over the `Patch::RuleSetStatus` payload , so external tooling can
      | compose its own single-rule transitions without invoking {graduate_op}

Rule R3 [active $graduate_fn]
  Given a graduating rule MUST land in the active lifecycle state with at least one resolved anchor (per the lint-per-file-chips contract that active-chipped rules carry anchors)
  Then
    | {graduate_op} MUST resolve anchors for every rule in the batch before any patch is applied , and MUST refuse the entire batch when any rule's anchor set is empty after
    | resolution
    MUST resolve_before_apply:
      | anchor resolution runs as a preflight pass over the parsed AST before any typed update-rule-status patch is constructed ; resolution outcomes are bound to rules in memory
      | and the batch is constructed from the resolved set
    MUST missing_anchor_aborts:
      | when any rule in the batch resolves to an empty anchor set , the operation exits non-zero with a diagnostic naming every such rule and applies no patches ; the on-disk file
      | is byte-identical to its pre-invocation state per spec-access R8 atomic_rename
    MUST anchors_declared:
      | anchors are strictly caller-supplied and are validated against the symbols declared in the spec's References and Targets blocks ; a supplied anchor name that is not a
      | declared symbol fails the batch with `GraduateError::UndeclaredAnchors` , and no inference walk maps constraint aliases to symbols
    MUST resolve_is_pure:
      | anchor resolution reads the parsed AST and the caller-supplied anchor arguments only ; no filesystem walk and no source-symbol probe is permitted within the resolution step
      | ; failures are surfaced as missing-anchor diagnostics not as I/O errors
