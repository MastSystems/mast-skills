import { Link } from "@tanstack/react-router";
import type { Blocker } from "@/domain";
import { StatusChip } from "@/components/StatusChip";

/**
 * "Ready to ship" / "Blocked by …" strip directly beneath the hero graph.
 *
 * `blockedBy` is the spec's transitive non-active dependency closure as
 * computed by the daemon — empty list = ready to ship, non-empty = these
 * specs are gating implementation. Inverse direction (this spec blocking
 * others from shipping) is deferred to v2 to avoid N+1 queries; we surface
 * a hint when this spec is itself non-active so the user knows to expect it.
 */
export interface BlockedByCalloutProps {
  blockedBy: ReadonlyArray<Blocker>;
  selfIsActive: boolean;
}

export function BlockedByCallout({ blockedBy, selfIsActive }: BlockedByCalloutProps) {
  if (blockedBy.length === 0) {
    return (
      <div className="flex items-center gap-3 rounded-lg border border-emerald-300/40 bg-emerald-50 px-3 py-2 text-sm text-emerald-800 dark:border-emerald-900/60 dark:bg-emerald-950/40 dark:text-emerald-200">
        <span
          aria-hidden
          className="inline-block h-2 w-2 rounded-full"
          style={{ background: "var(--status-active)" }}
        />
        <span className="font-medium">Ready to ship</span>
        <span className="text-xs opacity-75">no blocking specs in the dependency closure</span>
      </div>
    );
  }

  return (
    <div className="flex flex-wrap items-center gap-2 rounded-lg border border-amber-300/40 bg-amber-50 px-3 py-2 text-sm text-amber-900 dark:border-amber-900/60 dark:bg-amber-950/40 dark:text-amber-200">
      <span
        aria-hidden
        className="inline-block h-2 w-2 rounded-full"
        style={{ background: "var(--status-queued)" }}
      />
      <span className="font-medium">
        Blocked by {blockedBy.length} spec{blockedBy.length === 1 ? "" : "s"}:
      </span>
      <ul className="flex flex-wrap items-center gap-1.5">
        {blockedBy.map((b) => (
          <li key={b.id} className="flex items-center gap-1">
            <Link
              to="/spec/$specId"
              params={{ specId: b.id }}
              className="font-mono text-xs text-amber-900 underline-offset-2 hover:underline dark:text-amber-100"
              title={b.title}
            >
              {b.id}
            </Link>
            <StatusChip status={b.status} />
          </li>
        ))}
      </ul>
      {!selfIsActive && (
        <span className="ml-auto text-xs opacity-75">
          (this spec is not active — it may itself be blocking downstream work)
        </span>
      )}
    </div>
  );
}
