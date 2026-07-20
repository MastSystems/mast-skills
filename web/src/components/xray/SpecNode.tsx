import { memo } from "react";
import { Handle, Position, type NodeProps } from "@xyflow/react";
import type { Status } from "@/domain";
import { TIER_SIZE, type Tier } from "@/lib/tiers";
import { cn } from "@/lib/cn";

export interface SpecNodeData extends Record<string, unknown> {
  specId: string;
  title: string;
  status: Status;
  dimmed: boolean;
  magnified: boolean;
  dimmedByHover: boolean;
  tier: Tier;
  onOpen: (id: string) => void;
  mass: number;
}

function SpecNodeImpl({ data, selected }: NodeProps) {
  const d = data as SpecNodeData;
  const { w, h } = TIER_SIZE[d.tier];
  const showLabels = d.tier >= 4;
  const showIdOnly = d.tier === 2 || d.tier === 3;
  const radius = Math.round(0.36 * Math.min(w, h));
  const opacity = d.dimmedByHover ? 0.25 : d.dimmed ? 0.18 : 1;
  return (
    <div style={{ position: "relative", width: w, height: h }}>
      <div
        onClick={() => d.onOpen(d.specId)}
        style={{
          width: w,
          height: h,
          borderRadius: radius,
          background: "#1a1a2e",
          borderColor: `var(--status-${d.status})`,
          opacity,
          transition: "opacity 200ms ease-out",
        }}
        className={cn(
          "group relative cursor-pointer overflow-hidden border-2",
          selected && "ring-2 ring-accent",
        )}
        title={`${d.specId} — ${d.title}`}
      >
        <div
          className="absolute left-0 top-0 h-full w-1.5"
          style={{ background: `var(--status-${d.status})` }}
        />
        {showLabels && (
          <div className="ml-2.5 flex h-full flex-col justify-center px-2 text-white">
            <div className="truncate font-mono text-[11px]">{d.specId}</div>
            <div className="truncate text-[10px] opacity-70">{d.title}</div>
          </div>
        )}
        {showIdOnly && (
          <div className="ml-2 flex h-full items-center px-1 font-mono text-[10px] text-white">
            {d.specId}
          </div>
        )}
        <Handle type="target" position={Position.Left} className="!h-0 !w-0 !border-0 !bg-transparent" />
        <Handle type="source" position={Position.Right} className="!h-0 !w-0 !border-0 !bg-transparent" />
      </div>
    </div>
  );
}

export const SpecNode = memo(SpecNodeImpl);
