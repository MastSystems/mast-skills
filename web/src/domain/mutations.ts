// GraphQL mutation document definitions for the mask write surface.
//
// Follows the same pattern as `./queries.ts`: typed documents live in the
// domain layer and are the only boundary against `@/generated`.  The service
// layer (`src/services/mutation.ts`) imports these documents and dispatches
// them via the shared GraphQL client.
//
// SDL seam contract (P7-T3):
//   patchSpec(selector: SpecSelectorInput!, mask: PatchInput!, dryRun: Boolean! = false): MutationResult!
//   patchBatch(ops: [BatchPersistOp!]!, dryRun: Boolean! = false, allowBreaking: Boolean! = false): MutationResult!
//   patchMarch(selector: SpecSelectorInput!, mask: MarchPatchInput!, dryRun: Boolean! = false): MutationResult!
//   patchMtypes(selector: SpecSelectorInput!, mask: MtypesPatchInput!, dryRun: Boolean! = false): MutationResult!

import { graphql } from "@/generated";

// ─── patchSpec ─────────────────────────────────────────────────────────────
//
// Fields are inlined in each mutation document rather than referenced via a
// fragment spread so the `client-preset` fragment-masking layer does not
// obscure the concrete field types from the service module.  Fragment masking
// makes the `$fragmentRefs` opaque until `useFragment` is called, which is
// unnecessary indirection for a non-view consumer.

export const PatchSpecMutationDoc = graphql(`
  mutation PatchSpec(
    $selector: SpecSelectorInput!
    $mask: PatchInput!
    $dryRun: Boolean! = false
  ) {
    patchSpec(selector: $selector, mask: $mask, dryRun: $dryRun) {
      success
      message
      baseFingerprint
      formattedPreview
      baselineMismatch { expected found }
      findings { code severity line col message entry }
      warnings
    }
  }
`);

// ─── patchBatch ────────────────────────────────────────────────────────────

export const PatchBatchMutationDoc = graphql(`
  mutation PatchBatch(
    $ops: [BatchPersistOp!]!
    $dryRun: Boolean! = false
    $allowBreaking: Boolean! = false
  ) {
    patchBatch(ops: $ops, dryRun: $dryRun, allowBreaking: $allowBreaking) {
      success
      message
      baseFingerprint
      formattedPreview
      baselineMismatch { expected found }
      findings { code severity line col message entry }
      warnings
    }
  }
`);

// ─── patchMarch ────────────────────────────────────────────────────────────

export const PatchMarchMutationDoc = graphql(`
  mutation PatchMarch(
    $selector: SpecSelectorInput!
    $mask: MarchPatchInput!
    $dryRun: Boolean! = false
  ) {
    patchMarch(selector: $selector, mask: $mask, dryRun: $dryRun) {
      success
      message
      baseFingerprint
      formattedPreview
      baselineMismatch { expected found }
      findings { code severity line col message entry }
      warnings
    }
  }
`);

// ─── patchMtypes ───────────────────────────────────────────────────────────

export const PatchMtypesMutationDoc = graphql(`
  mutation PatchMtypes(
    $selector: SpecSelectorInput!
    $mask: MtypesPatchInput!
    $dryRun: Boolean! = false
  ) {
    patchMtypes(selector: $selector, mask: $mask, dryRun: $dryRun) {
      success
      message
      baseFingerprint
      formattedPreview
      baselineMismatch { expected found }
      findings { code severity line col message entry }
      warnings
    }
  }
`);

