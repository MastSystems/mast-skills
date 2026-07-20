// Domain primitives. Entity classes live in sibling modules (`board.ts`,
// `xray.ts`); each owns a private constructor and a static `fromGraphQL`
// factory. The codegen output in `@/generated` is the SPA's proto-equivalent
// (TypeScript struct generated from the SDL that the Rust daemon also
// materializes from); factories are the only path from that proto-equivalent
// into the SPA's domain.
//
// Convention: only modules under `src/domain/` import from `@/generated`.

export type SpecId = string;
export type RuleNumber = number;
export type Status = "pending" | "queued" | "active" | "amended" | "retired" | "draft" | "unset";
export type EdgeKind = "DependsOn" | "Extends" | "Cites" | "References" | "Targets" | "attaches" | "Connects";
export type ComponentId = string;

export const STATUSES: ReadonlyArray<Status> = [
  "pending",
  "queued",
  "active",
  "amended",
  "retired",
];

export function parseStatus(value: string): Status {
  const lc = value.toLowerCase();
  switch (lc) {
    case "pending":
    case "queued":
    case "active":
    case "amended":
    case "retired":
    case "draft":
    case "unset":
      return lc;
    default:
      return "unset";
  }
}

// Note on mutations: serve-daemon is read-only (queries_only_no_mutations).
// When write paths land, every mutating view should call BoardSpec.toWire()
// (or similar) on the whole entity and send it back unmodified outside the
// fields it explicitly changed — the "Expando" guarantee: never accidentally
// clear a field the SPA doesn't know about. Add toWire() at that time.
