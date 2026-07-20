# mast Web Frontend — Design Doc

> **Status:** draft v1 · intended to be normatively referenced from `specs/web-frontend.mspec` (v2) pending the v2.1 amendment
>
> This doc owns visual identity, information architecture, graph aesthetic, component anatomy, accessibility, and the four canonical user journeys. The spec owns functional contracts and invariants. Where the spec mandates *what* a view contains, this doc fixes *how it looks, moves, and feels*. When the two disagree, the spec wins for contract; this doc wins for presentation.

## Direction commitment

**Engineering reference — Linear-meets-IDE.** A monochrome zinc base, one electric-violet accent reserved for selection and focus, dense data layouts, monospace for every identifier the corpus surfaces. Three of four personas are engineers reading the SPA for minutes-to-an-hour stretches during the dev loop; visual restraint is a feature, not an aesthetic preference. Color is a semantic channel, not decoration — it is reserved for status, edge kind, and layer.

The alternative directions considered — "documentation-warm" (Stripe-docs-like) and "status dashboard" (Datadog-like) — fight the product. Documentation-warm suits artifacts to be read once; status dashboard fits one of four personas. Engineering reference wins because the surface area is dense tables and graph canvases where neutral chrome lets the semantic color (status, edge kind, layer) carry signal.

## Token naming convention

This doc uses CSS-variable names (`--token`) throughout. Tailwind class names (`bg-canvas`) and the `cn()`-friendly utility form derive from the same definitions. The token table in [Visual Identity](#visual-identity) is the source of truth; later sections refer to tokens by name only and never redefine them.

## Contents

1. [Visual Identity](#visual-identity)
2. [Information Architecture & Navigation](#information-architecture--navigation)
3. [Graph Visualization](#graph-visualization)
4. [Component Anatomy, States & Accessibility](#component-anatomy-states--accessibility)
5. [User Journeys](#user-journeys)
6. [Blueprint Mode (deferred to v3)](#blueprint-mode-deferred-to-v3)
7. [Open questions & follow-ups](#open-questions--follow-ups)
8. [Spec wiring](#spec-wiring)

---

## Visual Identity

### Color

#### Base neutrals

The neutral spine is Tailwind `zinc`, chosen over `slate` because its warmer cast reads less clinical over long sessions. Surfaces step in 50-point increments so a card on a card on a panel stays legible.

| Token | Light | Dark | Use |
|---|---|---|---|
| `--bg-canvas` | `zinc-50` `#fafafa` | `zinc-950` `#09090b` | Page background, xyflow canvas |
| `--bg-surface` | `white` `#ffffff` | `zinc-900` `#18181b` | Cards, panels, table rows |
| `--bg-raised` | `zinc-100` `#f4f4f5` | `zinc-800` `#27272a` | Popovers, command palette, hover rows |
| `--bg-sunken` | `zinc-100` `#f4f4f5` | `zinc-950` `#09090b` | Tab strips, sidebars |
| `--border-default` | `zinc-200` `#e4e4e7` | `zinc-800` `#27272a` | Card/panel borders, table dividers |
| `--border-strong` | `zinc-300` `#d4d4d8` | `zinc-700` `#3f3f46` | Focused inputs, selected rows |
| `--text-primary` | `zinc-950` `#09090b` | `zinc-50` `#fafafa` | Body, table cells |
| `--text-secondary` | `zinc-600` `#52525b` | `zinc-400` `#a1a1aa` | Captions, labels, metadata |
| `--text-tertiary` | `zinc-500` `#71717a` | `zinc-500` `#71717a` | Ghost rails, placeholder, disabled |

#### Accent

One accent, used only for: keyboard focus rings, selected node halo in xyflow, selected row in tables, primary button. Never for status or edge color.

| Token | Light | Dark | Tailwind |
|---|---|---|---|
| `--accent` | `#7c3aed` | `#8b5cf6` | `violet-600` / `violet-500` |
| `--accent-soft` | `#ede9fe` | `#3b0764` | `violet-100` / `violet-950` |
| `--accent-ring` | `#a78bfa` | `#a78bfa` | `violet-400`, used as `ring-2 ring-violet-400/60` |
| `--accent-pinned` | `#e11d48` | `#fb7185` | `rose-600` / `rose-400` — graph-node pin outline (must coexist with `--accent` selection outline) |
| `--accent-selected` | `#7c3aed` | `#8b5cf6` | Alias of `--accent` for symmetry in graph code |

Violet was picked over a more obvious electric blue because the edge-kind palette already needs blue for `DependsOn`; the accent must not collide with semantic color. Rose was picked for `--accent-pinned` because it differs from both the violet accent and the amber `queued` status chip — pin outlines and queued chips never share context, but the hue separation guards against accidental visual conflation in a screenshot.

#### Status semantic colors

Five values, used for chips on Spec headers and Rule rows, status-board filter pills, and donut segments (deferred). Each has a foreground for chip text and a soft background for the chip itself.

| Status | Tailwind fg / bg | Hex fg / bg (light) | Hex fg / bg (dark) |
|---|---|---|---|
| `new` | `zinc-700` / `zinc-100` | `#3f3f46` / `#f4f4f5` | `#d4d4d8` / `#27272a` |
| `queued` | `amber-700` / `amber-100` | `#b45309` / `#fef3c7` | `#fcd34d` / `#451a03` |
| `active` | `emerald-700` / `emerald-100` | `#047857` / `#d1fae5` | `#6ee7b7` / `#022c22` |
| `amended` | `sky-700` / `sky-100` | `#0369a1` / `#e0f2fe` | `#7dd3fc` / `#082f49` |
| `retired` | `zinc-500` / `zinc-100` (strikethrough) | `#71717a` / `#f4f4f5` | `#71717a` / `#27272a` |

Rationale: `new` is intentionally neutral (a thing that exists but has no judgment yet); `queued` is the only warm color (anticipation); `active` is the only green (the canonical "shipped" cue); `amended` is cool blue (revised, not new); `retired` is desaturated with a strikethrough so it visually fades on dashboards.

#### Edge kind colors

Six edge kinds, applied as the xyflow `stroke` and as a 2px swatch in legends and edge-kind filter dropdowns. Single hex per kind; saturation drops ~15% in dark mode.

| Edge | Token | Stroke (light / dark) | Tailwind |
|---|---|---|---|
| `DependsOn` | `--edge-depends-on` | `#2563eb` / `#60a5fa` | `blue-600` / `blue-400` |
| `Extends` | `--edge-extends` | `#9333ea` / `#c084fc` | `purple-600` / `purple-400` |
| `Cites` | `--edge-cites` | `#0d9488` / `#5eead4` | `teal-600` / `teal-300` |
| `References` | `--edge-references` | `#ca8a04` / `#fbbf24` | `yellow-600` / `amber-400` |
| `Targets` | `--edge-targets` | `#dc2626` / `#f87171` | `red-600` / `red-400` |
| `attaches` | `--edge-attaches` | `#71717a` / `#a1a1aa` | `zinc-500` / `zinc-400` |

`attaches` is desaturated on purpose: cross-layer edges are dense in X-Ray and must not drown intra-layer semantics. `DependsOn` gets the strongest color because it is the most-walked edge. Line style, thickness, and arrow heads per edge live in the [Graph Visualization edge catalog](#edge-visual-catalog) — this table fixes color only.

#### Layer tints

Four lane backgrounds in the X-Ray canvas. Tints are 4% opacity over `--bg-canvas`; the band header on the left rail uses the same hue at 100% chroma. L5 and L8 ship as ghost rails (the tint is still drawn but the lane is empty and labeled "no entities in this corpus").

| Layer | Token | Tint hex | Tailwind | v2 status |
|---|---|---|---|---|
| L8 | `--layer-l8-tint` | `#fce7f3` light / `#500724` dark | `pink-100` / `pink-950` | Ghost rail |
| L7 | `--layer-l7-tint` | `#dbeafe` light / `#172554` dark | `blue-100` / `blue-950` | Populated |
| L6 | `--layer-l6-tint` | `#dcfce7` light / `#052e16` dark | `green-100` / `green-950` | Populated |
| L5 | `--layer-l5-tint` | `#f3e8ff` light / `#3b0764` dark | `purple-100` / `purple-950` | Ghost rail |

#### Derived tokens for graph visualization

The graph viz layer needs a few additional tokens for node fills, border weights, and lane chrome. These derive from the base neutrals above and are listed here so the Graph Visualization section can refer to them by name.

| Token | Light | Dark | Use |
|---|---|---|---|
| `--surface-node-spec` | `white` | `zinc-900` | Spec node fill |
| `--surface-node-rule` | `zinc-100` | `zinc-800` | Rule node fill |
| `--surface-node-comp` | `white` | `zinc-900` | Component (hexagon) fill |
| `--surface-node-def` | `zinc-50` | `zinc-950` | Define (pill) fill |
| `--surface-node-inv` | `zinc-50` | `zinc-950` | Invariant (diamond) fill |
| `--surface-node-domain` | `zinc-100` | `zinc-800` | Domain (rectangle) fill |
| `--border-node` | `--border-default` | `--border-default` | All node borders default |
| `--border-component` | `--border-strong` | `--border-strong` | Hexagon border (slightly stronger for shape readability) |
| `--border-soft` | `zinc-200/60` | `zinc-700/60` | Define pill dashed border |
| `--border-lane` | `--border-default` | `--border-default` | X-Ray lane separators, Trail rank-band rules |
| `--border-card` | `--border-default` | `--border-default` | Embedded mini-swimlane border |

### Typography

#### Families

- **Sans:** Inter Variable, fallback `ui-sans-serif, system-ui, -apple-system, "Segoe UI", sans-serif`. Loaded once via `@fontsource-variable/inter`; no other weights pulled.
- **Mono:** JetBrains Mono Variable, fallback `ui-monospace, "SF Mono", "Cascadia Code", Consolas, monospace`. Used everywhere a corpus identifier appears — spec IDs (`web-frontend`), rule refs (`R4`), file paths (`web/src/views/XRay.tsx`), dotted refs (`serve-web.WebFrontend`), normative prefixes (`MUST`), define keys, and code snippets in rule body previews. Mono is also used in breadcrumb chrome.

#### Scale

Single scale, tuned for density. Line-heights are absolute px to keep table rows on a grid.

| Token | Size / line-height | px | Use |
|---|---|---|---|
| `--text-xs` | `12 / 16` | 12 / 16 | Metadata, chip text, table column headers, tooltips |
| `--text-sm` | `13 / 20` | 13 / 20 | Body default, table cells, panel content, edge labels |
| `--text-base` | `15 / 22` | 15 / 22 | Card header subtitle, tab labels |
| `--text-lg` | `18 / 26` | 18 / 26 | Section headers within a card |
| `--text-xl` | `22 / 30` | 22 / 30 | Feature Card header (spec title) |
| `--text-2xl` | `28 / 36` | 28 / 36 | Page-level page titles only |

Note `--text-sm` is 13px, not Tailwind's default 14px — the override lives in `tailwind.config.ts`. Engineers reading dense tables want one extra row per viewport.

#### Heading hierarchy

`h1` = `--text-2xl` semibold (one per route); `h2` = `--text-xl` semibold (Feature Card spec title); `h3` = `--text-lg` medium (tab section headers); `h4` = `--text-sm` medium uppercase tracking-wide `--text-secondary` (table column groupers, sidebar section labels). Weights: 400 regular, 500 medium, 600 semibold. No bold (700).

### Spacing & density grid

Base unit is **4px**. All gutters, padding, and gaps snap to multiples; rare 2px exceptions for chip internal padding.

| Token | px | Use |
|---|---|---|
| `--space-0.5` | 2 | Chip internal vertical padding |
| `--space-1` | 4 | Icon-to-text gap, chip internal horizontal padding |
| `--space-2` | 8 | Form control internal padding, tag gap |
| `--space-3` | 12 | Table cell padding, list item padding |
| `--space-4` | 16 | Card internal padding |
| `--space-6` | 24 | Card-to-card vertical gap |
| `--space-8` | 32 | Page section vertical rhythm |
| `--space-10` | 40 | Top-bar height (compact pages) |
| `--space-12` | 48 | Top-bar height (table pages), route-level top padding |
| `--space-14` | 56 | Shell top-bar fixed height |
| `--space-48` | 192 | Sidebar expanded width (X-Ray left rail) |
| `--space-64` | 256 | Command-palette trigger width (top-bar search-style mount) |

Gutter system: page max-width is `1440px` for the dashboard/Feature Card; X-Ray and Dependency Trail use full viewport width because xyflow needs the room. Page-level horizontal padding is `24px` desktop. Cards have `1px` borders, `8px` border-radius (`rounded-lg`), no shadow in light mode (border carries elevation); dark mode uses a 1px inner shadow at `rgba(255,255,255,0.04)` for affordance.

**No density modes at the visual-identity layer.** The whole UI ships at "dense" by default. A user-facing three-way density toggle is documented in [Component Anatomy §9](#9-density-modes); it affects table rows and rule items only, never chrome or graph canvases.

### Iconography

**Lucide.** Lucide ships ~1500 icons with a single 1.5px stroke weight that matches Inter's optical density at our small sizes, integrates with shadcn out of the box (shadcn's documented default), supports tree-shaking per icon via `lucide-react`, and is MIT licensed. Phosphor's weights are richer but its mixed metaphors clash with an IDE aesthetic; heroicons is too small a set (we will need filesystem, graph, and direction icons not in its catalog); tabler's stroke is heavier and visually competes with the data; radix-icons is too small (~300) and locked to 15px.

Sizing scale, all square, all `currentColor`:

| Token | px | Use |
|---|---|---|
| `--icon-xs` | 12 | Inline with `--text-xs` (chip leading, breadcrumb separator) |
| `--icon-sm` | 14 | Inline with `--text-sm` (table cells, menu items) |
| `--icon-md` | 16 | Buttons, tab icons, toolbar |
| `--icon-lg` | 20 | Empty-state, page-header actions |
| `--icon-xl` | 24 | Reserved; not used in v2 chrome |

Stroke is always lucide's default 1.5; never re-stroked.

### Motion

Four duration tokens. Easing is `cubic-bezier(0.2, 0.8, 0.2, 1)` ("standard-out") for entrances and `cubic-bezier(0.4, 0, 1, 1)` ("standard-in") for exits. Linear only for indeterminate progress.

| Token | Duration | Use |
|---|---|---|
| `--motion-instant` | 0ms | Color swaps (status chip change), toggle states |
| `--motion-quick` | 120ms | Hover affordance, focus ring, table row hover |
| `--motion-smooth` | 200ms | Tab switch, dropdown open/close, popover, drawer slide |
| `--motion-pondered` | 320ms | Dialog open, command palette open, layer slicer hide/show |

**Animates:** chrome opacity/transform (drawers, popovers, dialogs), focus rings, hover backgrounds, xyflow node selection halo (200ms scale 1 → 1.04).

**Never animates:** xyflow auto-layout transitions (instant snap; animated dagre relayouts disorient on Dependency Trail — exception: Trail direction toggle does animate the rank flip over 200ms, per Graph Viz §Trail), table sorts, status chip color changes, route transitions, dark-mode toggle.

**`prefers-reduced-motion: reduce`** — every duration token collapses to 0ms via a CSS media query at the token layer; focus rings and selection halos remain (state must still be legible); xyflow `panOnDrag` and `zoomOnScroll` remain (these are inputs, not animations).

### Light/dark mode mechanics

Toggle is a binary `Switch` in the top-right of the global chrome: **light** ↔ **dark** (matching the spec's `out:` clause on theme customization beyond a light/dark toggle). On first load with no prior choice the resolved theme follows `prefers-color-scheme` — the implicit "system" default — and once the user toggles, the explicit binary choice persists to `localStorage` under the key `mast.theme` and `prefers-color-scheme` no longer applies. Implementation is the `class="dark"` strategy on `<html>` (Tailwind's `darkMode: 'class'`), set by an inline script in `index.html` before React mounts to avoid a flash of incorrect theme.

All chrome surfaces re-skin: shell, sidebar, cards, tables, tabs, dropdowns, command palette, status chips (per the table above), and edge stroke colors (per the table above).

**The xyflow canvas re-skins.** Lane tints, node fills, edge strokes, and minimap all swap. The case for keeping the canvas light-only is that engineers often want a "data is light, chrome is dark" hybrid for screenshot quality — but Dependency Trail and X-Ray are full-bleed views (no surrounding chrome to contrast), so a fixed light canvas inside a dark shell would look broken. A future per-view "force light canvas" option is a v3 amendment.

---

## Information Architecture & Navigation

### App shell anatomy

The shell is a three-zone frame that persists across all four routes. Only the **canvas** swaps per view; the **top bar** and **status rail** are mounted once at the router root and survive route transitions (no shell re-render on navigate).

```
+--------------------------------------------------------------------------------+
| [MAST]  /  spec/projection-schema       [Cmd-K]  [view tabs]   [theme] [dot]   |  <- top bar (56px)
+--------------------------------------------------------------------------------+
|                                                                                |
|                                                                                |
|                                                                                |
|                              CANVAS  (per-view)                                |
|                                                                                |
|                                                                                |
|                                                                                |
|                                                                                |
+--------------------------------------------------------------------------------+
| corpus: 60 specs / 14 components   |   focus: projection-schema   |  v0.7.3    |  <- status rail (24px)
+--------------------------------------------------------------------------------+
```

**Top bar** (left to right):

- **Brand mark** `MAST` — clickable, routes to `/` (X-Ray).
- **Breadcrumb** — view-aware; segment design covered below.
- **Command palette trigger** — a slim `[Cmd-K]` chip; opens the palette. Always visible so the affordance is discoverable even when the user has not learned the shortcut.
- **View switcher** — four pill tabs (X-Ray / Card / Trail / Board). The active tab reflects the matched route. Card and Trail require a typed ID; when none is in URL context they show as disabled with a tooltip ("select a spec from X-Ray or Board first"). X-Ray and Board are always enabled.
- **Theme toggle** — light/dark only (per spec `out:` clause on theme customization).
- **Daemon connection indicator** — a 10px dot: green = connected, amber = retrying, red = down. Hovering reveals daemon URL and last-successful-fetch timestamp.

**Status rail** (bottom, always visible):

- Left: corpus size summary, fetched once on connect.
- Center: current `?focus=` entity, if set, formatted as its typed-ID string.
- Right: mast binary version (from the daemon's `version` query).

No side rail is persistent. View-specific rails (the X-Ray layer slicer, the Trail depth/direction controls, the Board filter chips) live **inside the canvas** so each view owns its own gutter and the shell stays the same height across routes.

### Route map and cold-entry experience

Routes (per spec R4):

| Path | View | Cold-entry behavior |
|------|------|---------------------|
| `/` | X-Ray | Fits all lanes to viewport, no focus, no dim. Status rail explains "corpus overview — click any node to drill". |
| `/spec/:specId` | Feature Card | Renders the spec with the `Rules` tab pre-selected. If `?tab=architecture` is present, jumps there. Header shows the typed ID front-and-center so the URL is self-documenting. |
| `/trail/:specId` | Dependency Trail | Direction defaults to **Outbound**, depth defaults to **3** (R7). A banner reads "Impact trail from `<specId>` — 3 hops outbound. Toggle direction or extend depth." |
| `/board` | Status Board | No filter applied; group-by defaults to `status`. Empty filter chips render as outlined (not solid). |
| `*` | Not-found | See [§404](#404--not-found-experience). |

Every cold entry assumes the user has **no prior session state**. The view must be intelligible from URL + corpus alone — that is the deep-link guarantee.

### Cross-view navigation patterns

**History semantics:**

- View switches (route changes) → `push`. Back returns to the previous view, including its full search params.
- In-view interactions that mutate search params (toggling a Board filter, sliding the Trail depth, changing X-Ray focus) → `replace`. These are *exploration*, not navigation; cluttering history with every slider tick is hostile to the back button.
- Pinning (`?pinned=` mutation) is the one exception: `push`, because the pinned set is a meaningful comparison checkpoint a user may want to return to.

**`?focus=` reception:**

- X-Ray: pans the canvas to center the node, applies focus-mode dim (1-hop neighborhood across lanes per R5), highlights with a 2px ring.
- Feature Card: only meaningful when `:specId` differs from `focus`; the focus is treated as a "see also" anchor and the Inbound tab opens scrolled to that neighbor.
- Trail: highlights the focus node in the DAG; if focus is not in the trail at current depth, depth auto-expands to include it (one-shot, undoable via Back).
- Board: scrolls the focused row into view and applies a row highlight.

**`?pinned=` rendering** in views that did not set the pins: every pinned entity gets a pin glyph wherever it appears (list, table row, breadcrumb popover, graph node). The Board adds a "Pinned" filter chip that becomes available only when the set is non-empty. The X-Ray draws pinned nodes with a persistent rose ring (`--accent-pinned`) even when dimmed.

### Command palette

Activation: `⌘K` (mac) / `Ctrl-K` (others). Escape closes. The top-bar trigger chip fires the same handler. The palette is **global** — available at every route, not scoped.

Verbs (in display order):

- **Jump to spec** — fuzzy match on `SpecId` and `title`. Routes to `/spec/:specId`.
- **Jump to component** — fuzzy match on `<domain>.<component>`. Routes to X-Ray with `?focus=<componentId>`.
- **Jump to rule** — accepts `<specId> R<n>` (with space or `.`); routes to `/spec/:specId?tab=rules&focus=R<n>`.
- **Switch view** — `X-Ray`, `Feature Card`, `Dependency Trail`, `Status Board`. `Feature Card` and `Dependency Trail` are disabled when no typed ID is in URL context; `X-Ray` and `Status Board` are always enabled.
- **Copy deep link** — copies `window.location.href` verbatim.
- **Toggle theme** — light ↔ dark.
- **Show daemon details** — opens the connection sheet (URL, version, last fetch).

Fuzzy strategy: case-insensitive subsequence match on user input across `id` first, then `title`, with id matches ranked above title matches. Results cap at 20. The palette keeps a **recent items** list (last 8 entities visited) at the top when input is empty; persisted in `localStorage` under `mast.palette.recents` and clearable via a palette verb.

### Breadcrumb design

The breadcrumb is the single source of truth for "where am I" and is the second copy-link affordance per R4 `shadcn_breadcrumbs`. Segments:

- `/` → `X-Ray`
- `/spec/:id` → `X-Ray > Spec · :id` (id segment in mono)
- `/spec/:id?tab=rules&focus=R3` → `X-Ray > Spec · :id > R3`
- `/trail/:id` → `X-Ray > Trail · :id` (direction shown as a small chevron glyph next to the segment)
- `/board` → `X-Ray > Board`

Every segment except the trailing one is a clickable route. Hovering a typed-ID segment reveals a one-line popover with the entity's title and status chip — pulled from the same corpus query the view uses, so no extra round-trip. Right-click on any segment opens a small menu: **Copy ID**, **Copy deep link to here**, **Open in new tab**.

### 404 / not-found experience

A bad route renders the not-found view (R4 `not_found`). It does three things in order:

1. **Classify the failure**. If the URL matches `/spec/X` or `/trail/X` shape but `X` is not a known `SpecId`, the view says "Spec `X` not found in this corpus." If the URL matches no shape, it says "No route matches `<path>`."
2. **Suggest near-matches** when an ID was parsed. Runs the same fuzzy matcher the palette uses against the bad ID across `SpecId`, `ComponentId`, and `RuleRef`. Shows up to 5 typed suggestions, each a real link to the resolved route. This preserves the typed-ID contract — suggestions are concrete typed routes, not raw strings.
3. **Offer a return**. Always renders "Back to X-Ray" as the primary action, linking to `/`.

### URL design philosophy

The URL is the canonical session state for anything a second user must reproduce when given the link. The split:

| State | Lives in URL | Lives client-side |
|-------|-------------|-------------------|
| Active route | yes (path) | — |
| `?focus`, `?pinned`, `?filter` (closed key set) | yes | — |
| Card tab selection | yes (`?tab=`) | — |
| Board sort + group-by | yes (`?sort=`, `?group=`) | — |
| Theme (light/dark) | no | `localStorage` |
| Density / chrome preferences | no | `localStorage` |
| X-Ray pan + zoom, Trail layout offset | no | session memory only |
| Command palette recents | no | `localStorage` |
| Daemon URL | no (build/env) | — |

A link copied from one user reproduces: the route, the focus, the pin set, the filter, the Card tab, and the Board sort. It does **not** carry theme, density, or graph viewport — those are personal. Unknown `?filter` keys are rejected on parse per R11 `closed_filter_keys`; the URL is rewritten to drop them and a non-blocking toast explains the rejection so the link remains shareable.

### Daemon connection model

The frontend treats the daemon as a single dependency surfaced by the indicator dot. TanStack Query owns retry: a failed query retries with exponential backoff (250ms, 500ms, 1s, 2s, then ceiling at 5s) up to 6 attempts before the indicator flips red and per-view error states render. When the indicator is amber (retrying), in-flight views render their last successful data with a subtle muting overlay so the user is not staring at a spinner during a transient blip.

Reconnect is automatic: on success the indicator returns to green and all stale queries refetch in the background. There is no global "reload the app" prompt — the typed URL is the recovery story, and any route the user is on can re-derive its full state from the URL once data returns. The daemon-down case never breaks the shell itself: the breadcrumb, command palette, and theme toggle continue to function so the user can still copy the deep link or switch theme while waiting.

---

## Graph Visualization

Three of the four v2 views render xyflow canvases (X-Ray, Feature Card → Architecture tab, Dependency Trail); Status Board is explicitly `no_graph_canvas` (R8) and is out of scope here. This section fixes the visual contract for nodes, edges, lanes, layout density, and interaction states so that the three canvases read as a single visual family. Per `invariant.xyflow_owns_graph_state`, xyflow owns node/edge/layout/selection state; the rules below describe the *appearance* xyflow renders, not where the data lives.

### Node visual catalog

The spec's R5 constraint `node_style_by_kind` names three shapes (Spec → rounded rectangle, Rule → small circle, Component → hexagon). We accept those three and extend the catalog to the remaining `NodeKind` values the corpus exposes. The hexagon stays — it carries the "this is an architecture-layer concept, not a spec" semantic cleanly and is distinct from rectangles at any zoom. The Rule circle is downsized so a Spec rectangle visually contains the population of its rules when grouped in a Feature Card. We do not challenge R5; we extend it.

| NodeKind   | Shape                   | Default size (W×H) | Default fill            | Default border             | Label              | Status indicator                  | Tooltip                                  |
|------------|-------------------------|--------------------|-------------------------|----------------------------|--------------------|-----------------------------------|------------------------------------------|
| Spec       | Rounded rectangle (8px) | 180×56             | `--surface-node-spec`   | 1px `--border-node`        | Inside, centered   | 6px left bar `--status-{status}`  | id · title · archetype                   |
| Rule       | Circle                  | 36 diameter        | `--surface-node-rule`   | 1px `--border-node`        | Below, R-number    | Border tint `--status-{status}`   | spec.R · normativePrefix · chip summary  |
| Component  | Hexagon (flat-top)      | 140×64             | `--surface-node-comp`   | 1px `--border-component`   | Inside, centered   | Bottom-right dot                  | domain.name · attached-from count        |
| Define     | Pill (fully rounded)    | 120×28             | `--surface-node-def`    | dashed 1px `--border-soft` | Inside, centered   | n/a (no lifecycle)                | Define key · owning spec                 |
| Invariant  | Diamond                 | 56×56              | `--surface-node-inv`    | 1px `--border-node`        | Below, key         | n/a (no lifecycle)                | Invariant key · owning spec              |
| Domain     | Rectangle (sharp edges) | 160×40             | `--surface-node-domain` | 2px `--border-strong`      | Inside, uppercase  | n/a                               | domain id · component count              |

Drop shadows are not used; the catalog leans on shape + 1px border for affordance so it scales past ~100 nodes without compositor cost. Status color appears as a thin accent (left bar for Spec, border tint for Rule), never as the node fill — this preserves the "low-saturation by default, status used sparingly" direction. Pinned nodes get a 2px outline in `--accent-pinned` and a corner pin glyph; selected nodes get a 2px outline in `--accent-selected`. The two outlines coexist (pin outer, select inner).

### Edge visual catalog

| EdgeKind   | Line                  | Thickness | Arrow head      | Stroke               | Label                                    |
|------------|-----------------------|-----------|-----------------|----------------------|------------------------------------------|
| DependsOn  | Solid                 | 1.5px     | Filled triangle | `--edge-depends-on`  | Hidden; on-hover ("depends on")          |
| Extends    | Solid                 | 2px       | Open triangle   | `--edge-extends`     | Always visible mid-edge ("ext")          |
| Cites      | Dotted                | 1px       | None            | `--edge-cites`       | On-hover ("cites R<n>")                  |
| References | Dashed (4-2)          | 1px       | Filled triangle | `--edge-references`  | On-hover ("ref")                         |
| Targets    | Solid                 | 1px       | Diamond head    | `--edge-targets`     | Always visible mid-edge ("→T")           |
| attaches   | Dashed (6-3), curved  | 1.5px     | Open circle     | `--edge-attaches`    | Always visible at midpoint ("attaches")  |

`attaches` is the sole cross-layer kind and is the only edge that crosses a lane boundary in X-Ray; the curve + open-circle terminator + dash pattern combine to make it unmistakable at a glance, which matters because layer slicing will frequently leave one endpoint occluded.

### Layer aesthetic for X-Ray

Lanes stack top-to-bottom in semantic order **L8 → L7 → L6 → L5**, i.e. higher-layer-numbers on top (process/intent above structure above implementation). Lane order is fixed; the layer slicer hides a lane but never reorders. Each lane has:

- **Background tint** at 4% saturation (`--layer-l7-tint`, `--layer-l6-tint`, etc.) — readable at full zoom, invisible at zero zoom so the canvas does not look striped from far away.
- **Lane label** docked to the left rail, 12px uppercase tracking-wide ("L7 · SPECIFICATION"), sticky on horizontal scroll, never overlapping nodes.
- **Lane separator**: 1px `--border-lane` hairline.
- **Ghost rail** for empty L5/L8: full-height lane rendered at 30% opacity with a centered "L5 — no entities in corpus" placeholder; the rail stays present so the layer slicer's affordance is consistent and a future ingestion does not reflow the canvas.

```
+---------------------------------------------------------------+
| L8 · PROCESS    (ghost rail — no entities)                    |
+---------------------------------------------------------------+
| L7 · SPECIFICATION                                            |
|   [Spec A]─DependsOn─▶[Spec B]    [Spec C]                    |
|      │                   │            │                       |
|      │attaches           │attaches    │attaches               |
+------┼───────────────────┼────────────┼-----------------------+
| L6 · ARCHITECTURE        ▼            ▼                       |
|      ▼  ⬡ CompX ────connects──── ⬡ CompY    ⬡ CompZ           |
+---------------------------------------------------------------+
| L5 · CODE       (ghost rail — no entities)                    |
+---------------------------------------------------------------+
```

### Layout & density rules

- **X-Ray intra-lane spacing**: 48px horizontal gap between node bounding boxes, 24px vertical centring inside the lane. Lane height auto-fits the tallest node + 32px padding.
- **Trail dagre**: `nodesep=40`, `ranksep=120`, `edgesep=20`, `rankdir=LR` (Outbound) or `RL` (Inbound). The wider `ranksep` reserves room for edge labels and lets depth-bands stay legible up to ~6 ranks.
- **Label collision**: labels render at zoom ≥ 0.6. Between 0.4 and 0.6 only Spec titles and lane labels remain. Below 0.4 all node labels hide; nodes degrade to colored chips by status.
- **Zoom bounds**: `minZoom=0.2`, `maxZoom=2.5`. Default fit-on-mount targets 0.8 with 24px viewport padding.
- **Edge routing**: orthogonal for intra-lane DependsOn/Extends/Targets; bezier for `attaches` (so cross-lane curves are visually distinct from straight intra-lane edges); xyflow smoothstep for Trail to keep rank-band geometry clean.

### Interaction states

| State        | Trigger                  | Visual                                                             |
|--------------|--------------------------|--------------------------------------------------------------------|
| Hover        | Pointer over node/edge   | Border thickens to 2px, tooltip after 200ms                        |
| Select       | Click                    | 2px `--accent-selected` outline; right-rail detail panel opens     |
| Focus (X-Ray)| Double-click             | Spotlight: 1-hop neighborhood at full opacity, everything else 18% |
| Dim          | Side-effect of focus     | Non-neighborhood nodes/edges drop to 18% opacity, no interaction   |
| Pin          | Cmd/Ctrl-click           | `--accent-pinned` outline + corner pin glyph; persists across views|
| Pan / Zoom   | Drag empty / scroll      | xyflow defaults; cursor switches to grabbing                       |

Keyboard: xyflow's built-in arrow-key node nav and Delete are kept (Delete is a no-op in read-only mode and shows a toast). We add `/` to open the command palette, `f` to focus the selected node, `Esc` to clear focus + selection, `1`–`4` to toggle lane visibility in X-Ray, and `[` / `]` to step depth in Trail.

### Mini-swimlane (Feature Card → Architecture tab)

The embedded swimlane is a scoped X-Ray: same lane chrome, same node/edge catalog, bounded to the spec's L7-to-L6 neighborhood (extends chain + attachedComponents + their immediate `connects` neighbors). Differences from the full X-Ray:

- **No minimap** (the surface is small enough that a minimap doubles the chrome cost).
- **Soft border** around the canvas (`--border-card`, 1px) so it reads as a card region, not the page background.
- **Max nodes 24**; beyond that the lane collapses overflow into a `+N more` chip pinned to the right edge of the lane, clickable to open the full X-Ray with `?focus=<specId>`.
- **No layer slicer**; the L7 + L6 lanes are always shown, ghost rails are suppressed.
- Zoom is locked to fit-on-mount; panning is allowed, scroll-zoom is disabled to prevent gesture conflict with the parent page scroll.

### Trail DAG aesthetic

```
Outbound (rankdir=LR)              Inbound (rankdir=RL)
 rank 0      rank 1      rank 2     rank 2      rank 1      rank 0
 [ROOT]──▶ [Dep A]──▶ [Dep A.1]    [Anc A.1] ──▶[Anc A]──▶ [ROOT]
   │                                                          ▲
   └────▶ [Dep B]──▶ [Dep B.1]                                │
                  └▶ [Dep B.2]                                │
```

- **Direction toggle** is a segmented control top-left labelled "← Inbound | Outbound →"; the arrow glyph re-orients with the toggle and the canvas animates the rank flip over 200ms.
- **Rank-band horizontal rules**: subtle 1px `--border-lane` divider between ranks with the depth number ("d=1", "d=2") in the left gutter.
- **Depth fade** beyond the slider's value: nodes at `depth > N` are not rendered; nodes at exactly `N` are rendered with a fade-out gradient on their outgoing edges to signal continuation.
- **Cross-layer overlay** (R7 `cross_layer_overlay`, off by default): each L7 rank-band gains a thin secondary band beneath it containing ghost L6 hexagons in `--surface-node-comp` at 60% opacity, connected via `attaches` curves to their parent Spec.

### Empty & overflow

- **Tiny corpora (≤ 5 specs)**: X-Ray centers the populated lanes with extra side padding; ghost rails still render so the layer model is taught even on a sparse corpus.
- **Large corpora (≥ ~200 visible nodes)**: xyflow does not virtualize. We mitigate with (1) per-lane node caps that collapse the lowest-degree tail into a `+N more` chip, (2) edge culling for edges whose both endpoints are off-screen at the current viewport, (3) a "graph too large — open a Feature Card or Trail to drill in" banner at > 500 visible nodes with a one-click "show all anyway" escape hatch.
- **Stub markers for sliced layers (R5 `layer_slicer`)**: when a layer is hidden by the slicer, every cross-layer `attaches` edge that landed in that lane renders as a 12px stub originating from the visible endpoint with a small "↳ L6" caption naming the hidden side; clicking the stub re-enables the lane.
- **Trail at depth-cap**: if the slider caps the walk before the corpus boundary, the deepest visible rank shows a "+more at depth N+1" chip per node rather than a silent truncation.

---

## Component Anatomy, States & Accessibility

Non-canvas chrome for the four v2 views, plus cross-cutting states and accessibility rules. Tokens are inherited from [Visual Identity](#visual-identity); graph-internal node/edge styling is owned by [Graph Visualization](#graph-visualization).

### 1. Feature Card anatomy (R6)

Full-bleed reading surface, not a modal. Two stacked regions: **Header** (fixed) and **Tab body** (scrolls independently).

**Header** — three rows on one card, height ~`--space-14`:

```
+------------------------------------------------------------------+
| <status-chip>  <id mono>  >  <archetype pill>  v<version>        |
| <title — h2>                                                     |
| <filePath link mono>   extends: <chip> -> <chip> -> <chip>       |
+------------------------------------------------------------------+
```

Row 1 is identity metadata; labels are omitted because positional consistency and type weight make the field obvious. Row 3 carries actions: `filePath` is an underlined-on-hover mono link emitting `editor://`; the extends chain is spec-ID chips joined by `->`, each a typed-ID router link, truncating to `...` after 4 hops with full chain in tooltip. Padding: `--space-2` vertical, `--space-3` gutter.

**Tab strip** sits flush under the header, pinned, full-width with a 1px bottom rule. Order: `Rules | Inbound | Cites | Targets | Architecture`; default `Rules`. Each label shows a count badge when non-zero (`Rules · 12`). Active tab uses a 2px underline in `--accent`, animated `--motion-quick` (suppressed under reduced-motion). The tab body scrolls within its own container while the header and tab strip stay fixed.

**Rule item layout** (Rules tab), `--space-3` vertical padding, hairline between items:

```
[R12] [active] MUST  must_unique_ids: every spec id is unique...
                     [chip: id-uniqueness] [chip: structural]
                     cited by 3 -> [reveal]
```

- **R-number badge**: small filled square, mono, width `--space-8`, colored by chip status. The separate **status chip** beside it gives colorblind users redundant text.
- **normativePrefix**: mono semibold before the constraint key. `MUST/MUST NOT` in `--accent`, `SHOULD/SHOULD NOT` in muted-accent, `MAY` in `--text-secondary`.
- **chips**: lint-per-file chips render as compact outline badges wrapping below the body.
- **citedBy reveal**: opinionated — **inline expand**, not popover, not sheet. Click `cited by N` toggles an indented sub-list with content-pinned previews inlined. Popovers dismiss too eagerly for compare-reading; sheets hide the parent rule. Sheets are reserved for the Inbound tab's neighbor drill (navigational, not comparative).

The **Architecture tab placeholder** (deferrable to v2.1): empty container, tab strip count badge omitted, centered glyph plus "Architecture preview pending — see X-Ray for cross-layer context" with a button linking to X-Ray `?focus=<thisSpec>`.

### 2. Status Board anatomy (R8)

Single-pane table in v2 scope (right-pane summary is a **proposed defer** to v2.1, pending the amendment to `web-frontend.mspec` R8 `summary_widget`; until that amendment lands the widgets are still a v2 MUST per the current spec. Leave a reserved `<aside>` slot so the post-amendment layout doesn't reflow when widgets land).

**Top bar** (height ~`--space-12`, sticky):

```
[search ........]  group by: [status v]  [chips: new queued active amended retired]   [copy view] [export v]
```

Group-by `<Select>`: `none | status | archetype | domain`. Status chips inline (right of dropdown) in their semantic color, muted when inactive — multi-select, ANDed with group-by. Top-bar mounting (not a side rail) keeps filters and table on the same scan. `Copy view` copies the URL with all sort/filter/group state encoded; icon swaps to a check for `--motion-smooth` plus inline toast. `Export` is a split dropdown: `Copy as JSON | Copy as CSV | Download as CSV`.

**Table** — virtualized via TanStack Table over the paginated fetch:

| # | Column | Width | Align | Sort | Notes |
|---|--------|-------|-------|------|-------|
| 1 | `id` | 224 | left | yes | Mono. Primary sort default. |
| 2 | `title` | auto | left | yes | Truncates with ellipsis + tooltip. |
| 3 | `status` | 96 | left | yes | `<StatusChip>`. |
| 4 | `archetype` | 128 | left | yes | Outline pill. |
| 5 | `rule-pending` | 80 | right | yes | Zero rendered muted. |
| 6 | `inbound` | 80 | right | yes | Numeric. |
| 7 | `attached-component` | 80 | right | yes | Numeric. |
| 8 | `filePath` | 280 | left | no | Mono, truncated *left* so filename stays visible. Click opens editor://; row navigation suppressed on this cell. |

- **Row density**: 32px default (compact); density toggle (§9) raises to 40px or drops to 28px.
- **Sticky header**: pinned at the top of the scroll viewport, `--bg-surface` with 1px bottom rule and a shadow that only appears once the body scrolls.
- **Sort affordance**: full header cell clickable. Active column chevron in `--accent`; inactive columns reveal a faint chevron on hover. `aria-sort` reflects state.
- **Group-by**: collapsible group rows (not subtables). Group header spans full width with a left chevron, label, member count; members indent `--space-2`; group headers sticky-stack under the column header while members are in view.
- **Row selection**: no checkboxes, no multi-select. Whole row is a navigation link to `/spec/:id`, forwarding the active filter as `?filter=` (R11 closed keys). Cmd/ctrl-click opens new tab via native anchor semantics. Saved views = the same `Copy view` affordance; no separate UI.

### 3. Trail controls anatomy (R7)

Controls live in a **top bar** above the xyflow canvas. Floating panels occlude DAG nodes; a side rail wastes the horizontal space the DAG needs for breadth.

```
[<- back]  root: <spec-chip>  [Out|In]  edge: [DependsOn v]  depth: [-|--*-----|-] 3  [pin] [compare] [overlay L6]
```

- **Direction toggle**: segmented control (`Outbound` / `Inbound`); beats two buttons because exclusivity is visually obvious and one keystroke (`d`) cycles. Active segment in `--accent`.
- **Edge-kind filter**: single-select dropdown, not chips — R7 mandates one EdgeKind at a time (no_field_args invariant); chips imply multi-select. Default `DependsOn`. Each option carries the edge-color swatch so users map to canvas edges.
- **Depth slider**: shadcn `<Slider>`, integer steps 1..N (corpus-bounded), snap on every integer, marks at 1/3/5/10. Default 3. Numeric current value renders right-aligned next to the slider.
- **Pin**: icon-button toggles a star-fill and adds the root NodeId to `?pinned=`. The pinned set appears under the top bar as a strip of small chips, each removable and clickable to swap the root.
- **Compare**: enabled when `?pinned` has ≥1 entry; opens a right `<Sheet>` with a two-column diff of node sets (added / removed), shared rows muted.
- **Cross-layer overlay**: a labelled `<Switch>`, off by default per R7.

### 4. X-Ray controls anatomy (R5)

**Left rail** (width `--space-48`, collapsible to `--space-10` icon-only):

```
LAYERS
[x] L8 product       (12)
[x] L7 specs         (60)
[x] L6 architecture  (34)
[ ] L5 deployment    (0)   <- ghost
---
LENS
[x] cross-layer edges
[x] dim 0-degree
```

Each row: checkbox, label, count in `--text-secondary`. Empty lanes (ghost rails per R5) render with a faint italic label and disabled toggle so users see the full layer model. Toggle state persists to URL `?filter=layer:l7,l6` and to `localStorage` as personal default. Collapsed state shows just layer icons stacked.

**Top bar** (height `--space-10`):

```
[filter chips: status archetype domain] ... [search ⌘K] [overflow ...]
```

Filter chips inline at top-left, mirroring `?filter=` closed keys (R11). The **command palette trigger** lives at the top-bar right edge styled as a search field: mono placeholder "Jump to spec, component…", trailing `⌘K` keycap, fixed width `--space-64`. Click or `⌘K` opens the palette (behavior owned by IA §Command palette). The trigger mounts on every view; X-Ray emphasises it most. Overflow `...` holds zoom-to-fit, export PNG, reset focus.

### 5. Empty states

| View | Condition | Render |
|------|-----------|--------|
| X-Ray | 0 specs | Centered layered-stripes glyph, "No specs in this corpus", body "Add a `.mspec` under your `--root`…", CTA `Read the spec authoring guide`. |
| Status Board | 0 specs | Column header row stays; single full-width body cell shows the same copy — chrome stable. |
| Feature Card | cold-loading | Header skeleton (id 160, title 480), tab strip rendered, tab body skeleton (see §6). |
| Feature Card | loaded, 0 rules | Header normal. Rules tab body: "This spec has no rules yet" + helper. Other tabs render their own zero states. |
| Trail | root, 0 outbound | Canvas renders just the root centered. Below: "No outbound dependencies at depth 3. Try Inbound or increase depth." with inline action chips (`Switch to Inbound`, `depth +3`). |
| Trail | same root, Inbound toggled, 0 inbound | Same pattern reversed: "Nothing depends on this spec. Switch to Outbound to walk what it depends on." |

### 6. Loading states

- **X-Ray**: skeleton-as-lanes — render lane backgrounds and labels immediately from a small priming query, then xyflow's own nodes-loading state inside each lane. No spinner over the canvas. Graphs are bad to skeleton, so we skeleton the chrome *around* the graph and leave the canvas empty until nodes resolve.
- **Trail**: same approach; top bar renders, canvas shows a centered subtle spinner.
- **Status Board**: shimmer skeleton rows (8 fixed rows so layout doesn't jump).
- **Feature Card**: header skeleton blocks + one content skeleton block in the active tab. Tab strip is interactive immediately so users can switch tabs while data is in flight.
- **Minimum display time**: 200ms minimum on any skeleton/spinner to prevent flash on fast networks; below 200ms, resolved content commits directly. Spinners are reserved for in-place actions (`Copy view` confirmation, edge-kind dropdown re-fetch). Page-level loads always use skeletons.

### 7. Error states

| Error | Placement | Recovery |
|-------|-----------|----------|
| Network failure (fetch rejects) | Page-level inline error region replacing the primary content slot; chrome remains. Names the failed endpoint. | `Retry` re-invokes the TanStack Query; auto-retry on focus/reconnect. |
| GraphQL error (200 with `errors[]`) | Same inline region. Lists errors by `path` and `message`; partial data renders with a dismissible warning banner. | `Retry`, plus a `Copy error` link for bug reports. |
| 404 spec ID (`/spec/:id` returns null) | 404 panel replaces Feature Card content: "Spec `<id>` not found", with a link back to X-Ray and a search trigger pre-filled with the bad id. | Search trigger pre-fills. |
| Malformed search param (R11 closed-key violation) | Toast (top-right): "Ignoring unknown filter `<key>`. Valid keys: status, archetype, domain, layer." Route still mounts with the bad key stripped; canonical URL is replaced. | The toast includes `Undo` (no-op informational). |

Toasts are reserved for transient, non-blocking issues. Blocking errors are always inline at the page level so they cannot be dismissed by accident.

### 8. Accessibility

- **Focus ring**: every interactive element shares one style — 2px outline `--accent`, 2px offset on dark and 1px on light, `border-radius` matching the element. Implemented as a Tailwind utility via shadcn's `cn()`. No outline suppression anywhere.
- **Keyboard**: global `⌘K` opens the palette (focus trap inside). `Esc` closes any open `<Sheet>`/`<Dialog>`/`<Drawer>`/popover and returns focus to the trigger. Tab order follows DOM order; "Skip to main" skip-link tops every view. Tables: arrow-keys move between rows, `Enter` activates the row link, `Left`/`Right` move between sortable header cells when one is focused, `Space` on a focused header toggles sort. Trail controls: `d` toggles direction, `[`/`]` decrement/increment depth, `/` focuses the edge-kind dropdown. X-Ray rail: `Tab` through layer toggles, `Space` toggles each.
- **prefers-reduced-motion**: disables tab underline glide, sheet/drawer slide-in (replaced with opacity fade), depth-slider snap easing, status-chip update pulse, route-change transitions, and xyflow's fitView animation (replaced with an immediate jump). Only loading shimmer remains, at reduced amplitude.
- **Contrast**: WCAG **AA** floor for text and chrome; status chips tested against both light and dark surface tokens. Status is *always* communicated by color **and** label — never color alone.
- **Screen readers**: tables expose `aria-sort="ascending|descending|none"` per header; row count and current sort announced via a polite live region. Graph canvases (X-Ray, Trail, Architecture preview) ship an off-screen **textual narration** — a structured `<dl>` listing nodes by lane/rank with their edges, regenerated when the corpus changes; xyflow nodes get `role="img"` with `aria-label` summarising identity; selection announces "Focused <kind> <id>, <in> in, <out> out" via a polite live region. Tab strips use `role="tablist"` with `aria-controls`; bodies are `role="tabpanel"` with `tabindex="0"` so keyboard users can scroll without grabbing a child. Visually-hidden form controls (table search input, trail depth slider) still have explicit `<label>` associations.

### 9. Density modes

Three modes: `comfortable` (40px / `--space-4`), `compact` (32px / `--space-3` — default), `dense` (28px / `--space-2`). Toggle lives in the global header user menu (`<DropdownMenu>`), labelled `Density`. Persistence is **localStorage** (`mast.ui.density`) since this is a per-user preference, not part of a shareable view — URL is unaffected so deep links don't surprise recipients with someone else's density. Density only affects the Status Board table and Feature Card rule items; graph canvases and headers are content-bound, not row-bound, and stay unchanged.

---

## User Journeys

The four views earn their keep through four moments of work. Each storyboard below traces one persona from cold open to success exit; together they pin the design's North Star and serve as the acceptance fiction for R5–R8. The aesthetic throughout is "engineering reference" — dense, fast, command-palette-forward, keyboard-first — because three of four personas are SWEs in the middle of something else.

### Journey 1 — Pat, X-Ray (SWE orientation)

**Persona.** Pat is a senior backend engineer two days into a rotation onto the lint team, just pulled off a Slack thread where their tech lead assigned them `lint-linker-verify` and said "skim the spec, then look at how it sits in the system."

**Trigger.** Pat doesn't want to read prose yet — they want to *see* the spec's neighborhood before they commit to vocabulary. They paste `localhost:3030/?focus=lint-linker-verify` into the browser.

**Cold open.** The page paints under 300ms: four faintly tinted horizontal bands stretch across the viewport, labeled `L7 Spec`, `L7 Rule`, `L6 Component`, `L6 Domain` down the left rail. Roughly sixty L7 nodes sit in the top band; the focus node is haloed in the accent color and pulses once to confirm the deep link landed. A breadcrumb in the top bar reads `lint-linker-verify · active · v1`.

**Beats.**
1. Pat scans the L7 band and hovers a short edge fanning out from the focus node. A tooltip lifts: `DependsOn → lang-parser`. Dependencies are visible without a click.
2. Pat double-clicks the focus node. Everything outside its 1-hop neighborhood across all four lanes fades to 15% opacity in a 200ms ease. They now see: 4 sibling specs on L7, 11 rules below, 1 component on L6, and the domain that component sits in. Relief — this is the picture they wanted.
3. Pat's eye catches a thick cross-lane edge dropping to a single L6 node labeled `lint.LinkerVerify`. They hover and read `attachedTo`. So this is the code.
4. Pat right-clicks the L6 component. A context menu offers `Open Feature Card`, `Open Trail`, `Filter Board to this domain`. They almost click Feature Card — but they're not done orienting, so they dismiss with Esc.
5. Pat tries the layer slicer in the left rail and toggles off `L7 Rule`. The Rule band collapses; remaining bands grow. Now L7-to-L6 attachments read cleanly. The toggle's smoothness convinces them this view is built for browsing.
6. Pat hits ⌘K. A palette drops in with recent specs at the top. They type `data-pl` and Enter — the canvas re-pans to highlight `data-plane`, the spec their focus dependsOn. Mental model confirmed.
7. Pat clears focus mode, re-enables the Rule band, and scans the eleven rules attached to their focus spec. They feel ready to actually read.
8. They press `f` (shortcut for "Feature Card on focus") and the URL flips to `/spec/lint-linker-verify`.

**Friction points.**
- Cold-open opacity must not over-fade — a fully-dimmed neighbor still has to be hover-discoverable, or Pat can't sanity-check the canvas.
- The cross-lane attachment edge competes visually with intra-lane DependsOn; without clear edge-kind distinction Pat will mistake an attachment for a dependency.
- ⌘K must remember recent `?focus=` history — orientation has to be cumulative across views.
- Layer slicer state must persist in the URL or zustand, or Pat loses their reduced view on a back-button round-trip.

**Success exit.** Pat lands on `/spec/lint-linker-verify` already knowing the spec's blast radius and its one attached component — they read the prose with a map in their head.

**Time budget.** Under 90 seconds from deep link to leaving the view.

**Anti-success.** Pat squints at a hairball, opens a terminal tab to `mast describe inbound lint-linker-verify`, and never comes back.

### Journey 2 — Sam, Feature Card (SWE review)

**Persona.** Sam is a staff engineer mid-review on a PR that amends rule `R5` of `data-plane`, with the PR diff open in one tab.

**Trigger.** The PR description links to `localhost:3030/spec/data-plane#R5`. Sam middle-clicks it into a new tab.

**Cold open.** A full-page card mounts: the header shows `data-plane · active · v3 · archetype: architecture · specs/data-plane.mspec`. Below the header sits a tab strip — `Rules · Inbound · Cites · Targets · Architecture` — with `Rules` pre-selected because the URL fragment was `#R5`. The Rules pane is already scrolled to R5 and the rule card is haloed.

**Beats.**
1. Sam reads R5's normative prefix chip (`MUST`) and the rule text. Two seconds. That matches the PR.
2. Sam hovers the chip strip beside R5. Three chips appear: `status: active`, `pending: false`, `citedBy: 4`. The `citedBy: 4` chip is what they came for. They click it.
3. A side panel slides in (350ms, no jank) showing four entries: `corpus-graph-unification R2`, `lint-linker-verify R3`, `inspector R1`, `inspect R7`. Each row shows the citing rule's content-pinned hash and the prefix of its text.
4. Sam hovers the first row. A preview unfolds beside it — the cited fragment shown verbatim with a diff hint icon indicating "content pin differs from current text." Tension: changing R5 will break the citation pin.
5. Sam clicks through to `corpus-graph-unification R2`. The card swaps in place — same chrome, new content. They read R2 and confirm it's a real semantic dependence on R5's *current* wording, not a vestigial quote.
6. Sam hits the back button. The previous Feature Card restores with R5 still scrolled into view and the citedBy panel still open. They feel the navigation respecting their working set.
7. Sam clicks the `Architecture` tab. A small swimlane mounts inside it — the same four-lane metaphor as X-Ray but scoped to this spec's neighborhood. `data-plane` attaches to `store.Corpus`. They nod, switch back to `Rules`.
8. Sam clicks the `filePath` link in the header. The browser fires `editor://open?path=...&line=...`; their IDE focuses on R5's definition. They write a PR comment: "approving — the citation pin in corpus-graph-unification will need a follow-up amend, see comment on R2."

**Friction points.**
- `#R5` MUST scroll-into-view and halo on first paint — if Sam has to hunt for R5 the deep link has failed.
- The citedBy panel's content-pinned hover preview is load-bearing. Without the pinned text snippet, Sam can't tell vestigial quote from semantic dependence.
- `Inbound` and `Cites` tab labels must make their direction obvious (inbound = "things that point at me"; cites = "rules I point at").
- `editor://` is leaky — when it silently fails on a machine without a registered handler, the card must show a copy-path fallback within 500ms.

**Success exit.** Sam writes a precise, citation-aware review comment and approves the PR, having spent zero time in their terminal.

**Time budget.** Under 2 minutes from deep link to PR comment posted.

**Anti-success.** Sam can't tell who depends on R5's text, hedges with a generic "are we sure this won't break downstream?", and the PR sits for two more days.

### Journey 3 — Riley, Dependency Trail (SWE impact analysis)

**Persona.** Riley is the parser lead, about to graduate rule `R7` of `lang-parser` from `new` to `active`, with the chip-flip commit staged locally.

**Trigger.** They want one last gut-check on blast radius before pushing. They type `/trail/lang-parser` from memory.

**Cold open.** A left-rooted layered DAG mounts. `lang-parser` sits alone on the far left. A direction toggle in the top bar reads `Outbound ▸ Inbound` — Outbound is highlighted by default per the route map. To the right, rank-banded columns step out: depth 1 has 4 nodes, depth 2 has 6, depth 3 has 3 — the outbound dependency chain of the parser itself.

**Beats.**
1. Riley wanted impact analysis, not the parser's own dependency walk. They click the direction toggle to flip to Inbound. The DAG re-layouts (200ms): root now on the right, ancestors stepping leftward. Depth 1 has 6, depth 2 has 14, depth 3 has 9, depth 4 has 2. Thirty-one transitive ancestors. Higher than expected. Mild discomfort.
2. They drag the depth slider from `4` down to `1`. The right-hand columns collapse in a 250ms layout animation. Six direct dependents remain: `lang-ast`, `lang-format`, `debug`, `lint-per-file`, `cli-fmt`, `lint-check`. Manageable.
3. Riley selects the edge-kind filter `Cites`. The DAG redraws to show only rules-that-cite-into-lang-parser. The count drops to two. Riley exhales — the chip flip won't cascade through citations.
4. Riley clears the filter, bumps depth to `3`, and toggles on `Cross-layer overlay`. Ghost L6 nodes (60% opacity, dashed border) hang off each L7 node showing which component each ancestor attaches to. All six direct ancestors attach into the same two components — `lang.Parser` and `lang.Format`. Wide on paper, narrow in code.
5. Riley clicks `lint-check` in the column and hits `Enter` (shortcut: "open Feature Card on selected"). New tab. They skim its rules to make sure none assume the *old* text of R7.
6. Back in the trail tab, Riley right-clicks `lang-ast` and chooses `Pin and swap root`. The DAG re-layouts with `lang-ast` on the left; `lang-parser` is now pinned (badge in the top bar) and a diff readout appears: `+3 nodes / -1 node / 5 shared`. The shared core is large — these two specs move together.
7. Riley clicks `Swap back to lang-parser`. The DAG re-roots. Pin-and-compare is the differentiator versus the CLI.
8. Riley closes the tab, alt-tabs to the terminal, runs `git push` with a one-line message citing the blast radius (`affects 6 specs in 2 components`).

**Friction points.**
- Default direction is Outbound per the route map, so impact analysts must toggle on entry. The toggle MUST sit in the top bar (not a menu), the keystroke (`d`) MUST cycle, and the toggled state MUST persist to `?direction=in` so Riley's deep link to a teammate sends the same view they were looking at.
- Cross-layer overlay can clutter quickly; ghost nodes must occupy a reserved gutter under each row, not float.
- Pin-and-compare's diff badge is the magic moment; if it lives in a tooltip instead of the top bar, the feature dies.
- The depth slider's redraw must animate, not snap — Riley uses the animation to track which nodes are new at each depth tier.

**Success exit.** Riley pushes the chip-flip commit confident in the blast-radius mental model they just built, having never opened a terminal for `mast graph`.

**Time budget.** Under 3 minutes from URL to git push.

**Anti-success.** Riley can't tell direct dependents from transitive, gets nervous, breaks the chip flip into three smaller PRs to be safe, and slows the parser team for a week.

### Journey 4 — Morgan, Status Board (PM tracking)

**Persona.** Morgan is the PM for the spec team, prepping Thursday's weekly status update with last week's Notion page open in another tab.

**Trigger.** Morgan opens a bookmark labeled "mast board — new specs this sprint." It points at `/board?filter=status:new` — a saved view they configured two sprints ago.

**Cold open.** A two-pane dashboard mounts. The left two-thirds is a dense virtualized table with eighteen rows pre-filtered to `status:new`; columns read `ID · Title · Status · Archetype · Rule-Pending · Inbound · Attachments · File`. The right third is a stacked bar chart up top (specs-by-status, `new` segment highlighted) and a donut chart below (attachments-by-domain). No graph canvas — Morgan never wanted one.

> **Note on v2 scope:** the right-pane summary widgets (stacked bar + donut) are a **proposed defer** to v2.1, pending the amendment to `web-frontend.mspec` R8 `summary_widget`. Under the current spec (pre-amendment) Morgan sees both panes; under the proposed amendment the right pane slips to v2.1 and Morgan's v2 session looks the same minus the chart pane. The narrative below describes the post-amendment state.

**Beats.**
1. Morgan reads the status-chip filter row: `new (18) · queued (0) · active (39) · amended (4) · retired (1)`. They click `new` off and `queued` on. Zero rows. Good — nothing is stuck waiting.
2. They re-click `new`, then sort by `Rule-Pending` descending. Two specs float to the top with seven and four pending rules. These are the "almost ready to graduate" candidates.
3. Morgan hovers the `Rule-Pending: 7` cell. A tooltip lists the seven rule IDs. They click the cell. A row-detail panel slides in showing the spec's rules grouped by chip status. They scan for "blocked" wording — there is none.
4. Morgan group-bys `archetype` from the toolbar. The table re-sections into `feature (11) · architecture (5) · convention (2)`. New architecture specs concentrate in two domains. Good for the update.
5. Morgan switches group-by to `domain` (computed from each spec's primary attached component's domain). The donut on the right re-tints to match. The `web` domain has six new specs — the frontend rewrite is generating artifacts. Useful color for Thursday.
6. Morgan clicks `Export ▾` and picks `CSV`. The browser downloads `mast-board-2026-05-20.csv` with the current filter and sort. They drop it into Notion. Thirty seconds for the export.
7. Morgan glances at the URL — it already encodes `?filter=status:new&group=domain&sort=rulePending:desc`. They overwrite their bookmark in-place. The saved-view discipline pays for itself.
8. Morgan clicks the row with seven pending rules — the Feature Card opens in a new tab. They skim to confirm the spec is genuinely close to graduation, close the tab, and return to the board to finish writing up.

**Friction points.**
- The status-chip row must show counts even for empty buckets; Morgan needs to confirm `queued = 0`, not infer it from absence.
- Group-by must re-layout, not re-fetch — any latency above 100ms makes the dashboard feel like a report builder.
- CSV export must use the current visible columns and sort, not the defaults; PMs trust exports they can preview.
- URL-encoded saved views are the entire engagement loop — if `?filter=status:new` doesn't round-trip on reload, Morgan stops bookmarking and stops returning.

**Success exit.** Morgan pastes a CSV into Notion, types three bullets about the `web` domain's spec velocity, and ships the update — without ever opening a graph or talking to an engineer.

**Time budget.** Under 5 minutes from bookmark click to status update written.

**Anti-success.** Morgan can't filter to "new this week," falls back to DM'ing the spec team lead, and the dashboard slowly stops being part of their Thursday ritual.

---

## Blueprint Mode (deferred to v3)

> **Not in v2.** This section captures the design for a future capability that turns the X-Ray from a graph viewer into an architectural pattern recognizer — what a blueprint does for a building, or a schematic does for a circuit. It is documented now because the corpus already exposes the patterns and the notation work is already done; sequencing it after the four-view MVP is the deliberate constraint per `invariant.four_views_v2`.

### Why mast is uniquely positioned for this

mast owns a typed, content-pinned, lint-validated corpus. Edges are a closed set (`DependsOn`, `Extends`, `Cites`, `References`, `Targets`, `attaches`, plus the L6 edge-types). Layers are explicit. Attachments are explicit and lint-checked. Backstage / Sourcegraph / C4 / Structurizr cannot replicate this — their diagrams are authored, which means they can drift from reality. mast's patterns are **detected from the live corpus** and cannot drift. That is a uniquely defensible product position: not "graph viewer" but "architecture coach."

### Pattern catalog

Nine canonical patterns plus two anti-patterns, all grounded in the current 60-spec corpus (counts are live, not aspirational):

| Pattern | Slug | Live instances | Detection rule |
|---|---|---|---|
| **P1 Three-phase pipeline** | `three-phase-pipeline` | 2–3 | Spec X with 3 Defines + 3 sibling specs each owning one phase, all `deps`→X (e.g. `lint-linker-phases` collect/resolve/verify) |
| **P2 Parent-catalog** | `parent-catalog` | 3–4 | Spec X whose ID is strict prefix of N child specs, all of which `Depends on` X (e.g. `lint-per-file` → `-chips`, `-extends`, `-rule-ids`) |
| **P3 Extension chain** | `extension-chain` | 2 | Walk `extends` chains of length ≥ 2 |
| **P4 Fan-out hub** | `fan-out-hub` | 3–5 | outdegree ≥ 5, ≥80% same edge-kind, all targets in same domain (e.g. `cli.Dispatch`) |
| **P5 Spec-trio** | `spec-trio` | ~15 | Spec's `Targets` partition into `{src, tests, workflow}` |
| **P6 Shared-target conflict** | `shared-target-conflict` | 6–8 | Multimap `path → [spec_id]` with cluster size ≥ 3 (e.g. `lint/src/lib.rs` claimed by 13 specs) |
| **P7 Co-citation cluster** | `co-citation-cluster` | 7–10 | Group `cites` by `(source, target)`, count ≥ 3 (e.g. `corpus-graph-unification` ↔ `data-plane`) |
| **P8 Reciprocal L6 pair** | `l6-reciprocal-pair` | 4–6 | `(u,v,kind)` and `(v,u,kind')` both present |
| **P9 Skill+hook footprint** | `skill-and-hook-footprint` | 2–4 | `Targets` matches `plugins/mast/skills/` AND `plugins/mast/hooks/` |
| **A1 Circular dependency** (anti) | `circular-dependency` | 0 today (audit value) | Closed cycle of length ≥ 2 in any single edge-kind |
| **A2 Boundary breach** (anti) | `boundary-breach` | 0 today (audit value) | L7 → L5 `Targets` without going through L6, or `attaches` chain that skips a layer |

Slugs are the canonical names — used everywhere in code, UI labels, and spec rules. Prose may use the long form for readability.

Expected total: ~50–70 distinct pattern instances across ~60 specs and ~93 components — roughly one motif per 1–1.5 specs. The corpus is too small for ML at N=60; rule-based detection with strict thresholds is the only sound register.

All detectors are O(N) or O(N log N) over `mast_store::Corpus` facets — no subgraph-isomorphism library is needed because the largest matched motif is four nodes.

### Visual notation summary

Seven stamp glyphs, all rendered with **shape and stipple only** (no additional color hue beyond the five semantic channels already in [Visual Identity](#visual-identity) — status, edge-kind, layer, accent, accent-pinned). Compact catalog:

| Stamp | Pattern | Slug | Silhouette |
|---|---|---|---|
| Pipeline-with-fallback | P1 | `three-phase-pipeline` | Horizontal bracket around three nodes with a curved dashed back-edge |
| Hub rosette | P4 | `fan-out-hub` | Central node with a thin concentric ring + faint radial sector arc behind spokes |
| Extension stack | P3 | `extension-chain` | Vertically stacked nodes with `<` chevrons in `--edge-extends` color, 1px left-side binder |
| Mirror dyad | P8 | `l6-reciprocal-pair` | Two participants enclosing a shared anchor inside a dashed kite |
| Trio card | P5 | `spec-trio` | One rounded card holding three sub-glyphs (spec / test / impl) |
| Circular-dep warning | A1 | `circular-dependency` | Double-line border with 45° hatching in low-saturation `--edge-targets` red |
| Boundary breach | A2 | `boundary-breach` | Zigzag edge crossing a lane separator with caret `^` on the separator |

Four catalog entries without a stamp (`parent-catalog`, `shared-target-conflict`, `co-citation-cluster`, `skill-and-hook-footprint`) surface as **chips** in the Blueprint right rail rather than as glyphs on the canvas — they encode counts and clusters rather than discrete silhouettes that benefit from visual notation. Full ASCII sketches for the seven stamps are reproduced in `blueprint-patterns.mspec` and promoted into this section when v3 ships. A legend panel reachable via `?` shows every active stamp with name, slug, semantic, and a live example from the current corpus.

**Three rendering modes**, default **Overlay**:

| Mode | Behavior | When |
|---|---|---|
| Off | No stamps drawn | Pat/Sam/Riley/Morgan default; doesn't interfere with v2 |
| Overlay | Translucent silhouette on top of unmodified nodes | Default when patterns mode is enabled; preserves the graph and adds signal |
| Replace | Glyph wholly substitutes the underlying nodes; click expands | Zoomed-out, printable architecture posters, screenshots |

Mode toggle persists to `localStorage` under `mast.ui.patterns`, not URL — pattern visibility is a per-user preference, not a shareable view contract.

**Design principles** (summary; full rationale at v3 amendment time):

1. Distinct silhouette before color — identifiable in greyscale at 50% zoom.
2. One pattern, one silhouette, one name. No optional modifiers that change the outline.
3. Consistent reading order matching surrounding lane/rank flow. Never rotate to fit a layout.
4. Internal structure encodes sub-attributes (status dot, hatch fill, numeric superscript) — never proliferate glyphs.
5. Density budget: ~6 stamps visible at once; lower-confidence patterns demote to annotation chips.
6. Anchored to participants' centroid so panning never separates the stamp from what it labels.
7. Patterns nest: larger bounding contour renders as background at 40% opacity, smaller/more-specific contour as foreground.
8. Notation rot defense: every match carries a content-hash of its participants; drift of >1 element since last spec touch adds a `~stale` micro-chip and demotes to Annotate.

### Journey 5 — Alex, Blueprint (principal architect audit)

**Persona.** Alex is a principal engineer six weeks in, owning next quarter's architectural roadmap. Calendar block: "60-spec audit — find the smells."

**Trigger.** Tech lead pinged: "tell me which dependencies look weird." Alex pastes `localhost:3030/blueprint`.

**Cold open.** Under 400ms the four-lane canvas mounts with glyphs overlaid: `fan-out-hub` rosettes on `cli-api-contract` and `inspector-action`, a `co-citation-cluster` ring binding `projection-schema` and `data-plane`, `parent-catalog` chips on `lint-per-file` and `cli-api-contract`. A right rail reads `12 fan-out-hub · 7 co-citation-cluster · 6 shared-target-conflict · 4 spec-trio · 3 parent-catalog · 0 circular-dependency · 0 boundary-breach`.

**Beats.**
1. The `co-citation-cluster` ring jumps out — click. `projection-schema` and `data-plane` halo with their cited-rule pairs listed in the right rail. Hover detector tooltip: "rules co-cited count ≥ 3." Feels right — these specs are tied at the rule level, not just the spec level.
2. Click `projection-schema`. 1-hop spotlight; 30+ inbound edges confirmed by eye — authority grounded in the visual.
3. Right-click detector → "show negative examples." Two near-misses highlight (specs at co-cite count of 2). Sensitivity learned in five seconds.
4. Walk `circular-dependency` — count is 0. Worth a single bullet in the audit doc: "no cycles in current corpus." Anti-pattern detectors earning their keep by ruling things out.
5. Walk `12 fan-out-hub` — Alex confirms `cli.Dispatch` and `inspector-action` are legitimate; flags three smaller hubs as candidates for review. Right-click "ignore in this corpus" on the noise ones.
6. Open `parent-catalog` panel — `lint-per-file` (4 children) and `cli-api-contract` (5 children) are clean catalog parents. Note: "two clear catalog parents; both consistent."
7. ⌘K → `export findings` → markdown drops into the audit doc.

**Friction points.**
- FP rate >20% on first glance and Alex reverts to prose. Catalog MUST be conservative — every detector ships with a threshold inspectable in tooltip.
- Detector definitions must be inspectable in-canvas; black-box labels are worse than none.
- `co-citation-cluster` and `fan-out-hub` are easy to misread as critiques of the author. Conservative thresholds (`count ≥ 3`, `outdegree ≥ 5`) protect against social damage; the criterion in the tooltip protects Alex from confidently making the wrong call.
- Pattern glyphs vs. existing edge-kind color channel hurt Pat/Sam/Riley on a shared canvas — patterns mode MUST be opt-in and default off for the other four personas.

**Success exit.** 9-bullet audit doc: two heavily co-cited core specs (`projection-schema`, `data-plane`), two clean catalog parents (`lint-per-file`, `cli-api-contract`), zero cycles, zero boundary breaches, three fan-out hubs flagged for review — exported as a `mast spec patch` script. Zero terminal time.

**Time budget.** Under 10 minutes.

**Anti-success.** 30+ findings, 60% noise, Alex closes the tab and greps `specs/*.mspec`.

### Sequenced rollout

| Wave | Scope | Spec impact |
|---|---|---|
| **v2** (the MVP) | Four-view design ships as documented. No patterns surface. | None |
| **v2.x** (additive, post-MVP) | Three conservative detectors from the canonical catalog (`fan-out-hub`, `co-citation-cluster`, `circular-dependency`) as **chips** on Feature Card headers + X-Ray nodes behind `?patterns=on`. No new view, no glyph overlay, no right rail. Hover tooltip names detector + criterion. | No amendment — chips are already a visual primitive. `blueprint-patterns.mspec` (status `new`) registers the intent. |
| **v3** (Blueprint view) | Fifth view at `/blueprint`. Full 9-pattern + 2 anti-pattern catalog. Right rail with finding counts. Overlay default + Replace + Off modes. Negative-example mode. Export findings as `mast spec patch` script. Full Journey 5. | **Amends `invariant.four_views_v2`** in `web-frontend.mspec`. Deliberate ceremony — the invariant exists precisely to gate this. |
| **v4** (user-defined) | DSL or `.mtypes` extension for corpus-tunable patterns. | Deferred indefinitely; most products never reach this. |

**Gates from v2.x → v3** (all three required):

1. At least one real architect uses the chips in a real audit and reports back qualitatively.
2. False-positive rate < 20% on mast's own corpus across the three detectors.
3. Badge click-through > 10% of Feature Card sessions over two months of use.

If any gate fails, the gentle redirect is to fold the signal into the Dependency Trail as an edge-kind filter (e.g. "show me unusually wide fan-outs from here") — respecting "help me see structure I'd otherwise miss" without committing to a surface that may not survive real audits.

### Open questions for v3

- **Threshold tunability.** Per-corpus pattern thresholds (fan-out cardinality, co-citation count) likely belong in `mast.toml` under `[patterns]`, not as hard-coded constants. Defer to v3.
- **Severity collision with lint.** P6 (shared-target cluster) overlaps with `lint-linker-verify`'s `target-conflict` warning. v3 should cross-link rather than duplicate the fact.
- **Anti-pattern voice.** A1 / A2 are warnings. v3 surfaces them UI-only; lint integration is a v4 question.
- **Architect persona validation.** Is Alex one person or a team rotation? Initial v2.x usage data answers this before v3 is filed.

---

## Open questions & follow-ups

- **"Primary" attached component.** R8 group-by uses "each spec's primary attached component's domain" but `attached_to:` is set-valued in `lang-march`. We need either a tie-break rule (first declared? alphabetic?) or a follow-up spec amendment naming a "primary" notion.
- **Charting library for v2.1 summary widgets.** The Status Board right-pane (donut + stacked bar) is deferred from v2; before it lands we must either (a) amend `tech_stack_pin` in `web-frontend.mspec` to add a charting dep (`recharts`?) or (b) commit to hand-rolling SVG inside shadcn cards. This doc presumes (b) by default — `recharts` is fine but not assumed.
- **`editor://` handler discovery.** R6 mandates the `filePath` link emit `editor://`, but no spec defines fallback. This doc commits to a 500ms detection window with copy-path fallback; the spec should be amended to capture that contract.
- **Trail "compare" diff semantics.** "Added / removed / shared" is well-defined for node sets; it is ambiguous for *edge* sets. v2 ships node-set diff only; edge-set diff is a v2.1 follow-up.
- **Pinned-set persistence across sessions.** Currently URL-only. If a v2.1 user requests "remember my pins," we'd move to `localStorage` mirror with URL override — out of v2 scope.
- **Graph "force light canvas" override.** Deferred to v3 per Visual Identity §Light/dark.
- **L5 / L8 ghost rails.** v2 renders these as empty placeholders; the schema fields are not yet defined in `projection-schema`. When L5/L8 entities land, this doc and `web-frontend.mspec` R5 both need an amendment naming what populates them.
- **Visual regression testing.** Not required for v2 day-1; captured here so the workflow is filed rather than reinvented. Recommended path is Playwright `toHaveScreenshot()` running inside the official `mcr.microsoft.com/playwright` Docker image on the Linux runner, with PNG baselines committed in-repo next to the tests — the pinned container fixes the font/SVG/canvas AA drift that would otherwise flake xyflow snapshots. GitHub has no native "approve diff" primitive; the in-PR approval flow is a `/update-snapshots` slash command (via `peter-evans/slash-command-dispatch`) that re-runs Playwright with `--update-snapshots` in the same container and pushes the regenerated PNGs as a `mast-bot` commit, matching the existing `mast-bot-automation` pattern. Argos self-hosted is the off-ramp if PNG-diff review fatigue ever becomes real; SaaS tools (Chromatic, Percy) are out because they break the no-SaaS invariant. To be filed as its own spec (working title `web-visual-regression`) when picked up.

## Spec wiring

This doc is intended to be normatively referenced from `specs/web-frontend.mspec` (v2). The planned wiring, to be filed as the v2.1 amendment:

- Add `docs/web-frontend-design.md` as a `References` entry (file-typed, since `.md` design docs aren't `.mspec`).
- Add citations from the Define entries for `xray_view`, `feature_card_view`, `dependency_trail_view`, and `status_board_view` to the corresponding sections in this doc (`Graph Visualization`, `Component Anatomy`, `User Journeys`).
- Note that visual identity (color, type, spacing, motion) is delegated to this doc and not in `tech_stack_pin`'s scope.

When that amendment lands, this doc becomes the normative source for everything functional contracts don't pin. Until then, it serves as the design north star for Wave 1 onward.

The [Blueprint Mode](#blueprint-mode-deferred-to-v3) section above is the design contract for a deferred v3 capability. It is registered in the corpus as `blueprint-patterns.mspec` (status `new`) so the work is visible in `mast list specs --status new` without committing to a wave date. The v3 amendment to `web-frontend.invariant.four_views_v2` is filed only after the three gates documented in that section pass.
