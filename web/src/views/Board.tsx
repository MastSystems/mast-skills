import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Link } from "@tanstack/react-router";
import { useBoardSpecs } from "@/services/board";
import { BoardSpec, STATUSES, type RuleBreakdown, type Status } from "@/domain";
import { StatusChip } from "@/components/StatusChip";
import { cn } from "@/lib/cn";

type SortKey = "id" | "title" | "status" | "rulesPending" | "inboundCount" | "attachedComponentCount" | "filePath";
type SortDir = "asc" | "desc";
type GroupKey = "none" | "status" | "domain";

const COLUMNS: { key: SortKey; label: string; align: "left" | "right"; width?: string }[] = [
  { key: "id", label: "id", align: "left", width: "224px" },
  { key: "title", label: "title", align: "left" },
  { key: "status", label: "status", align: "left", width: "96px" },
  { key: "rulesPending", label: "rules", align: "left", width: "160px" },
  { key: "inboundCount", label: "inbound", align: "right", width: "80px" },
  { key: "attachedComponentCount", label: "components", align: "right", width: "80px" },
  { key: "filePath", label: "path", align: "left", width: "280px" },
];

function parseSearchParams(): {
  statuses: Set<Status>;
  sortKey: SortKey;
  sortDir: SortDir;
  groupBy: GroupKey;
  search: string;
} {
  const params = new URLSearchParams(window.location.search);
  const statusStr = params.get("status");
  const statuses = new Set<Status>();
  if (statusStr) {
    for (const s of statusStr.split(",")) {
      const parsed = s.trim().toLowerCase();
      if (STATUSES.includes(parsed as Status)) statuses.add(parsed as Status);
    }
  }

  const sortParam = params.get("sort");
  let sortKey: SortKey = "id";
  let sortDir: SortDir = "asc";
  if (sortParam) {
    const [k, d] = sortParam.split(":");
    if (COLUMNS.some((c) => c.key === k)) sortKey = k as SortKey;
    if (d === "desc") sortDir = "desc";
  }

  const groupParam = params.get("group");
  let groupBy: GroupKey = "none";
  if (groupParam === "status" || groupParam === "domain") groupBy = groupParam;

  const search = params.get("q") ?? "";

  return { statuses, sortKey, sortDir, groupBy, search };
}

function buildSearchString(state: {
  statuses: Set<Status>;
  sortKey: SortKey;
  sortDir: SortDir;
  groupBy: GroupKey;
  search: string;
}): string {
  const params = new URLSearchParams();
  if (state.statuses.size > 0) {
    params.set("status", [...state.statuses].join(","));
  }
  if (state.sortKey !== "id" || state.sortDir !== "asc") {
    params.set("sort", `${state.sortKey}:${state.sortDir}`);
  }
  if (state.groupBy !== "none") {
    params.set("group", state.groupBy);
  }
  if (state.search) {
    params.set("q", state.search);
  }
  const str = params.toString();
  return str ? `?${str}` : "";
}

function compare(a: BoardSpec, b: BoardSpec, key: SortKey, dir: SortDir): number {
  const av = a[key as keyof BoardSpec];
  const bv = b[key as keyof BoardSpec];
  const cmp =
    typeof av === "number" && typeof bv === "number"
      ? av - bv
      : String(av ?? "").localeCompare(String(bv ?? ""));
  return dir === "asc" ? cmp : -cmp;
}

function toCsv(rows: ReadonlyArray<BoardSpec>): string {
  const header = ["id", "title", "status", "ruleCount", "rulesActive", "rulesPending", "rulesRetired", "inboundCount", "attachedComponentCount", "filePath", "domain"];
  const escape = (v: unknown): string => {
    const s = String(v ?? "");
    return /[",\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
  };
  const lines = rows.map((r) =>
    [r.id, r.title, r.status, r.rules.total, r.rules.active, r.rules.pending, r.rules.retired, r.inboundCount, r.attachedComponentCount, r.filePath, r.domain].map(escape).join(","),
  );
  return [header.join(","), ...lines].join("\n");
}

function downloadBlob(content: string, mime: string, filename: string): void {
  const blob = new Blob([content], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  URL.revokeObjectURL(url);
}

function leftTruncatePath(p: string, maxLen = 40): string {
  if (p.length <= maxLen) return p;
  return "…" + p.slice(-(maxLen - 1));
}

export function Board() {
  const { data: rows = [], error, isLoading } = useBoardSpecs();

  const initial = useMemo(() => parseSearchParams(), []);
  const [activeStatuses, setActiveStatuses] = useState<Set<Status>>(initial.statuses);
  const [sortKey, setSortKey] = useState<SortKey>(initial.sortKey);
  const [sortDir, setSortDir] = useState<SortDir>(initial.sortDir);
  const [groupBy, setGroupBy] = useState<GroupKey>(initial.groupBy);
  const [searchInput, setSearchInput] = useState(initial.search);
  const [searchQuery, setSearchQuery] = useState(initial.search);
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set());
  const [copied, setCopied] = useState(false);

  const debounceRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const handleSearchChange = useCallback((value: string) => {
    setSearchInput(value);
    if (debounceRef.current) clearTimeout(debounceRef.current);
    debounceRef.current = setTimeout(() => {
      setSearchQuery(value);
    }, 250);
  }, []);

  useEffect(() => {
    const search = buildSearchString({
      statuses: activeStatuses,
      sortKey,
      sortDir,
      groupBy,
      search: searchQuery,
    });
    const currentSearch = window.location.search || "";
    if (search !== currentSearch) {
      window.history.replaceState(null, "", `/board${search}`);
    }
  }, [activeStatuses, sortKey, sortDir, groupBy, searchQuery]);

  const filtered = useMemo(() => {
    let f = rows;
    if (activeStatuses.size > 0) {
      f = f.filter((s) => activeStatuses.has(s.status));
    }
    if (searchQuery) {
      const q = searchQuery.toLowerCase();
      f = f.filter(
        (s) => s.id.toLowerCase().includes(q) || s.title.toLowerCase().includes(q),
      );
    }
    return [...f].sort((a, b) => compare(a, b, sortKey, sortDir));
  }, [rows, activeStatuses, searchQuery, sortKey, sortDir]);

  const statusCounts = useMemo(() => {
    const m = new Map<Status, number>();
    for (const s of rows) m.set(s.status, (m.get(s.status) ?? 0) + 1);
    return m;
  }, [rows]);

  const groups = useMemo(() => {
    if (groupBy === "none") return [{ key: "", rows: filtered }];
    const buckets = new Map<string, BoardSpec[]>();
    for (const s of filtered) {
      let groupValue: string;
      if (groupBy === "status") {
        groupValue = s.status;
      } else if (groupBy === "domain") {
        groupValue = s.domain ?? "(unattached)";
      } else {
        groupValue = "";
      }
      const arr = buckets.get(groupValue) ?? [];
      arr.push(s);
      buckets.set(groupValue, arr);
    }
    return [...buckets.entries()]
      .sort(([a], [b]) => a.localeCompare(b))
      .map(([key, rs]) => ({ key, rows: rs }));
  }, [filtered, groupBy]);

  function toggleStatus(s: Status) {
    setActiveStatuses((prev) => {
      const next = new Set(prev);
      if (next.has(s)) next.delete(s);
      else next.add(s);
      return next;
    });
  }

  function onSort(key: SortKey) {
    if (key === "filePath") return;
    if (sortKey === key) setSortDir(sortDir === "asc" ? "desc" : "asc");
    else {
      setSortKey(key);
      setSortDir("asc");
    }
  }

  function toggleGroup(key: string) {
    setCollapsed((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  }

  function copyViewUrl() {
    const url = window.location.href;
    navigator.clipboard.writeText(url).then(() => {
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    });
  }

  // Keyboard shortcut: / focuses search
  useEffect(() => {
    function handleKey(e: KeyboardEvent) {
      if (e.key === "/" && document.activeElement?.tagName !== "INPUT") {
        e.preventDefault();
        document.getElementById("board-search")?.focus();
      }
    }
    document.addEventListener("keydown", handleKey);
    return () => document.removeEventListener("keydown", handleKey);
  }, []);

  return (
    <div className="flex h-full flex-col gap-4 p-6">
      {/* Header */}
      <div className="flex items-baseline justify-between">
        <h1 className="text-2xl font-semibold">Status Board</h1>
        <span className="font-mono text-xs text-text-secondary">
          {filtered.length} of {rows.length}
        </span>
      </div>

      {/* Toolbar */}
      <div className="flex flex-wrap items-center gap-3">
        {/* Search */}
        <div className="relative">
          <input
            id="board-search"
            type="text"
            value={searchInput}
            onChange={(e) => handleSearchChange(e.target.value)}
            placeholder="search specs... (/)"
            className="w-52 rounded border border-border bg-surface px-2.5 py-1.5 font-mono text-xs text-text-primary placeholder:text-text-tertiary focus:border-accent focus:outline-none focus:ring-1 focus:ring-accent-ring"
          />
          {searchInput && (
            <button
              type="button"
              onClick={() => handleSearchChange("")}
              className="absolute right-2 top-1/2 -translate-y-1/2 text-text-tertiary hover:text-text-primary"
              aria-label="clear search"
            >
              <span className="text-xs">&times;</span>
            </button>
          )}
        </div>

        {/* Group-by selector */}
        <label className="flex items-center gap-1.5 text-xs text-text-secondary">
          group:
          <select
            value={groupBy}
            onChange={(e) => setGroupBy(e.target.value as GroupKey)}
            className="rounded border border-border bg-surface px-2 py-1 font-mono text-xs"
          >
            <option value="none">none</option>
            <option value="status">status</option>
            <option value="domain">domain</option>
          </select>
        </label>

        {/* Status filter chips */}
        <div className="flex flex-wrap items-center gap-1">
          {STATUSES.map((s) => {
            const active = activeStatuses.has(s);
            const count = statusCounts.get(s) ?? 0;
            return (
              <button
                key={s}
                type="button"
                onClick={() => toggleStatus(s)}
                className={cn(
                  "inline-flex items-center gap-1.5 rounded-md border px-2 py-1 text-xs font-mono transition-colors",
                  active
                    ? "border-accent bg-accent-soft text-text-primary"
                    : count === 0
                      ? "border-border text-text-tertiary opacity-50"
                      : "border-border text-text-secondary hover:border-border-strong hover:text-text-primary",
                )}
              >
                <StatusChip status={s} className="px-1" />
                <span>{count}</span>
              </button>
            );
          })}
        </div>

        {/* Right-aligned toolbar actions */}
        <div className="ml-auto flex items-center gap-2">
          <button
            type="button"
            onClick={copyViewUrl}
            className={cn(
              "inline-flex items-center gap-1 rounded border px-2 py-1 text-xs transition-colors",
              copied
                ? "border-emerald-500 bg-emerald-50 text-emerald-700"
                : "border-border bg-surface text-text-secondary hover:bg-raised hover:text-text-primary",
            )}
          >
            {copied ? "copied" : "copy view"}
          </button>
          <button
            type="button"
            onClick={() => downloadBlob(toCsv(filtered), "text/csv", "mast-board.csv")}
            className="rounded border border-border bg-surface px-2 py-1 text-xs hover:bg-raised"
          >
            CSV
          </button>
          <button
            type="button"
            onClick={() => downloadBlob(JSON.stringify(filtered, null, 2), "application/json", "mast-board.json")}
            className="rounded border border-border bg-surface px-2 py-1 text-xs hover:bg-raised"
          >
            JSON
          </button>
        </div>
      </div>

      {/* Table */}
      <div className="flex-1 overflow-auto rounded-lg border border-border bg-surface">
        <table className="w-full text-sm">
          <thead className="sticky top-0 bg-raised text-xs uppercase tracking-wide text-text-secondary">
            <tr>
              {COLUMNS.map((c) => {
                const sortable = c.key !== "filePath";
                return (
                  <th
                    key={c.key}
                    scope="col"
                    aria-sort={
                      sortKey === c.key ? (sortDir === "asc" ? "ascending" : "descending") : "none"
                    }
                    onClick={sortable ? () => onSort(c.key) : undefined}
                    style={c.width ? { width: c.width } : undefined}
                    className={cn(
                      "px-3 py-2",
                      sortable && "cursor-pointer select-none hover:text-text-primary",
                      c.align === "right" ? "text-right" : "text-left",
                    )}
                  >
                    <span className="inline-flex items-center gap-1">
                      {c.label}
                      {sortKey === c.key && (
                        <span className="text-accent">{sortDir === "asc" ? "↑" : "↓"}</span>
                      )}
                    </span>
                  </th>
                );
              })}
            </tr>
          </thead>
          <tbody>
            {isLoading && (
              <tr>
                <td colSpan={COLUMNS.length} className="px-3 py-6 text-center text-text-secondary">
                  loading...
                </td>
              </tr>
            )}
            {error && (
              <tr>
                <td colSpan={COLUMNS.length} className="px-3 py-6 text-center text-text-secondary">
                  {error.message}
                </td>
              </tr>
            )}
            {!isLoading && !error && rows.length === 0 && (
              <tr>
                <td colSpan={COLUMNS.length} className="px-3 py-6 text-center text-text-secondary">
                  no specs returned &mdash; is <code className="font-mono">mast serve</code> running?
                </td>
              </tr>
            )}
            {rows.length > 0 &&
              groups.map((g) => (
                <GroupSection
                  key={g.key || "__all"}
                  groupKey={g.key}
                  rows={g.rows}
                  showHeader={groupBy !== "none"}
                  collapsed={collapsed.has(g.key)}
                  onToggle={() => toggleGroup(g.key)}
                  colCount={COLUMNS.length}
                />
              ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

function GroupSection({
  groupKey,
  rows,
  showHeader,
  collapsed,
  onToggle,
  colCount,
}: {
  groupKey: string;
  rows: ReadonlyArray<BoardSpec>;
  showHeader: boolean;
  collapsed: boolean;
  onToggle: () => void;
  colCount: number;
}) {
  return (
    <>
      {showHeader && (
        <tr className="border-t border-border bg-sunken">
          <td colSpan={colCount} className="px-3 py-1.5">
            <button
              type="button"
              onClick={onToggle}
              className="inline-flex items-center gap-2 font-mono text-xs uppercase tracking-wide text-text-secondary hover:text-text-primary"
            >
              <span>{collapsed ? "▸" : "▾"}</span>
              <span>{groupKey}</span>
              <span className="text-text-tertiary">({rows.length})</span>
            </button>
          </td>
        </tr>
      )}
      {!collapsed &&
        rows.map((s) => (
          <tr key={s.id} className="group border-t border-border hover:bg-raised">
            <td className="px-3 py-1.5">
              <Link to="/spec/$specId" params={{ specId: s.id }} className="font-mono text-accent hover:underline">
                {s.id}
              </Link>
            </td>
            <td className="max-w-md truncate px-3 py-1.5" title={s.title}>
              {s.title}
            </td>
            <td className="px-3 py-1.5">
              <StatusChip status={s.status} />
            </td>
            <td className="px-3 py-1.5">
              <RuleProgressBar rules={s.rules} />
            </td>
            <td
              className={cn(
                "px-3 py-1.5 text-right font-mono",
                s.inboundCount === 0 ? "text-text-tertiary" : "",
              )}
            >
              {s.inboundCount}
            </td>
            <td
              className={cn(
                "px-3 py-1.5 text-right font-mono",
                s.attachedComponentCount === 0 ? "text-text-tertiary" : "",
              )}
            >
              {s.attachedComponentCount}
            </td>
            <td className="px-3 py-1.5">
              <span
                className="font-mono text-xs text-text-tertiary"
                title={s.filePath}
              >
                {leftTruncatePath(s.filePath)}
              </span>
            </td>
          </tr>
        ))}
    </>
  );
}

function RuleProgressBar({ rules }: { rules: RuleBreakdown }) {
  if (rules.total === 0) {
    return <span className="font-mono text-xs text-text-tertiary">&mdash;</span>;
  }

  const pctActive = (rules.active / rules.total) * 100;
  const pctRetired = (rules.retired / rules.total) * 100;
  const pctDone = pctActive + pctRetired;

  return (
    <div className="flex items-center gap-2">
      <div
        className="flex h-2 flex-1 overflow-hidden rounded-full bg-bg-raised"
        title={`${rules.active} active, ${rules.pending} pending, ${rules.retired} retired (${rules.total} total)`}
      >
        {rules.active > 0 && (
          <div
            className="h-full"
            style={{ width: `${pctActive}%`, backgroundColor: "var(--status-active)" }}
          />
        )}
        {rules.retired > 0 && (
          <div
            className="h-full"
            style={{ width: `${pctRetired}%`, backgroundColor: "var(--status-retired)" }}
          />
        )}
      </div>
      <span className="w-9 shrink-0 text-right font-mono text-[11px] tabular-nums text-text-secondary">
        {Math.round(pctDone)}%
      </span>
    </div>
  );
}
