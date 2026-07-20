// Thin mutation client for the mask write surface (P7-T3).
//
// Exposes typed async functions for each mutation verb.  The wire encoding
// follows the `{clear, set}` FieldUpdate tri-state contract:
//   - `Unchanged` → omit the field entirely (codegen default)
//   - `Set(v)`    → `{ set: v }`
//   - `Clear`     → `{ clear: true }`
//
// Architecture notes (web/AGENTS.md):
//   - Only `src/domain/` may import from `@/generated`.  This service module
//     imports typed document nodes from `@/domain/mutations` (domain-layer
//     boundary), not from `@/generated` directly.
//   - The `useMutation` React hook variant below integrates with TanStack
//     Query so views invalidate the query cache on success without importing
//     GraphQL machinery.

import { useMutation, useQueryClient } from "@tanstack/react-query";
import type { GraphQLClient } from "graphql-request";
import type {
  PatchInput,
  MarchPatchInput,
  MtypesPatchInput,
  SpecSelectorInput,
  BatchPersistOp,
} from "@/generated/graphql";
import {
  PatchSpecMutationDoc,
  PatchBatchMutationDoc,
  PatchMarchMutationDoc,
  PatchMtypesMutationDoc,
} from "@/domain/mutations";
import { gqlClient } from "@/lib/client";

// ─── Domain result type ────────────────────────────────────────────────────

export interface MutationFinding {
  code: string;
  severity: string;
  line: number;
  col: number;
  message: string;
  entry: string | null | undefined;
}

export interface BaselineMismatch {
  expected: string;
  found: string;
}

export interface MutationOutcome {
  success: boolean;
  message: string | null | undefined;
  baseFingerprint: string | null | undefined;
  formattedPreview: string | null | undefined;
  baselineMismatch: BaselineMismatch | null | undefined;
  findings: MutationFinding[];
  warnings: string[];
}

// ─── patchSpec ─────────────────────────────────────────────────────────────

export interface PatchSpecArgs {
  selector: SpecSelectorInput;
  mask: PatchInput;
  dryRun?: boolean;
}

export async function patchSpec(
  args: PatchSpecArgs,
  client: GraphQLClient = gqlClient,
): Promise<MutationOutcome> {
  const wire = await client.request(PatchSpecMutationDoc, {
    selector: args.selector,
    mask: args.mask,
    dryRun: args.dryRun ?? false,
  });
  return normaliseMutationResult(wire.patchSpec);
}

export function usePatchSpec() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (args: PatchSpecArgs) => patchSpec(args),
    onSuccess: () => {
      // Invalidate spec-related queries so the UI reflects the mutation.
      void queryClient.invalidateQueries({ queryKey: ["board-specs"] });
      void queryClient.invalidateQueries({ queryKey: ["spec-neighborhood"] });
      void queryClient.invalidateQueries({ queryKey: ["xray-graph"] });
    },
  });
}

// ─── patchBatch ────────────────────────────────────────────────────────────

export interface PatchBatchArgs {
  ops: BatchPersistOp[];
  dryRun?: boolean;
  allowBreaking?: boolean;
}

export async function patchBatch(
  args: PatchBatchArgs,
  client: GraphQLClient = gqlClient,
): Promise<MutationOutcome> {
  const wire = await client.request(PatchBatchMutationDoc, {
    ops: args.ops,
    dryRun: args.dryRun ?? false,
    allowBreaking: args.allowBreaking ?? false,
  });
  return normaliseMutationResult(wire.patchBatch);
}

export function usePatchBatch() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (args: PatchBatchArgs) => patchBatch(args),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["board-specs"] });
      void queryClient.invalidateQueries({ queryKey: ["spec-neighborhood"] });
      void queryClient.invalidateQueries({ queryKey: ["xray-graph"] });
    },
  });
}

// ─── patchMarch ────────────────────────────────────────────────────────────

export interface PatchMarchArgs {
  selector: SpecSelectorInput;
  mask: MarchPatchInput;
  dryRun?: boolean;
}

export async function patchMarch(
  args: PatchMarchArgs,
  client: GraphQLClient = gqlClient,
): Promise<MutationOutcome> {
  const wire = await client.request(PatchMarchMutationDoc, {
    selector: args.selector,
    mask: args.mask,
    dryRun: args.dryRun ?? false,
  });
  return normaliseMutationResult(wire.patchMarch);
}

export function usePatchMarch() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (args: PatchMarchArgs) => patchMarch(args),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["xray-graph"] });
    },
  });
}

// ─── patchMtypes ───────────────────────────────────────────────────────────

export interface PatchMtypesArgs {
  selector: SpecSelectorInput;
  mask: MtypesPatchInput;
  dryRun?: boolean;
}

export async function patchMtypes(
  args: PatchMtypesArgs,
  client: GraphQLClient = gqlClient,
): Promise<MutationOutcome> {
  const wire = await client.request(PatchMtypesMutationDoc, {
    selector: args.selector,
    mask: args.mask,
    dryRun: args.dryRun ?? false,
  });
  return normaliseMutationResult(wire.patchMtypes);
}

export function usePatchMtypes() {
  const queryClient = useQueryClient();
  return useMutation({
    mutationFn: (args: PatchMtypesArgs) => patchMtypes(args),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: ["xray-graph"] });
    },
  });
}

// ─── Helpers ───────────────────────────────────────────────────────────────

// Normalise the wire MutationResult into a stable domain-facing shape.
// The wire type is generated; `normaliseMutationResult` is the single boundary
// that maps it to `MutationOutcome` so the rest of the service layer and tests
// never import from `@/generated`.
function normaliseMutationResult(wire: {
  success: boolean;
  message?: string | null;
  baseFingerprint?: string | null;
  formattedPreview?: string | null;
  baselineMismatch?: { expected: string; found: string } | null;
  findings: Array<{
    code: string;
    severity: string;
    line: number;
    col: number;
    message: string;
    entry?: string | null;
  }>;
  warnings: string[];
}): MutationOutcome {
  return {
    success: wire.success,
    message: wire.message,
    baseFingerprint: wire.baseFingerprint,
    formattedPreview: wire.formattedPreview,
    baselineMismatch: wire.baselineMismatch ?? null,
    findings: wire.findings.map((f) => ({
      code: f.code,
      severity: f.severity,
      line: f.line,
      col: f.col,
      message: f.message,
      entry: f.entry,
    })),
    warnings: wire.warnings,
  };
}
