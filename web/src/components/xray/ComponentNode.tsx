import { memo } from "react";
import { Handle, Position, type NodeProps } from "@xyflow/react";
import { TIER_SIZE, type Tier } from "@/lib/tiers";
import { cn } from "@/lib/cn";

export interface ComponentNodeData extends Record<string, unknown> {
  componentId: string;
  name: string;
  domain: string;
  dimmed: boolean;
  magnified: boolean;
  dimmedByHover: boolean;
  tier: Tier;
  mass: number;
}

function ComponentNodeImpl({ data, selected }: NodeProps) {
  const d = data as ComponentNodeData;
  const { w, h } = TIER_SIZE[d.tier];
  const showFullLabel = d.tier >= 4;
  const showNameOnly = d.tier === 2 || d.tier === 3;
  const radius = Math.round(0.36 * Math.min(w, h));
  const opacity = d.dimmedByHover ? 0.25 : d.dimmed ? 0.18 : 1;
  return (
    <div style={{ position: "relative", width: w, height: h }}>
      <div
        style={{
          width: w,
          height: h,
          borderRadius: radius,
          background: "#0d0f1a",
          borderColor: "var(--layer-l6-fill)",
          opacity,
          transition: "opacity 200ms ease-out",
        }}
        className={cn(
          "group relative overflow-hidden border-2",
          selected && "ring-2 ring-accent",
        )}
        title={`${d.name} (${d.domain})`}
      >
        {showFullLabel && (
          <div className="flex h-full flex-col justify-center px-2.5 text-white">
            <div className="truncate font-mono text-[11px]" style={{ color: "var(--layer-l6-fill)" }}>{d.name}</div>
            <div className="truncate text-[10px] opacity-60">{d.domain}</div>
          </div>
        )}
        {showNameOnly && (
          <div className="flex h-full items-center px-1.5 font-mono text-[10px]" style={{ color: "var(--layer-l6-fill)" }}>
            {d.name}
          </div>
        )}
        <Handle type="target" position={Position.Left} className="!h-0 !w-0 !border-0 !bg-transparent" />
        <Handle type="source" position={Position.Right} className="!h-0 !w-0 !border-0 !bg-transparent" />
      </div>
    </div>
  );
}

export const ComponentNode = memo(ComponentNodeImpl);
