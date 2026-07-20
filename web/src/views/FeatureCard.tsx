import { useEffect, useMemo, useState } from "react";
import { Link, useParams, useRouter } from "@tanstack/react-router";
import { useSpecNeighborhood } from "@/services/feature";
import { StatusChip } from "@/components/StatusChip";
import { SpecHeroGraph } from "@/components/spec/SpecHeroGraph";
import { BlockedByCallout } from "@/components/spec/BlockedByCallout";
import { NeighborhoodPanel } from "@/components/spec/NeighborhoodPanel";
import type { EdgeKind, RuleSummary } from "@/domain";
import { cn } from "@/lib/cn";

function parseRuleHash(): number | null {
  const hash = window.location.hash;
  const match = hash.match(/^#R(\d+)$/i);
  return match ? parseInt(match[1], 10) : null;
}

export function FeatureCard() {
  const { specId } = useParams({ from: "/spec/$specId" });
  const router = useRouter();
  const { data, error, isLoading } = useSpecNeighborhood(specId);
  const [highlightKind, setHighlightKind] = useState<EdgeKind | null>(null);
  const [rulesExpanded, setRulesExpanded] = useState(false);
  const [graphExpanded, setGraphExpanded] = useState(false);
  const [sourceExpanded, setSourceExpanded] = useState(false);
  const [highlightedRule, setHighlightedRule] = useState<number | null>(null);

  // Auto-expand rules and scroll to rule if hash is present
  useEffect(() => {
    const rule = parseRuleHash();
    if (rule !== null) {
      setRulesExpanded(true);
      setHighlightedRule(rule);
      setTimeout(() => {
        document.getElementById(`R${rule}`)?.scrollIntoView({ behavior: "smooth", block: "center" });
      }, 150);
    }
  }, []);

  useEffect(() => {
    if (highlightedRule !== null) {
      const timer = setTimeout(() => setHighlightedRule(null), 3000);
      return () => clearTimeout(timer);
    }
  }, [highlightedRule]);

  const goBack = () => {
    if (router.history.length > 1) router.history.back();
    else router.navigate({ to: "/" });
  };

  const spec = data?.spec ?? null;

  const readiness = useMemo(() => {
    if (!data || !spec) return null;
    const blockerCount = data.blockedBy.length;
    const pending = data.rules.filter((r) => r.status !== "active" && r.status !== "amended" && r.status !== "retired").length;
    if (blockerCount > 0) return { label: `Blocked by ${blockerCount} spec${blockerCount > 1 ? "s" : ""}`, color: "var(--status-new)", kind: "blocked" as const };
    if (pending > 0) return { label: `${pending} pending rule${pending > 1 ? "s" : ""}`, color: "var(--status-queued)", kind: "pending" as const };
    return { label: "Ready", color: "var(--status-active)", kind: "ready" as const };
  }, [data, spec]);

  const extendsChain = useMemo(() => {
    if (!data) return [];
    return data.outboundOf("Extends").map((n) => n.id);
  }, [data]);

  const attachedComponents = useMemo(() => {
    if (!data) return [];
    return data.attachedComponents;
  }, [data]);

  const ruleStatusBuckets = useMemo(() => {
    if (!data) return { active: 0, amended: 0, total: 0 };
    const buckets = data.ruleStatusBuckets();
    return { active: buckets.active ?? 0, amended: buckets.amended ?? 0, total: data.rules.length };
  }, [data]);

  return (
    <div className="flex h-full flex-col">
      {/* Hero header */}
      <div className="shrink-0 border-b border-border bg-surface px-8 py-6">
        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={goBack}
            className="mr-2 font-mono text-xs text-text-secondary hover:text-text-primary"
          >
            &larr;
          </button>
          {spec && <StatusChip status={spec.status} />}
          {readiness && (
            <span
              className="rounded-full px-2.5 py-0.5 font-mono text-[11px] font-medium"
              style={{
                backgroundColor: readiness.color,
                color: "white",
              }}
            >
              {readiness.label}
            </span>
          )}
          {spec?.archetype && (
            <span className="rounded border border-border bg-raised px-1.5 py-px font-mono text-[10px] uppercase tracking-wide text-text-secondary">
              {spec.archetype}
            </span>
          )}
          <span className="ml-auto font-mono text-xs text-text-tertiary">
            v{spec?.version ?? "—"}
          </span>
        </div>
        <h1 className="mt-3 font-mono text-2xl font-bold tracking-tight text-text-primary">
          {specId}
        </h1>
        {spec?.title && (
          <p className="mt-1 text-base text-text-secondary">{spec.title}</p>
        )}
        <div className="mt-3 flex flex-wrap items-center gap-3 text-xs">
          {spec?.filePath && (
            <span className="font-mono text-text-tertiary">{spec.filePath}</span>
          )}
          {extendsChain.length > 0 && (
            <span className="flex items-center gap-1">
              <span className="font-mono text-text-tertiary">extends</span>
              {extendsChain.map((pid) => (
                <Link
                  key={pid}
                  to="/spec/$specId"
                  params={{ specId: pid }}
                  className="rounded bg-accent-soft px-1.5 py-px font-mono text-[11px] text-accent hover:underline"
                >
                  {pid}
                </Link>
              ))}
            </span>
          )}
        </div>
      </div>

      {/* Loading / error */}
      {isLoading && (
        <div className="flex-1 p-8"><p className="text-text-secondary">loading...</p></div>
      )}
      {error && (
        <div className="flex-1 p-8">
          <p className="text-text-secondary">failed to load</p>
          <p className="font-mono text-xs text-text-tertiary">{error.message}</p>
        </div>
      )}
      {!isLoading && !error && !data && (
        <div className="flex-1 p-8">
          <p className="text-text-secondary">
            no spec found: <code className="font-mono">{specId}</code>
          </p>
        </div>
      )}

      {data && spec && (
        <div className="flex-1 overflow-auto">
          <div className="mx-auto max-w-4xl space-y-6 px-8 py-6">

            {/* Signal cards row */}
            <div className="grid gap-4 sm:grid-cols-3">
              <SignalCard
                label="Rules"
                value={ruleStatusBuckets.total}
                detail={ruleStatusBuckets.total > 0
                  ? `${Math.round(((ruleStatusBuckets.active + ruleStatusBuckets.amended) / ruleStatusBuckets.total) * 100)}% done`
                  : undefined
                }
              >
                {ruleStatusBuckets.total > 0 && (
                  <RuleProgressMini
                    active={ruleStatusBuckets.active + ruleStatusBuckets.amended}
                    total={ruleStatusBuckets.total}
                  />
                )}
              </SignalCard>
              <SignalCard
                label="Inbound"
                value={data.dependentCount()}
                detail={`${data.distinctCiters()} citers`}
              />
              <SignalCard
                label="Components"
                value={attachedComponents.length}
                detail={attachedComponents.length > 0
                  ? [...new Set(attachedComponents.map((c) => c.domain))].join(", ")
                  : undefined
                }
              />
            </div>

            {/* Blocked-by callout */}
            {data.blockedBy.length > 0 && (
              <BlockedByCallout
                blockedBy={data.blockedBy}
                selfIsActive={spec.status === "active"}
              />
            )}

            {/* Components section */}
            {attachedComponents.length > 0 && (
              <div className="rounded-lg border border-border bg-surface">
                <div className="border-b border-border px-4 py-2.5">
                  <h3 className="font-mono text-xs uppercase tracking-wide text-text-secondary">
                    attached components
                  </h3>
                </div>
                <div className="flex flex-wrap gap-2 p-4">
                  {attachedComponents.map((c) => (
                    <span
                      key={c.id}
                      className="inline-flex items-center gap-1.5 rounded-md border border-border bg-raised px-2.5 py-1 font-mono text-xs"
                    >
                      <span
                        className="inline-block h-2 w-2 rounded-full"
                        style={{ backgroundColor: "var(--layer-l6-fill)" }}
                      />
                      <span className="text-text-primary">{c.name}</span>
                      <span className="text-text-tertiary">{c.domain}</span>
                    </span>
                  ))}
                </div>
              </div>
            )}

            {/* Expandable: Rules */}
            <ExpandableSection
              title="Rules"
              count={data.rules.length}
              expanded={rulesExpanded}
              onToggle={() => setRulesExpanded(!rulesExpanded)}
            >
              <RulesContent
                rules={data.rules}
                highlightedRule={highlightedRule}
              />
            </ExpandableSection>

            {/* Expandable: Relationships */}
            <ExpandableSection
              title="Relationships"
              count={data.neighbors.length}
              expanded={graphExpanded}
              onToggle={() => setGraphExpanded(!graphExpanded)}
            >
              <div className="space-y-4 p-4">
                <SpecHeroGraph
                  heroId={spec.id}
                  heroTitle={spec.title}
                  heroStatus={spec.status}
                  neighbors={data.neighbors}
                  highlightKind={highlightKind}
                />
                <NeighborhoodPanel
                  neighbors={data.neighbors}
                  selectedKind={highlightKind}
                  onSelect={setHighlightKind}
                />
              </div>
            </ExpandableSection>

            {/* Expandable: Source */}
            <ExpandableSection
              title="Source"
              expanded={sourceExpanded}
              onToggle={() => setSourceExpanded(!sourceExpanded)}
            >
              <pre className="whitespace-pre p-4 font-mono text-xs leading-relaxed text-text-primary">
                {spec.formatted}
              </pre>
            </ExpandableSection>

          </div>
        </div>
      )}
    </div>
  );
}

// ── Reusable components ──────────────────────────────────────────────────

function SignalCard({
  label,
  value,
  detail,
  children,
}: {
  label: string;
  value: number;
  detail?: string;
  children?: React.ReactNode;
}) {
  return (
    <div className="rounded-lg border border-border bg-surface p-4">
      <div className="font-mono text-[10px] uppercase tracking-widest text-text-tertiary">
        {label}
      </div>
      <div className="mt-1 flex items-baseline gap-2">
        <span className="text-2xl font-bold tabular-nums text-text-primary">{value}</span>
        {detail && (
          <span className="font-mono text-xs text-text-secondary">{detail}</span>
        )}
      </div>
      {children && <div className="mt-2">{children}</div>}
    </div>
  );
}

function RuleProgressMini({ active, total }: { active: number; total: number }) {
  const pct = total > 0 ? (active / total) * 100 : 0;
  return (
    <div className="flex h-1.5 overflow-hidden rounded-full bg-bg-raised">
      <div
        className="h-full rounded-full"
        style={{ width: `${pct}%`, backgroundColor: "var(--status-active)" }}
      />
    </div>
  );
}

function ExpandableSection({
  title,
  count,
  expanded,
  onToggle,
  children,
}: {
  title: string;
  count?: number;
  expanded: boolean;
  onToggle: () => void;
  children: React.ReactNode;
}) {
  return (
    <div className="rounded-lg border border-border bg-surface">
      <button
        type="button"
        onClick={onToggle}
        className="flex w-full items-center gap-2 px-4 py-3 text-left transition-colors hover:bg-raised"
      >
        <span className="text-text-secondary">{expanded ? "▾" : "▸"}</span>
        <span className="font-mono text-xs uppercase tracking-wide text-text-secondary">
          {title}
        </span>
        {count !== undefined && count > 0 && (
          <span className="font-mono text-xs text-text-tertiary">{count}</span>
        )}
      </button>
      {expanded && (
        <div className="border-t border-border">
          {children}
        </div>
      )}
    </div>
  );
}

const PREFIX_STYLES: Record<string, string> = {
  MUST: "text-accent font-semibold",
  "MUST NOT": "text-accent font-semibold",
  SHOULD: "text-text-primary",
  "SHOULD NOT": "text-text-primary",
  MAY: "text-text-secondary",
};

function RulesContent({
  rules,
  highlightedRule,
}: {
  rules: ReadonlyArray<RuleSummary>;
  highlightedRule: number | null;
}) {
  if (rules.length === 0) {
    return (
      <div className="p-8 text-center">
        <p className="font-mono text-sm italic text-text-tertiary">no rules</p>
      </div>
    );
  }

  return (
    <div className="divide-y divide-border">
      {rules.map((rule) => (
        <div
          key={rule.ruleId}
          id={`R${rule.ruleId}`}
          className={cn(
            "group flex items-center gap-3 px-4 py-2.5 transition-colors",
            highlightedRule === rule.ruleId && "bg-accent-soft ring-2 ring-inset ring-accent-ring",
          )}
        >
          <span
            className="flex h-6 w-11 shrink-0 items-center justify-center rounded font-mono text-[11px] font-medium"
            style={{ background: `var(--status-${rule.status})`, color: "white" }}
          >
            R{rule.ruleId}
          </span>
          <StatusChip status={rule.status} />
          {rule.prefix && (
            <span className={cn("font-mono text-xs", PREFIX_STYLES[rule.prefix] ?? "text-text-secondary")}>
              {rule.prefix}
            </span>
          )}
          <a
            href={`#R${rule.ruleId}`}
            className="ml-auto font-mono text-[11px] text-text-tertiary opacity-0 transition-opacity group-hover:opacity-100"
          >
            #R{rule.ruleId}
          </a>
        </div>
      ))}
    </div>
  );
}
