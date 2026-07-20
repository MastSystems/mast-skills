import { useMemo, type ReactNode } from "react";
import type { SpecNeighborhood, Status } from "@/domain";
import { cn } from "@/lib/cn";

/**
 * Spec-detail dashboard. Sits between the header and the hero graph. The
 * structural layout is intentional — it is NOT a uniform flex-wrap:
 *
 *   Row 1 (vitals)      :  [   col-4 VITALS   ] [        col-8 PROGRESS         ]
 *   Row 2 (scoreboard)  :  [col-3] [col-3] [col-3] [col-3]                       (four peers)
 *   Row 3 (detail+mock) :  [        col-8 ANCHORS         ] [    col-4 MOCKS    ]
 *
 * Hierarchy: the headline answer "how far through the rules" gets the widest
 * tile in row 1; the secondary quantitative breakdown is row 2's four equal
 * peer tiles; row 3 splits between the dominant detail surface (anchors)
 * and a clearly-demoted provisional column (mocks). Tiles inside a row are
 * sized by *signal*, not by content length.
 *
 * Mocks are widgets that would require corpus grammar amendments to be real
 * — they ship with a yellow "mock" badge and dashed border so users
 * understand they're placeholders for future signals.
 */
export interface DashboardProps {
  data: SpecNeighborhood;
}

export function Dashboard({ data }: DashboardProps) {
  const { spec } = data;

  const ruleBuckets = useMemo(() => data.ruleStatusBuckets(), [data]);
  const prefixBuckets = useMemo(() => data.rulePrefixBuckets(), [data]);
  const domainCount = useMemo(() => data.domainCount(), [data]);
  const dependentCount = useMemo(() => data.dependentCount(), [data]);
  const citerCount = useMemo(() => data.distinctCiters(), [data]);
  const extendsByCount = useMemo(() => data.inboundOf("Extends").length, [data]);
  const depsOutCount = useMemo(() => data.outboundOf("DependsOn").length, [data]);

  return (
    <div className="grid grid-cols-12 gap-3">
      {/* Row 1 ── Vitals + Progress ─────────────────────────────────────── */}
      <Tile label="vitals" span="col-span-12 lg:col-span-4">
        <Vitals
          status={spec.status}
          archetype={spec.archetype}
          version={spec.version}
          blockedCount={data.blockedBy.length}
        />
      </Tile>
      <Tile label={`rule progress · ${spec.ruleCount} total`} span="col-span-12 lg:col-span-8">
        <RuleProgressBar buckets={ruleBuckets} total={spec.ruleCount} />
      </Tile>

      {/* Row 2 ── Scoreboard (four peers) ───────────────────────────────── */}
      <Tile label="rule mix" span="col-span-6 lg:col-span-3">
        <PrefixMix buckets={prefixBuckets} />
      </Tile>
      <Tile label="impact" span="col-span-6 lg:col-span-3">
        <ImpactTriple
          depsOut={depsOutCount}
          dependedOnBy={dependentCount}
          extendedBy={extendsByCount}
          citedBy={citerCount}
        />
      </Tile>
      <Tile label="footprint" span="col-span-6 lg:col-span-3">
        <Footprint
          componentCount={data.attachedComponents.length}
          domainCount={domainCount}
          components={data.attachedComponents}
        />
      </Tile>
      <Tile label="exports" span="col-span-6 lg:col-span-3">
        <Exports defines={data.defines} invariants={data.invariants} />
      </Tile>

      {/* Row 3 ── Anchors + Mocks ────────────────────────────────────────── */}
      <Tile
        label={`anchors · ${data.targetCount} target${data.targetCount === 1 ? "" : "s"} / ${data.refCount} ref${data.refCount === 1 ? "" : "s"}`}
        span="col-span-12 lg:col-span-8"
      >
        <Anchors targets={data.targets} totalTargets={data.targetCount} />
      </Tile>
      <div className="col-span-12 grid grid-cols-1 gap-3 lg:col-span-4">
        <Tile label="owner" mock>
          <MockOwner specId={spec.id} />
        </Tile>
        <Tile label="last touched" mock>
          <MockLastTouched />
        </Tile>
        <Tile label="lint health" mock>
          <MockLint />
        </Tile>
      </div>
    </div>
  );
}

// ─── Tile shell ──────────────────────────────────────────────────────────

interface TileProps {
  label: string;
  span?: string;
  mock?: boolean;
  children: ReactNode;
}

function Tile({ label, span, mock, children }: TileProps) {
  return (
    <section
      className={cn(
        "flex min-h-[72px] flex-col gap-2 rounded-lg border bg-surface px-3 py-2.5",
        mock
          ? "border-dashed border-amber-400/40 bg-amber-50/20 dark:border-amber-700/40 dark:bg-amber-950/10"
          : "border-border",
        span,
      )}
    >
      <header className="flex items-center justify-between gap-2">
        <span className="truncate font-mono text-[10px] uppercase tracking-wider text-text-secondary">
          {label}
        </span>
        {mock && (
          <span className="rounded-sm border border-amber-500/50 bg-amber-100/70 px-1 py-px font-mono text-[9px] uppercase tracking-wider text-amber-800 dark:border-amber-600/40 dark:bg-amber-950/40 dark:text-amber-300">
            mock
          </span>
        )}
      </header>
      <div className="flex flex-1 items-center">{children}</div>
    </section>
  );
}

// ─── Widget 1: Vitals (status + archetype + version + blocker hint) ─────

interface VitalsProps {
  status: Status;
  archetype: string | null;
  version: number;
  blockedCount: number;
}

function Vitals({ status, archetype, version, blockedCount }: VitalsProps) {
  const ready = status === "active" && blockedCount === 0;
  const blocked = blockedCount > 0;
  return (
    <div className="flex w-full items-baseline gap-2">
      <span
        className="inline-block h-2 w-2 shrink-0 rounded-full"
        style={{ background: `var(--status-${status})` }}
        aria-hidden
      />
      <span className="font-mono text-sm font-medium text-text-primary">
        {status}
      </span>
      {archetype && (
        <span className="rounded border border-border bg-raised px-1.5 py-px font-mono text-[10px] uppercase tracking-wide text-text-secondary">
          {archetype}
        </span>
      )}
      <span className="font-mono text-[11px] text-text-tertiary">v{version}</span>
      <span className="ml-auto font-mono text-[11px] text-text-secondary">
        {ready && <span className="text-emerald-600 dark:text-emerald-400">ready</span>}
        {blocked && <span className="text-amber-700 dark:text-amber-300">blocked · {blockedCount}</span>}
        {!ready && !blocked && <span>—</span>}
      </span>
    </div>
  );
}

// ─── Widget 2: Rule progress sparkbar ─────────────────────────────────────

interface RuleProgressBarProps {
  buckets: Record<Status, number>;
  total: number;
}

// Lifecycle statuses ordered so "shipped" segments paint leftmost and
// "in-flight" segments to the right. `unset` is intentionally omitted —
// it's a parse-failure sentinel, not a lifecycle stage; rules whose status
// returns `unset` are silently dropped from the progress visual. `draft`
// stays in the order so non-Active specs still render a bar.
const PROGRESS_ORDER: ReadonlyArray<Status> = [
  "active",
  "amended",
  "queued",
  "pending",
  "draft",
  "retired",
];

function RuleProgressBar({ buckets, total }: RuleProgressBarProps) {
  if (total === 0) {
    return (
      <div className="flex w-full items-center gap-2">
        <div className="h-2 flex-1 rounded-sm border border-dashed border-border" />
        <span className="font-mono text-[11px] italic text-text-tertiary">
          no rules yet
        </span>
      </div>
    );
  }
  const segments = PROGRESS_ORDER.map((s) => ({ status: s, n: buckets[s] })).filter(
    (seg) => seg.n > 0,
  );
  const active = buckets.active;
  return (
    <div className="flex w-full flex-col gap-1.5">
      <div className="flex h-2.5 w-full overflow-hidden rounded-sm bg-raised">
        {segments.map((seg) => (
          <div
            key={seg.status}
            style={{
              width: `${(seg.n / total) * 100}%`,
              background: `var(--status-${seg.status})`,
            }}
            title={`${seg.status}: ${seg.n}`}
          />
        ))}
      </div>
      <div className="flex flex-wrap items-center gap-x-3 gap-y-0.5 font-mono text-[11px]">
        <span className="text-text-primary">
          <span className="text-emerald-700 dark:text-emerald-400">{active}</span>
          <span className="text-text-tertiary"> / {total} active</span>
        </span>
        {segments
          .filter((s) => s.status !== "active")
          .map((s) => (
            <span key={s.status} className="text-text-secondary">
              <span
                className="mr-1 inline-block h-1.5 w-1.5 rounded-full align-middle"
                style={{ background: `var(--status-${s.status})` }}
                aria-hidden
              />
              {s.status} {s.n}
            </span>
          ))}
      </div>
    </div>
  );
}

// ─── Widget 3: MUST / SHOULD / MAY prefix mix ────────────────────────────

interface PrefixMixProps {
  buckets: { MUST: number; SHOULD: number; MAY: number; none: number };
}

function PrefixMix({ buckets }: PrefixMixProps) {
  const { MUST, SHOULD, MAY, none } = buckets;
  const totalAnnotated = MUST + SHOULD + MAY;
  if (totalAnnotated === 0 && none === 0) {
    return <span className="font-mono text-[11px] italic text-text-tertiary">no rules</span>;
  }
  return (
    <div className="flex w-full flex-wrap items-baseline gap-x-2 gap-y-1 font-mono text-xs">
      <PrefixChip label="MUST" n={MUST} tone="accent" />
      <PrefixChip label="SHOULD" n={SHOULD} tone="muted" />
      <PrefixChip label="MAY" n={MAY} tone="ghost" />
      {none > 0 && (
        <span
          className="text-[10px] text-text-tertiary"
          title="rules without a normative prefix"
        >
          (· {none})
        </span>
      )}
    </div>
  );
}

function PrefixChip({
  label,
  n,
  tone,
}: {
  label: string;
  n: number;
  tone: "accent" | "muted" | "ghost";
}) {
  const cls =
    tone === "accent"
      ? "text-accent"
      : tone === "muted"
        ? "text-text-primary"
        : "text-text-secondary";
  return (
    <span className={cn("inline-flex items-baseline gap-1", n === 0 && "opacity-40")}>
      <span className={cn("font-semibold", cls)}>{label}</span>
      <span className="tabular-nums text-text-tertiary">·</span>
      <span className="tabular-nums">{n}</span>
    </span>
  );
}

// ─── Widget 4: Impact triple ──────────────────────────────────────────────

interface ImpactTripleProps {
  depsOut: number;
  dependedOnBy: number;
  extendedBy: number;
  citedBy: number;
}

function ImpactTriple({ depsOut, dependedOnBy, extendedBy, citedBy }: ImpactTripleProps) {
  const allZero = depsOut === 0 && dependedOnBy === 0 && extendedBy === 0 && citedBy === 0;
  if (allZero) {
    return (
      <span className="font-mono text-[11px] italic text-text-tertiary">
        no inbound — safe to mutate
      </span>
    );
  }
  return (
    <div className="flex w-full flex-wrap items-baseline gap-x-3 gap-y-1 font-mono text-xs">
      <ImpactCell
        glyph="↘"
        n={depsOut}
        label="deps"
        color="var(--edge-depends-on)"
        title="outbound DependsOn — specs this depends on"
      />
      <ImpactCell
        glyph="↗"
        n={dependedOnBy}
        label="dep'ed"
        color="var(--edge-depends-on)"
        title="inbound DependsOn — specs that depend on this"
        bold={dependedOnBy >= 5}
      />
      <ImpactCell
        glyph="⇡"
        n={extendedBy}
        label="ext"
        color="var(--edge-extends)"
        title="inbound Extends — child specs"
      />
      <ImpactCell
        glyph="❝"
        n={citedBy}
        label="cited"
        color="var(--edge-cites)"
        title="distinct specs that cite a rule of this spec"
      />
    </div>
  );
}

function ImpactCell({
  glyph,
  n,
  label,
  color,
  title,
  bold,
}: {
  glyph: string;
  n: number;
  label: string;
  color: string;
  title: string;
  bold?: boolean;
}) {
  return (
    <span
      title={title}
      className={cn("inline-flex items-baseline gap-1", n === 0 && "opacity-40")}
    >
      <span aria-hidden style={{ color }}>
        {glyph}
      </span>
      <span className={cn("tabular-nums", bold && "font-bold text-text-primary")}>{n}</span>
      <span className="text-[10px] uppercase tracking-wider text-text-tertiary">{label}</span>
    </span>
  );
}

// ─── Widget 5: Code footprint ─────────────────────────────────────────────

interface FootprintProps {
  componentCount: number;
  domainCount: number;
  components: ReadonlyArray<{ id: string; name: string; domain: string }>;
}

function Footprint({ componentCount, domainCount, components }: FootprintProps) {
  if (componentCount === 0) {
    return (
      <span className="font-mono text-[11px] italic text-text-tertiary">
        unattached — no L6 components
      </span>
    );
  }
  const sample = components.slice(0, 3).map((c) => `${c.domain}.${c.name}`).join(", ");
  return (
    <div className="flex w-full flex-col gap-1">
      <div className="flex items-baseline gap-3 font-mono text-xs text-text-primary">
        <span className="tabular-nums">
          <span className="text-base font-medium">{componentCount}</span>
          <span className="ml-1 text-[10px] uppercase tracking-wider text-text-tertiary">cmp</span>
        </span>
        <span className="tabular-nums">
          <span className="text-base font-medium">{domainCount}</span>
          <span className="ml-1 text-[10px] uppercase tracking-wider text-text-tertiary">dom</span>
        </span>
      </div>
      <div className="truncate font-mono text-[10px] text-text-tertiary" title={sample}>
        {sample}
        {components.length > 3 && ` +${components.length - 3}`}
      </div>
    </div>
  );
}

// ─── Widget 6: Exports (defines + invariants) ─────────────────────────────

interface ExportsProps {
  defines: ReadonlyArray<string>;
  invariants: ReadonlyArray<string>;
}

function Exports({ defines, invariants }: ExportsProps) {
  if (defines.length === 0 && invariants.length === 0) {
    return (
      <span className="font-mono text-[11px] italic text-text-tertiary">
        no exports or invariants
      </span>
    );
  }
  return (
    <div className="flex w-full flex-col gap-1">
      <div className="flex items-baseline gap-3 font-mono text-xs">
        <span className="tabular-nums">
          <span className="text-base font-medium text-text-primary">{defines.length}</span>
          <span className="ml-1 text-[10px] uppercase tracking-wider text-text-tertiary">defines</span>
        </span>
        <span className="tabular-nums">
          <span className="text-base font-medium text-text-primary">{invariants.length}</span>
          <span className="ml-1 text-[10px] uppercase tracking-wider text-text-tertiary">inv</span>
        </span>
      </div>
      <div
        className="truncate font-mono text-[10px] text-text-tertiary"
        title={[...defines, ...invariants.map((k) => `inv:${k}`)].join(", ")}
      >
        {defines.slice(0, 3).join(", ")}
        {defines.length > 3 && ` +${defines.length - 3}`}
      </div>
    </div>
  );
}

// ─── Widget 7: Anchors — target file:method chip rack ────────────────────

interface AnchorsProps {
  targets: ReadonlyArray<{ filePath: string; method: string | null; symbol: string }>;
  totalTargets: number;
}

const MAX_ANCHOR_CHIPS = 8;

function Anchors({ targets, totalTargets }: AnchorsProps) {
  if (totalTargets === 0) {
    return (
      <span className="font-mono text-[11px] italic text-text-tertiary">
        no targets — design-only spec
      </span>
    );
  }
  const shown = targets.slice(0, MAX_ANCHOR_CHIPS);
  const overflow = Math.max(0, totalTargets - shown.length);
  return (
    <div className="flex w-full flex-wrap items-start gap-1.5">
      {shown.map((t, i) => (
        <a
          key={`${t.filePath}|${t.method ?? ""}|${i}`}
          href={`editor://${t.filePath}`}
          className="group inline-flex max-w-full items-baseline gap-1 rounded border border-border bg-raised/40 px-1.5 py-0.5 font-mono text-[11px] text-text-primary hover:border-border-strong hover:bg-raised"
          title={`${t.filePath}${t.method ? `:${t.method}` : ""} — ${t.symbol}`}
        >
          <span
            className="inline-block h-1.5 w-1.5 shrink-0 rounded-full"
            style={{ background: "var(--edge-targets)" }}
            aria-hidden
          />
          <span className="truncate">{shortPath(t.filePath)}</span>
          {t.method && (
            <span className="shrink-0 text-text-tertiary">:{t.method}</span>
          )}
        </a>
      ))}
      {overflow > 0 && (
        <span className="inline-flex items-baseline rounded border border-border bg-surface px-1.5 py-0.5 font-mono text-[11px] text-text-secondary">
          +{overflow}
        </span>
      )}
    </div>
  );
}

function shortPath(p: string): string {
  // Keep the last 2 path segments so the filename is always visible.
  const parts = p.split("/");
  if (parts.length <= 2) return p;
  return `…/${parts.slice(-2).join("/")}`;
}

// ─── Mocks ────────────────────────────────────────────────────────────────
// These require grammar amendments before they can be real. They render
// with a "mock" badge + dashed border so users understand the data is
// not authoritative yet.

function MockOwner({ specId }: { specId: string }) {
  // Deterministic placeholder seeded by spec id — the same spec always
  // shows the same "owner" so screenshots are stable.
  const owners = ["@alex", "@priya", "@morgan", "@dani", "@unassigned"];
  const idx = Array.from(specId).reduce((acc, c) => acc + c.charCodeAt(0), 0) % owners.length;
  return (
    <div className="flex items-baseline gap-2 font-mono text-xs">
      <span className="inline-flex h-5 w-5 items-center justify-center rounded-full bg-raised text-[10px] uppercase text-text-secondary">
        {owners[idx].slice(1, 3)}
      </span>
      <span className="text-text-primary">{owners[idx]}</span>
    </div>
  );
}

function MockLastTouched() {
  return (
    <div className="font-mono text-xs">
      <span className="text-text-primary">3d ago</span>
      <span className="ml-1 text-text-tertiary">·</span>
      <span className="ml-1 text-text-tertiary">2 commits this week</span>
    </div>
  );
}

function MockLint() {
  return (
    <div className="flex items-baseline gap-2 font-mono text-xs">
      <span
        className="inline-block h-2 w-2 rounded-full"
        style={{ background: "var(--status-active)" }}
        aria-hidden
      />
      <span className="text-text-primary">clean</span>
      <span className="text-text-tertiary">· 0 warn · 0 err</span>
    </div>
  );
}

