import type { ComponentKind } from "@/domain";

interface GlyphProps {
  color: string;
  r: number;
}

// All glyphs drawn in a ±6 coordinate space, scaled by r/8 to fit inside the node circle.
// Stroke-only (fill="none") with thick strokes so they're visible at small sizes.

function Database({ color }: GlyphProps) {
  return (
    <>
      <ellipse cx={0} cy={-2.5} rx={4} ry={1.5} stroke={color} fill="none" strokeWidth={1.2} />
      <path d="M-4 -2.5v5c0 .8 1.8 1.5 4 1.5s4-.7 4-1.5v-5" stroke={color} fill="none" strokeWidth={1.2} />
    </>
  );
}

function Service({ color }: GlyphProps) {
  return (
    <>
      <rect x={-4} y={-4.5} width={8} height={3.5} rx={.8} stroke={color} fill="none" strokeWidth={1.2} />
      <rect x={-4} y={1} width={8} height={3.5} rx={.8} stroke={color} fill="none" strokeWidth={1.2} />
      <circle cx={-2} cy={-2.8} r={.5} fill={color} />
      <circle cx={-2} cy={2.8} r={.5} fill={color} />
    </>
  );
}

function Queue({ color }: GlyphProps) {
  return (
    <>
      <rect x={-4} y={-4} width={8} height={8} rx={.8} stroke={color} fill="none" strokeWidth={1.2} />
      <path d="M-4 1h2.5l1.5 2 1.5-2H4" stroke={color} fill="none" strokeWidth={1.2} />
    </>
  );
}

function Cache({ color }: GlyphProps) {
  return (
    <path d="M.5 -5 -3.5 .5h3.5L0 4.5 4 -1H.5z" stroke={color} fill={color} fillOpacity={0.15} strokeWidth={1.2} strokeLinejoin="round" />
  );
}

function Gateway({ color }: GlyphProps) {
  return (
    <path d="M0 -5c1.2.7 2.8 1.2 4 1.2v4c0 2.8-1.8 4.3-4 5.3-2.2-1-4-2.5-4-5.3v-4c1.2 0 2.8-.5 4-1.2z" stroke={color} fill="none" strokeWidth={1.2} />
  );
}

function Worker({ color }: GlyphProps) {
  return (
    <>
      <circle cx={0} cy={0} r={2.2} stroke={color} fill="none" strokeWidth={1.2} />
      <path d="M0-5v1.5M0 3.5V5M-4.3-2.5l1.3.8M3 1.7l1.3.8M-4.3 2.5l1.3-.8M3-1.7l1.3-.8" stroke={color} strokeWidth={1.2} />
    </>
  );
}

function Stream({ color }: GlyphProps) {
  return (
    <path d="M-5 0c1.2-2 2.4-2 3.6 0s2.4 2 3.6 0 2.4-2 3.6 0" stroke={color} fill="none" strokeWidth={1.4} strokeLinecap="round" />
  );
}

function Store({ color }: GlyphProps) {
  return (
    <>
      <ellipse cx={0} cy={-2} rx={3.5} ry={1.3} stroke={color} fill="none" strokeWidth={1.2} />
      <path d="M-3.5 -2v4.5c0 .7 1.6 1.3 3.5 1.3s3.5-.6 3.5-1.3V-2" stroke={color} fill="none" strokeWidth={1.2} />
    </>
  );
}

function Api({ color }: GlyphProps) {
  return (
    <>
      <circle cx={0} cy={0} r={4.5} stroke={color} fill="none" strokeWidth={1.2} />
      <path d="M-4.5 0h9M0-4.5a8 8 0 0 1 0 9 8 8 0 0 1 0-9" stroke={color} fill="none" strokeWidth={.8} />
    </>
  );
}

function Proxy({ color }: GlyphProps) {
  return (
    <>
      <rect x={-4} y={.5} width={8} height={4} rx={.8} stroke={color} fill="none" strokeWidth={1.2} />
      <circle cx={-2} cy={2.5} r={.5} fill={color} />
      <circle cx={0} cy={2.5} r={.5} fill={color} />
      <path d="M0-2.5v3M-2.5-4.5l2.5 2 2.5-2" stroke={color} fill="none" strokeWidth={1.2} strokeLinecap="round" />
    </>
  );
}

function Scheduler({ color }: GlyphProps) {
  return (
    <>
      <circle cx={0} cy={0} r={4.5} stroke={color} fill="none" strokeWidth={1.2} />
      <path d="M0-2.5v2.5l2 1.2" stroke={color} fill="none" strokeWidth={1.2} strokeLinecap="round" />
    </>
  );
}

function Registry({ color }: GlyphProps) {
  return (
    <>
      <path d="M-3.5-5v10M0-5v10M3.5-5v10" stroke={color} strokeWidth={1.2} />
      <path d="M-4.5-5h10M-4.5 5h10" stroke={color} strokeWidth={.8} />
    </>
  );
}

function Broker({ color }: GlyphProps) {
  return (
    <>
      <path d="M-2.5-2l2.5 2.5 2.5-2.5M-4-4l4 4 4-4" stroke={color} fill="none" strokeWidth={1.2} strokeLinecap="round" />
      <path d="M0 0v4.5" stroke={color} strokeWidth={1.2} />
      <path d="M-2 4.5h4" stroke={color} strokeWidth={1.2} strokeLinecap="round" />
    </>
  );
}

function GenericComponent({ color }: GlyphProps) {
  return (
    <>
      <rect x={-3} y={-3} width={6} height={6} rx={1} stroke={color} fill="none" strokeWidth={1.2} />
      <rect x={-4.5} y={-1.5} width={2} height={3} rx={.4} stroke={color} fill={color} fillOpacity={0.3} strokeWidth={.8} />
    </>
  );
}

const GLYPH_MAP: Record<ComponentKind, React.FC<GlyphProps>> = {
  component: GenericComponent,
  service: Service,
  database: Database,
  queue: Queue,
  cache: Cache,
  gateway: Gateway,
  worker: Worker,
  stream: Stream,
  store: Store,
  api: Api,
  proxy: Proxy,
  scheduler: Scheduler,
  registry: Registry,
  broker: Broker,
};

export function ComponentKindGlyph({
  kind,
  color,
  r,
}: {
  kind: ComponentKind;
  color: string;
  r: number;
}) {
  const Glyph = GLYPH_MAP[kind] ?? GenericComponent;
  const scale = r / 8;
  return (
    <g transform={`scale(${scale})`}>
      <Glyph color={color} r={r} />
    </g>
  );
}
