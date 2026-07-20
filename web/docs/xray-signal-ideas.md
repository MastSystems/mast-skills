# X-Ray Signal Ideas — making the graph diagnostic, not decorative

Two parallel Opus subagents brainstormed how the X-Ray view could surface
signals an EM, PM, or IC would actually care about — beyond the current
"pretty graph" baseline (cool→warm direction, bundling silhouette,
domain halos, click-to-focus). Inputs were the full corpus shape per
[xray-graph-topology.md](xray-graph-topology.md), the GraphQL projection
already on the wire (`specs`, `xrayEdges`, `components`, `Spec.blockedBy`,
`Spec.pendingRules`, `Rule.citedBy`, status fields), and the visual
primitives already shipped in `XRaySvgCanvas.tsx`.

The thesis both agents converge on: **stop treating the canvas as a
portrait, start using it as a compliance + readiness dashboard.**

## Topology signals — structural correctness

Derived purely from the static graph, no lifecycle metadata.

| # | Signal | Persona | SNR | Cost |
|---|--------|---------|-----|------|
| 1 | **Cycle detection** on `DependsOn` + `Extends` (Tarjan SCC); warning hue + red ring on participating nodes | IC, EM | HIGH | S |
| 2 | **Cross-layer bleed** — L7 spec → L6 component without `attaches`, or L6 → L6 across domains via non-`Connects`; dashed-red outline on offender, striped pattern on bleeding edge | IC, architect | HIGH | S |
| 3 | **Domain inertia** — for each node, `outside_ratio = neighbors_in_other_domains / total_neighbors`; desaturate node hue proportionally so misclassified specs visibly wash out | EM, architect | HIGH | S |
| 4 | **Articulation points** in the giant component, filtered to non-hub cut vertices (degree < p75) — finds the unexpected bridges | EM, PM | MED | M |
| 5 | **Hub fan-out diversity** — Shannon entropy over neighbor domains; segmented arc-ring on top-decile hubs reads as a tiny pie chart of where the hub spreads | architect | MED | S |
| 6 | **Edge-kind skew** per node — `Targets`+`References` (ambient consumption) vs `DependsOn`+`Extends` (structural commitment); glyph on extremes (sink vs ambient consumer) | IC | MED | S |
| 7 | **PageRank as node-glow** — surface the existing `pagerank.ts` as outer glow intensity | mixed | LOW–MED | S |
| 8 | Co-citation clustering (Jaccard on `Cites` outsets) — too sparse for this corpus (57 `Cites` across 64 specs); revisit at ~200 | IC | LOW | M |

Topology agent's ship-first: **cycles, cross-layer bleed, domain
inertia.** All three map to normative project specs (`build-topology`,
`lang-march`) and are deterministic — no judgment calls.

Worth noting: **convergent fan-in on `Targets`/`References`** was
considered separately but folded into #7, because with `Targets +
References = 69%` of edges, raw fan-in mostly rediscovers PageRank.

## Lifecycle signals — governance & readiness

Derived from spec status, blocked-by chains, pending rule transitions,
citation pinning, and component attachment.

| # | Signal | Persona | Data ready? | Cost | Priority |
|---|--------|---------|-------------|------|----------|
| 1 | **Blocked-by halo** — red dashed ring + count badge on Active/New specs with non-empty `Spec.blockedBy` | EM, PM | yes | S | HIGH |
| 2 | **Status-coherence edges** — Active → New/Draft = amber; Active → Retired via `Extends` = red. Concrete sniff target: `rust-rewrite` (Retired) is still a hub deg 257; any active dependant lights up | IC, EM | yes | S | HIGH |
| 3 | **Pending-work pulse** — secondary slower-period pulse, opacity ∝ `Spec.pendingRules.length / maxPending` — at-a-glance "where is work happening this week" | IC | yes | S | HIGH |
| 4 | **Change-amplifier glow** — outer radial gradient ∝ aggregated `Rule.citedBy` count per spec. `lint-per-file` would be the brightest object on the map; that's exactly the signal PMs need when scoping a refactor | PM, IC | yes | S | MED |
| 5 | **Citation-pin drift** — `Cites` edge rendered orange-dashed when `mast.lock` pin hash ≠ current `Rule` body hash; the only way to see "this citation looks healthy but its target has been amended out from under it" | IC | needs new plumbing | M | MED |
| 6 | **Coverage-gap components** — hollow stroke + "?" glyph on components with `attachedSpecs.length === 0`. The `bench` domain has 2 components and 0 attached specs — that whole region would light up | EM, architect | yes | S | MED |
| 7 | **PR-ready composite tag** — 6×6 px corner chip on every spec: green if `blockedBy=[] && pendingRules=[] && status==active`, amber if pending-only, red if blocked. The headline signal — the one screenshot a PM would actually paste into Slack | EM, PM | yes | S | HIGH |
| 8 | Stale-draft fade — only `core` and `env` are draft; population too small for meaningful ROI | EM | partial | M | LOW |

Lifecycle agent's ship-first: **blocked-by halo, PR-ready tag,
status-coherence edges.** The first two share one read (`blockedBy` +
`pendingRules`) and together answer the single question every non-IC
asks of the graph: *"what's ready?"*

## Explicit no-gos

Both agents pushed back on signals that would look good in a slide but
don't fit this codebase:

- **Burst detection** (clusters of new-status specs in a time window) —
  no time-series in the corpus; would need git-log mining.
- **CODEOWNERS / author overlay** — `.mspec` files don't have stable
  authorship beyond `git blame` of the last edit. Noisy.
- **Inspector-certification gaps** — `inspector-certification.mspec` is
  itself still `new`. Until the inspector runs in CI, "uncertified"
  means everything. Premature.
- **Orphan detection** — at p25 degree=3 with only 4 isolated nodes,
  orphans are already obvious; the visual treatment adds nothing.
- **Path-to-root depth** — noisy when 41% of edges already cross
  domains. Doesn't carry a clean interpretation here.

## Synthesis — a ship plan

The two reports layer rather than overlap. Topology answers *"is the
architecture sound?"*; lifecycle answers *"is the work shippable?"*

A pragmatic first PR picking from both, ranked by value-per-line:

1. **PR-ready composite tag** (lifecycle #7) — biggest immediate value,
   one corner chip says everything a PM screenshots.
2. **Status-coherence edges** (lifecycle #2) — converts the prettiest
   part of the graph (the edges) from decoration into diagnostic. Trivial
   on top of #1: same data on the wire.
3. **Cycle detection** (topology #1) — binary, zero-noise, surfaces
   actual correctness bugs in `DependsOn` / `Extends`.

Follow-up PRs in priority order:

4. **Blocked-by halo** (lifecycle #1) — pairs naturally with #1 (same
   query).
5. **Cross-layer bleed** (topology #2) — annotates the existing domain
   halos with violations.
6. **Domain inertia** (topology #3) — desaturates miscategorized nodes;
   surfaces architecture-vs-actual divergence.

Everything else is enrichment. The six above turn the X-Ray from a
showpiece into a tool an EM would actually open during a planning
review.

## Provenance

Generated 2026-05-22 by two `general-purpose` Opus subagents dispatched
in parallel. Each got ~800 words, read-only access, and a brief that
explicitly excluded the other's lane (topology vs lifecycle) to keep
recommendations from overlapping. Outputs were then ranked and merged
into the ship plan above.
