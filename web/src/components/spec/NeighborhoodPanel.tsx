import { useMemo, useState } from "react";
import { Link } from "@tanstack/react-router";
import type { EdgeKind, Neighbor } from "@/domain";
import { EDGE_COLOR, EDGE_LABEL } from "@/lib/edgeKinds";
import { cn } from "@/lib/cn";

export interface NeighborhoodPanelProps {
  neighbors: ReadonlyArray<Neighbor>;
  selectedKind: EdgeKind | null;
  onSelect: (kind: EdgeKind | null) => void;
}

const PANEL_KINDS: ReadonlyArray<EdgeKind> = [
  "DependsOn",
  "Extends",
  "attaches",
  "Cites",
  "References",
  "Targets",
];

export function NeighborhoodPanel({ neighbors, selectedKind, onSelect }: NeighborhoodPanelProps) {
  const [expandedKind, setExpandedKind] = useState<EdgeKind | null>(null);

  const byKind = useMemo(() => {
    const acc: Record<EdgeKind, { in: Neighbor[]; out: Neighbor[] }> = {
      DependsOn: { in: [], out: [] },
      Extends: { in: [], out: [] },
      attaches: { in: [], out: [] },
      Cites: { in: [], out: [] },
      References: { in: [], out: [] },
      Targets: { in: [], out: [] },
      Connects: { in: [], out: [] },
    };
    for (const n of neighbors) {
      acc[n.edge][n.direction === "in" ? "in" : "out"].push(n);
    }
    return acc;
  }, [neighbors]);

  return (
    <div className="rounded-lg border border-border bg-surface">
      <div className="flex items-center justify-between border-b border-border px-3 py-2">
        <h3 className="font-mono text-xs uppercase tracking-wide text-text-secondary">
          edges by kind
        </h3>
        {selectedKind && (
          <button
            type="button"
            onClick={() => onSelect(null)}
            className="font-mono text-[11px] text-text-tertiary hover:text-text-primary"
          >
            clear filter ({EDGE_LABEL[selectedKind]}) &times;
          </button>
        )}
      </div>
      <div>
        {PANEL_KINDS.map((k) => {
          const c = byKind[k];
          const inCount = c.in.length;
          const outCount = c.out.length;
          const isSelected = selectedKind === k;
          const isEmpty = inCount === 0 && outCount === 0;
          const isExpanded = expandedKind === k;

          return (
            <div key={k} className="border-t border-border/50">
              <div
                role="button"
                tabIndex={0}
                onClick={() => {
                  onSelect(isSelected ? null : k);
                  setExpandedKind(isExpanded ? null : k);
                }}
                onKeyDown={(ev) => {
                  if (ev.key === "Enter" || ev.key === " ") {
                    ev.preventDefault();
                    onSelect(isSelected ? null : k);
                    setExpandedKind(isExpanded ? null : k);
                  }
                }}
                className={cn(
                  "flex cursor-pointer items-center gap-3 px-3 py-1.5 text-sm transition-colors outline-none focus-visible:ring-2 focus-visible:ring-accent-ring",
                  isSelected ? "bg-raised" : "hover:bg-raised/60",
                  isEmpty && "opacity-50",
                )}
              >
                <span className="inline-flex items-center gap-2">
                  <span
                    aria-hidden
                    className="inline-block h-2.5 w-2.5 rounded-full"
                    style={{ background: EDGE_COLOR[k] }}
                  />
                  <span className="font-mono text-xs text-text-primary">{EDGE_LABEL[k]}</span>
                </span>
                <span className="ml-auto flex items-center gap-3 font-mono text-xs tabular-nums text-text-primary">
                  <span title="inbound">{inCount} in</span>
                  <span title="outbound">{outCount} out</span>
                  {!isEmpty && (
                    <span className="text-text-tertiary">{isExpanded ? "▾" : "▸"}</span>
                  )}
                </span>
              </div>
              {isExpanded && !isEmpty && (
                <div className="bg-sunken px-4 py-2">
                  {c.out.length > 0 && (
                    <div className="mb-1">
                      <span className="font-mono text-[10px] uppercase tracking-wide text-text-tertiary">out</span>
                      <div className="mt-0.5 flex flex-wrap gap-1">
                        {c.out.map((n) => (
                          <NeighborChip key={`${n.id}-${n.edge}-out`} neighbor={n} />
                        ))}
                      </div>
                    </div>
                  )}
                  {c.in.length > 0 && (
                    <div>
                      <span className="font-mono text-[10px] uppercase tracking-wide text-text-tertiary">in</span>
                      <div className="mt-0.5 flex flex-wrap gap-1">
                        {c.in.map((n) => (
                          <NeighborChip key={`${n.id}-${n.edge}-in`} neighbor={n} />
                        ))}
                      </div>
                    </div>
                  )}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}

function NeighborChip({ neighbor }: { neighbor: Neighbor }) {
  if (neighbor.kind === "spec") {
    return (
      <Link
        to="/spec/$specId"
        params={{ specId: neighbor.id }}
        className="inline-flex items-center rounded bg-raised px-1.5 py-0.5 font-mono text-[11px] text-accent hover:underline"
      >
        {neighbor.id}
      </Link>
    );
  }
  return (
    <span className="inline-flex items-center gap-1 rounded bg-raised px-1.5 py-0.5 font-mono text-[11px] text-text-primary">
      <span
        className="inline-block h-1.5 w-1.5 rounded-full"
        style={{ backgroundColor: "var(--layer-l6-fill)" }}
      />
      {neighbor.label}
    </span>
  );
}
