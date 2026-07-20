spec: web-frontend
title: Web frontend SPA: React rendering four views (X-Ray, Feature Card, Dependency Trail, Status Board) over the L7 plus L6 corpus -- raw SVG canvas for X-Ray , xyflow for rest
status: pending
version: 4
archetype: feature
design: docs/web-frontend-design.md

uses { component:WebFrontend } from serve-web

Depends on
  projection-schema >= 1
  serve-daemon >= 4
  corpus-graph-unification >= 1
  lang-march >= 1

Exports
  tech_stack_pin
  viz_canvas_split
  chrome_kit_shadcn
  tailwind_in_scope
  xray_view
  xray_edge_collapse
  xray_domain_anchors
  xray_pagerank_tiers
  xray_presets
  xray_same_domain_filter
  xray_edges_resolver
  feature_card_view
  spec_detail_dashboard
  dependency_trail_view
  status_board_view
  cross_view_navigation
  l7_plus_l6_from_day_one
  typescript_codegen
  build_output_for_embed
  dev_loop
  viz_state_ownership
  closed_dependency_set
  test_stack_pin
  test_pyramid
  fixture_single_source
  transport_abstraction

Define
  tech_stack_pin:
    | the closed set of frontend dependencies for v3 ; React 18 or later , Vite 5 or later , TypeScript 5 or later , TanStack Router with typed search params for client-side
    | routing , TanStack Query for data fetching , graphql-request for GraphQL transport , graphql-codegen with the typed-document-node plugin for TypeScript code generation from
    | the projection-schema SDL , reactflow (xyflow) for the non-X-Ray graph surfaces per {viz_canvas_split} -- the SpecHeroGraph inside {feature_card_view} , the
    | {dependency_trail_view} directional DAG , and the Architecture tab swimlane embedded inside {feature_card_view} , @dagrejs/dagre v3 for the seed layout pass shared by
    | {xray_view} and the xyflow surfaces , d3-force v3 as the X-Ray canvas's primary simulation per {viz_canvas_split} (not merely a relaxation pass) , d3-polygon v3 and d3-shape
    | v3 for the hull and edge path geometry on the X-Ray canvas , tailwindcss plus postcss plus autoprefixer as the CSS strategy per {tailwind_in_scope} , Radix UI primitives via
    | the shadcn-ui CLI scaffolding per {chrome_kit_shadcn} , and a small client-side state primitive (zustand) for cross-view UI state ; the set is closed at this spec's scope ;
    | new top-level frontend dependencies require an amendment to this spec or a follow-up spec ; this discipline mirrors the Rust workspace [workspace.dependencies] discipline
  viz_canvas_split:
    | the v3 architectural commitment that the frontend uses two graph-rendering canvases with a clean partition rather than a single sole library ; the {xray_view} renders
    | directly into a raw `<svg>` canvas (the XRaySvgCanvas component) because v3's hex-pinned domain anchors per {xray_domain_anchors} , continuous low-alpha rotation , and
    | PageRank-driven node sizing per {xray_pagerank_tiers} require imperative SVG control that xyflow's node-and-edge abstraction does not expose ; the {feature_card_view}
    | SpecHeroGraph , the {dependency_trail_view} directional DAG , and the {feature_card_view} Architecture tab swimlane remain on xyflow because they benefit from xyflow's
    | selection model , pan-zoom chrome , and dagre layout pipeline without needing the X-Ray canvas's primitives ; the v2 spec named xyflow as the SOLE viz library ; v3 retires
    | that claim because the X-Ray redesign required primitives xyflow did not offer ; layout helpers @dagrejs/dagre v3 , d3-force v3 , d3-polygon v3 , and d3-shape v3 are not
    | themselves rendering libraries -- they operate on plain node and edge data structures consumed by either canvas ; Cytoscape.js remains explicitly NOT used (the v1 retirement
    | carries forward)
  chrome_kit_shadcn:
    | the UI primitive library for chrome (tabs , drawer , dialog , command palette , data table , sheet , status chip , dropdown , and breadcrumbs) ; shadcn-ui is a copy-paste CLI
    | tool that scaffolds Radix-primitive-backed React components into web/src/components/ui/ as owned source code ; the components are NOT a runtime dependency in package.json's
    | dependencies list because they live as source in the web tree ; the Radix primitive packages (radix-ui-react-tabs , radix-ui-react-dialog , and the other primitives the
    | scaffolded components import) ARE runtime dependencies declared in package.json ; the chrome library exists so the four views can ship within the speed-to-demo budget without
    | hand-building accessibility-correct primitives
  tailwind_in_scope:
    | the CSS strategy commitment from v2 onward ; Tailwind CSS is in scope as the styling system because the {chrome_kit_shadcn} components use Tailwind classes for their default
    | presentation ; postcss and autoprefixer are dev-dependencies of the Tailwind toolchain ; tailwind.config.ts at the web root declares the design tokens (colors , spacing ,
    | typography) ; the v1 spec listed Tailwind as implementation discretion ; v2 promoted it to in-scope because shadcn adoption forces the choice and v3 carries that commitment
    | forward
  xray_view:
    | the default view at the URL path / ; target user is a software engineer orienting to a feature or domain (job-to-be-done -- "I just got assigned spec X -- show where it sits
    | in the system , what rules it has , what L6 components it attaches to , what other specs depend on it -- all at once") ; visual primitive is a raw SVG canvas per
    | {viz_canvas_split} ; domains are first-class L0 anchor nodes pinned in a regular hexagon per {xray_domain_anchors} , L7 spec nodes and L6 component nodes are unpinned planets
    | that orbit their dominant-domain anchor under a single global d3-force simulation , and edges between every pair of nodes collapse to one composite per ordered (from , to)
    | pair per {xray_edge_collapse} ; node sizes derive from a weighted PageRank pass per {xray_pagerank_tiers} so structurally central specs render larger than long-tail ones ;
    | key interactions are X-ray drill (click an L7 Spec to highlight its attachedComponents) , layer slicer (left-rail toggles to hide L6 or L7) , edge-kind filter (a per-EdgeKind
    | toggle rail in the LayerSlicer that hides edges of unselected kinds ; structural-backbone kinds DependsOn , Extends , attaches , and Connects are on by default while
    | long-tail kinds Cites , References , and Targets are off by default to keep the canvas legible) , preset switcher per {xray_presets} (four named lens presets that reset
    | edge-kind + layer toggles in one click) , same-domain-only toggle per {xray_same_domain_filter} (hides cross-domain edges and the layers they cross , persisted in
    | sessionStorage) , focus mode (double-click a node to enter focus -- non-neighborhood edges are hidden entirely rather than dimmed , unfocused nodes cap at 0.4 opacity , and
    | Esc clears focus) , and open-in (right-click to jump to another view) ; layout strategy is a single global d3-force simulation seeded by a one-shot dagre pass with domains
    | pinned at the L0 hex positions (no per-lane subsystem , no stacked-lane reading order) ; data shape is one root query returning Spec id title status with attachedComponents
    | domain name plus Component domain name with attachedFromSpecs id plus the unified `xrayEdges` projection per {xray_edges_resolver} ; cross-view navigation per
    | {cross_view_navigation} -- to {feature_card_view} carrying SpecId or ComponentId , to {dependency_trail_view} carrying the selected node as the trail root , to
    | {status_board_view} carrying the layer filter
  xray_edge_collapse:
    | the v3 commitment that the X-Ray canvas renders one composite edge per ordered (from , to) node pair regardless of how many EdgeKind values connect them ; the composite
    | carries a kind set (the EdgeKinds present on that pair) , a stroke weight derived from a fixed `EDGE_WEIGHTS` table summed across the present kinds , and a mid-edge chip
    | listing the initials of the kinds in canonical order ; collapsing happens at render time in pure TypeScript over the `xrayEdges` projection per {xray_edges_resolver} -- the
    | simulation still receives one link per composite , and the link force is parameterized by the summed weight ; the design rationale is that the v1 / v2 X-Ray rendered every
    | kind on every pair as a separate Bezier , producing a spider-web that the user could not parse on the full corpus ; collapsing into composites recovers legibility without
    | losing kind information (the mid-edge chip surfaces it on demand)
  xray_domain_anchors:
    | the v3 commitment that domains are promoted to first-class invisible SimNode entries at layer L0 , pinned in a regular hexagon at a fixed radius from the canvas center ; each
    | domain anchor exerts a `cluster-x` / `cluster-y` force on the L7 specs and L6 components whose `dominantDomain` matches that anchor ; the dominant domain for a spec or
    | component is computed by weighted neighbor vote -- the domain whose anchored nodes contribute the highest summed EDGE_WEIGHTS to this node's incident edges wins , with ties
    | broken by the spec's derived attachment set (`mast describe attached` , computed from `uses` imports plus component refs -- no `attached_to:` header exists in mast/3) for L7
    | specs and by `Component.domain` for L6 components ; the rationale is that the v2 X-Ray's `cluster-x` / `cluster-y` forces read their target as a per-tick centroid of the
    | domain's current members , which created a chicken-and-egg loop where the centroid both produced and consumed the cluster's position ; pinning domains kills the loop and
    | gives the layout a stable spatial frame that the eye can re-find across re-runs
  xray_pagerank_tiers:
    | the v3 commitment that node sizes on the X-Ray canvas derive from a weighted PageRank pass over the corpus graph ; the PageRank input is the same EDGE_WEIGHTS table used by
    | {xray_edge_collapse} so the structural backbone (DependsOn , Extends , attaches , Connects) dominates the rank ; PageRank scores are bucketed into a small set of tiers
    | (currently five) by quantile , and each tier maps to a node radius and a halo intensity ; the rationale is that v2's uniform-size nodes gave the user no visual cue to where
    | the centroid of the corpus sat -- in v3 the central specs render visibly larger so the eye finds them first ; the PageRank implementation is hand-rolled and inline (no
    | third-party graph-algorithm dependency) , typically under thirty lines of TypeScript ; the tier table and the quantile cutoffs are documented in `web/src/lib/pagerank.ts` and
    | `web/src/lib/tiers.ts`
  xray_presets:
    | the v3 commitment that the X-Ray sidebar exposes a fixed set of named lens presets that bulk-set the edge-kind and layer toggles in one click ; the v3 preset catalog is
    | exactly four entries -- Structure (DependsOn + Extends + attaches + Connects on , L6 + L7 visible) , Citations (Cites only , L7 only) , Domain Map (attaches + Connects only ,
    | L6 emphasized) , and Full Corpus (every EdgeKind on , L6 + L7 visible) ; the active preset is highlighted in the sidebar and any manual toggle change clears the active preset
    | back to "custom" ; the rationale is that the v2 single edge-kind toggle row required the user to reason across seven independent boolean axes to reach a useful view ; presets
    | compress that decision into one click for the common lenses while leaving the toggle rail available for ad-hoc exploration ; preset definitions live in
    | `web/src/lib/presets.ts` as a closed set ; adding a fifth preset is an amendment to this spec
  xray_same_domain_filter:
    | the v3 commitment that the X-Ray sidebar exposes a "same-domain only" boolean toggle that , when on , hides every edge whose endpoints sit in different dominant-domains and
    | dims the corresponding layers ; the toggle state persists in `sessionStorage` under the key `xray.sameDomainOnly` so a per-tab choice survives navigation between {xray_view}
    | and {feature_card_view} ; the toggle is preset-orthogonal -- switching presets does NOT reset the same-domain-only state , and toggling same-domain-only does NOT clear the
    | active preset , so the two filter axes compose ; the rationale is that the user frequently wants to scope the canvas to one domain at a time without leaving the corpus-wide
    | view , and a sticky sidebar toggle reads more naturally than a URL-encoded filter for an ephemeral lens choice
  xray_edges_resolver:
    | the v3 commitment that the X-Ray query consumes a single unified `Query.xrayEdges: [XrayEdge!]!` GraphQL field that aggregates every spec-to-spec , spec-to-component , and
    | component-to-component edge into one typed `{from , to , kind}` list ; the resolver is implemented as a `CatalogEntry` in `mast-store` (`XrayEdges` in `store/src/catalog.rs`)
    | and exposed in the schema via `schema/src/l7.rs` and `schema/src/query.rs` ; it aggregates seven EdgeKind values -- DependsOn , Extends , Cites , References , Targets at L7
    | plus attaches and Connects at the L6 boundary ; References and Targets are deduped per ordered (from , to) pair at the resolver level alongside Cites , so a many-to-many
    | shared-target file does not inflate the payload quadratically ; the rationale is that v2 X-Ray walked five per-kind GraphQL fields and stitched them client-side , which both
    | increased the wire payload and forced the client to know the EdgeKind catalog ; the unified projection makes the X-Ray client domain-agnostic with respect to which kinds
    | exist and lets the backend evolve the catalog without a frontend change
  feature_card_view:
    | the per-spec detail view at the URL path /spec/:specId ; target user is a software engineer working on or reviewing a single spec (job-to-be-done -- "what are this spec's
    | rules , their chip status , what does it cite , what targets does it own , what lints fire") ; visual primitive is a full-page card with a header (id , title , status ,
    | archetype , version , filePath , extends chain) followed by the {spec_detail_dashboard} structured surface , followed by a SpecHeroGraph that centers the spec inside a
    | focused one-hop graph (one-hop neighbors laid out by direction with edges colored by EdgeKind) , a BlockedByCallout (a green ready-to-ship pill when the transitive non-active
    | dependency closure is empty per the projection-schema blockedBy field , or an amber list of blocking dependencies otherwise) , a NeighborhoodPanel (per-EdgeKind in/out counts
    | with click-to-filter driving an edge highlight in the SpecHeroGraph) , and tabbed neighborhood detail (Rules , Inbound , Cites , Targets , Architecture) where the
    | Architecture tab embeds a small xyflow swimlane scoped to the spec's L7-to-L6 neighborhood ; the SpecHeroGraph and the Architecture tab use xyflow per {viz_canvas_split} ;
    | key interactions are rule drill (click a Rule chip to open a focused panel showing normativePrefix , chips , citedBy with content-pinned hover preview) , inbound filter
    | (group inbound edges by EdgeKind , click a count to populate the neighbor list) , neighborhood filter (click an EdgeKind count in the NeighborhoodPanel to dim non-selected
    | edges in the SpecHeroGraph) , jump-to-source (filePath link triggers an editor:// URI for local IDE deep-linking) , and open-in (jump to {xray_view} with this spec as focus
    | or {dependency_trail_view} rooted here) ; data shape is one round-trip per card returning Spec id title status archetype version filePath extends rules ruleId status
    | normativePrefix chips citedBy refCount targetCount refs targets defines invariants importers importees citedBy attachedComponents blockedBy ; cross-view navigation per
    | {cross_view_navigation} -- to {xray_view} with this SpecId as focus , to {dependency_trail_view} rooted here , to another {feature_card_view} via neighbor click , to
    | {status_board_view} filtered by this spec's status
  spec_detail_dashboard:
    | the structured dashboard surface rendered between the header and the SpecHeroGraph inside {feature_card_view} , sized for hierarchy rather than uniform tiles so the user
    | reads the page top-to-bottom in a deliberate scan order ; visual primitive is a 12-column CSS grid with three rows -- row 1 carries the identity headline as a 4-column Vitals
    | card (status dot , archetype pill , version , ready-or-blocked hint) paired with an 8-column rule-progress sparkbar (a horizontal stacked segmented bar keyed on rule status
    | with an N/M label) , row 2 is the four equal-weight 3-column scoreboard peers (rule prefix mix as a chip strip for the three normative prefixes with an accent on the
    | strictest prefix , impact counts deps and dependedOnBy and extendedBy and citedByRules with bolded accents when dependedOnBy is greater than or equal to 5 , footprint as the
    | component count plus distinct-domain count with a sample list , exports as the defines plus invariants counts with a sample list) , and row 3 splits into an 8-column anchor
    | rack (the top eight target file colon method chips with editor:// links plus an overflow indicator) and a 4-column provisional sidebar of mock widgets (Owner , Last touched ,
    | Lint health -- each carrying a visible "mock" badge and the dashed amber border treatment from {invariant.mock_widgets_marked}) ; data shape is derived from the one
    | feature-card round-trip without any second fetch -- the rules and refCount and targetCount and targets and defines and invariants fields are already on the GraphQL Spec type
    | ; the dashboard is deliberately distinct from the SpecHeroGraph beneath it (structured numeric and categorical signals here ; graph topology there) so the two surfaces answer
    | different questions on the same spec without overlap
  dependency_trail_view:
    | the impact-analysis view at the URL path /trail/:specId ; target user is a software engineer doing impact analysis or onboarding (job-to-be-done -- "if I change spec X , who
    | breaks ; if I read spec Y , what is the full transitive deps chain I need to understand first") ; visual primitive is a directional layered DAG rendered via xyflow with dagre
    | layout per {viz_canvas_split} ; root node is on the left (outbound mode) or right (inbound mode) , transitive deps stepped along the horizontal axis ; rows are rank-bands by
    | topological depth ; key interactions are direction toggle (Outbound for descendants versus Inbound for ancestors) , edge-kind filter (restrict the trail to DependsOn ,
    | Extends , References , Cites , or Targets one at a time) , depth slider (1 to N hops mirroring mast graph --depth) , cross-layer overlay (toggle that overlays
    | attachedComponents for every L7 node in the trail as ghost L6 nodes hanging off each row) , and pin-and-compare (pin a trail , swap root , diff the node sets) ; data shape is
    | repeated typed-facet calls -- root Spec id deps or Spec id importers recursed client-side bounded by depth -- with per-node payload Spec id title status only ; cross-view
    | navigation per {cross_view_navigation} -- to {feature_card_view} on any node click , to {xray_view} with the trail's full node set as the highlight scope
  status_board_view:
    | the PM view at the URL path /board ; target user is a product manager tracking feature shipment (job-to-be-done -- "which specs are new versus draft versus active ; which
    | rules are pending ; what is blocked ; how many cross-layer attachments exist per domain") ; visual primitive is a two-pane dashboard ; left pane is a virtualized sortable
    | table of specs (id , title , status chip , archetype , rule-pending count , inbound count , attached-component count , file path) ; right pane is a stacked bar+donut summary
    | (specs-by-status , rules-by-status , attachments-by-domain) ; NO graph canvas because graphs are not how PMs read status ; key interactions are group-by (status , archetype ,
    | domain via the spec's primary attached component's domain) , status filter chips (new , queued , active , amended , retired matching the CLI closed set) , row click to
    | {feature_card_view} , export (copy the current table view as CSV or JSON using the schema's JSON shape directly) , and saved views (URL-encoded filter+sort tuples so a PM can
    | bookmark a query) ; data shape is Query.specs id title status archetype rules status importers id attachedComponents domain name paginated via relay cursors ; summary rollups
    | computed client-side from the same fetch ; cross-view navigation per {cross_view_navigation} -- to {feature_card_view} by row click , to {xray_view} with the active filter
    | applied as a layer/status slicer
  cross_view_navigation:
    | the contract that every cross-view transition between {xray_view} , {feature_card_view} , {dependency_trail_view} , and {status_board_view} carries only a typed identifier
    | (SpecId , ComponentId , RuleRef , DomainId) plus an optional URL-encoded filter ; transitions are encoded as URL changes so deep links are shareable ; no ad-hoc query payload
    | crosses a view boundary ; this contract preserves the projection-schema no_field_args_other_than_id_and_cursor invariant at the navigation layer because every transition
    | resolves to a typed root query on the receiving view ; the URL search-param set includes ?focus=NodeId (the primary entity), ?pinned=NodeId,NodeId,NodeId (a comma-separated
    | set of pinned entities for compare workflows), and ?filter=key:value,key:value (a closed set of key:value pairs whose keys are limited to status , archetype , domain , and
    | layer) ; unknown filter keys are rejected per the closed verb set discipline ; the {xray_same_domain_filter} state is deliberately NOT part of this URL-encoded set because it
    | is a per-tab ephemeral lens persisted via sessionStorage rather than a shareable deep-link parameter
  l7_plus_l6_from_day_one:
    | the requirement that v3 renders both L7 (Spec , Rule , Define , Invariant) and L6 (Component , Connection , Domain) entities with cross_layer_links surfaced in {xray_view} as
    | inter-domain edges per {xray_edge_collapse} , in {dependency_trail_view} as the optional cross-layer overlay , and in {feature_card_view} as the Architecture tab ; the
    | L7-only configuration is NOT a supported v3 mode ; the frontend assumes the projection-schema schema exposes both layers per projection-schema R3 ; v3 additionally requires
    | the unified {xray_edges_resolver} projection over both layers
  typescript_codegen:
    | the build-time pipeline that consumes the projection-schema SDL dump (produced by the mast internal schema-dump subcommand) and generates TypeScript types into
    | web/src/generated/schema.ts via graphql-codegen ; the codegen runs as a pnpm script step before vite build ; the codegen output is gitignored ; the production build fails if
    | the codegen output is missing or stale
  build_output_for_embed:
    | the build artifact contract ; vite build produces web/dist/ as a flat directory tree containing index.html , assets/ , and any static files ; the serve-daemon spec embeds
    | web/dist/ via rust-embed per its R4 ; the directory structure is byte-stable across builds in the sense that file paths are deterministic ; the file contents include
    | cache-busting hashes per vite's default behavior
  dev_loop:
    | the developer experience for iterating on the frontend ; the developer runs target/release/mast-server serve --port 3030 --dev in one terminal to start the daemon with
    | development-mode GraphQL introspection enabled , and pnpm dev in the web/ directory in another terminal to start the vite dev server on a separate port ; the vite dev server
    | proxies /graphql requests to the mast daemon ; this two-terminal dev loop is the recommended workflow ; a single-command dev loop is deferred
  viz_state_ownership:
    | the architectural commitment that the rendering canvas owns the graph state inside each view ; for {feature_card_view} 's SpecHeroGraph , the {dependency_trail_view} , and
    | the Architecture tab embedded in {feature_card_view} xyflow owns the state (nodes , edges , layouts , selection) ; for {xray_view} the XRaySvgCanvas component owns the state
    | directly because the canvas is raw SVG per {viz_canvas_split} -- positions live in a React `useRef` driven by d3-force ticks , and the simulation is the single source of
    | truth for node coordinates ; React state plus zustand hold only selector inputs (filters , lens , focus and pinned node IDs , active view , active preset , same-domain-only
    | toggle) and read selection events from whichever canvas owns the current view ; there is no two-way sync between React/zustand state and canvas internal state on either
    | canvas
  closed_dependency_set:
    | the discipline that adding any new top-level npm dependency to web/package.json requires a follow-up to this spec naming the new dependency and the rationale ; transitive
    | dependencies and shadcn-scaffolded Radix primitives are not in scope of this discipline ; the closed set is the {tech_stack_pin} list plus the Radix primitive packages that
    | the shadcn-ui CLI scaffolds into web/src/components/ui/ source files
  test_stack_pin:
    | the closed set of frontend test dependencies ; vitest as the test runner for SPA component tests , jsdom as the test environment for component tests , msw as the network
    | mocking library used in both vitest plus jsdom via setupServer and Playwright via setupWorker , @playwright/test as the e2e browser test runner , and @testing-library/react
    | for component test utilities ; adding a new top-level test dependency requires an amendment to this spec or a follow-up spec ; this discipline mirrors {tech_stack_pin} and
    | {closed_dependency_set}
  test_pyramid:
    | the four-tier test shape spanning the projection schema and the SPA ; tier 1 is Rust resolver tests inside the projection-schema crate that call async-graphql Schema execute
    | directly with no HTTP and no JSON , exercising the full parse plus validate plus execute pipeline against a fixture corpus ; tier 2 is SPA component tests using vitest plus
    | jsdom plus msw where setupServer intercepts /graphql in the same JS realm so the test exercises real fetch plus JSON parsing plus the GraphQL client code path ; tier 3 is
    | @playwright/test e2e tests against the dev vite server with setupWorker injecting the same msw handler module that tier 2 uses , so tier 2 and tier 3 share fixture surface
    | and a single handler bug surfaces in both layers ; tier 4 is a small contract suite (five to ten tests) that boots target/release/mast-server serve against a fixture-seeded
    | temp corpus and asserts each msw handler's response shape matches the wire shape returned by the real daemon , catching drift between the msw handlers and the projection
    | schema ; tier 4 is the anti-drift gate that lets tier 2 and tier 3 stay fast
  fixture_single_source:
    | one TypeScript module at web/src/fixtures/corpus.ts is the only place test fixture data lives ; the msw handler module at web/src/test/handlers.ts imports from it and
    | projects fixtures into GraphQL response shapes ; the tier-4 contract-test seed script imports from it and materializes the fixture as a directory of .mspec files in a temp
    | mast root for the real daemon to boot against ; no other module in the test tree may hardcode fixture-shaped data ; this single source eliminates the canonical fixture-drift
    | trap where MSW handlers , Playwright route mocks , and daemon seed data drift apart silently
  transport_abstraction:
    | the GraphQL schema is the abstraction layer between the SPA and the data plane ; in production the schema is exposed via HTTP by the serve-web.ServeDaemon component wrapping
    | serve-web.ProjectionSchema (a thin axum handler that JSON-decodes the request and dispatches to async-graphql Schema execute) ; in tier 1 tests the same schema is built via
    | the serve-web.ProjectionSchema build_schema port and called via async-graphql Schema execute directly with no HTTP layer ; in tier 2 and tier 3 tests the schema is bypassed
    | at the network edge and msw handlers project {fixture_single_source} into response shapes that match the schema-derived TypeScript types per {typescript_codegen} ; the
    | resolver code in serve-web.GraphQLResolver is identical across all three paths because the transport is layered on top of the schema , not woven into the resolver bodies

Boundary
  in:
    | a directory tree at web/ owning the SPA source , configuration , and build pipeline ; the {tech_stack_pin} closed set of frontend dependencies including d3-polygon and
    | d3-shape added in v3 ; the {viz_canvas_split} two-canvas partition (raw SVG for {xray_view} ; xyflow for the SpecHeroGraph , {dependency_trail_view} , and the
    | {feature_card_view} Architecture tab) ; the {xray_edge_collapse} composite-edge rule ; the {xray_domain_anchors} hex-pinned L0 domain model ; the {xray_pagerank_tiers} node
    | sizing model ; the {xray_presets} closed four-preset catalog ; the {xray_same_domain_filter} sticky sidebar toggle with sessionStorage persistence ; the {xray_edges_resolver}
    | unified GraphQL projection at `Query.xrayEdges` aggregating seven EdgeKind values ; the {chrome_kit_shadcn} chrome library and {tailwind_in_scope} CSS strategy ; the four
    | view catalog {xray_view} {feature_card_view} {dependency_trail_view} and {status_board_view} ; the {spec_detail_dashboard} structured detail surface inside
    | {feature_card_view} including the SpecHeroGraph , BlockedByCallout , NeighborhoodPanel , and the mock-labeled provisional widget convention per
    | {invariant.mock_widgets_marked} ; the {cross_view_navigation} typed-ID-only transition contract ; the {l7_plus_l6_from_day_one} rendering of both layers with
    | cross_layer_links surfaced in three of the four views ; the {typescript_codegen} pipeline consuming the projection-schema SDL ; the {build_output_for_embed} contract
    | producing web/dist/ for the serve-daemon to embed ; the {dev_loop} two-terminal workflow ; the {viz_state_ownership} commitment that each canvas owns its own view's graph
    | state ; the {closed_dependency_set} discipline mirroring the workspace Cargo.toml discipline ; the {test_stack_pin} closed test dependency set ; the {test_pyramid} four-tier
    | shape spanning Rust resolver tests , msw-mocked component tests , Playwright e2e reusing msw handlers via setupWorker , and contract tests against the real
    | serve-web.ServeDaemon ; the {fixture_single_source} discipline of one TypeScript fixture module projected by msw handlers and contract-test seed scripts ; the
    | {transport_abstraction} commitment that the same resolver code runs via async-graphql Schema execute in tier 1 tests and via HTTP in production through serve-web.ServeDaemon
    | and serve-web.ProjectionSchema
  out:
    | a fifth view (any candidate beyond the four named in {xray_view} {feature_card_view} {dependency_trail_view} {status_board_view} is deferred to a follow-up amendment) ;
    | SWE-versus-PM persona toggle as a global mode (the audience is routed by destination view -- SWE uses three views , PM uses one -- with no shared persona-switch chrome) ;
    | mutation flows (writes stay on the CLI per serve-daemon queries_only_no_mutations and spec-access R8) ; authentication and identity UI per serve-daemon no_authentication_v1 ;
    | multi-corpus or multi-root selection within the SPA (the daemon's --root flag is the single source of truth for which corpus is rendered) ; mobile responsive design (v3
    | targets desktop browsers only) ; offline mode , service workers , and progressive web app installability ; theme customization beyond a light and dark mode toggle ;
    | accessibility audit and WCAG conformance (deferred to a follow-up spec) ; the choice of icon library (font-awesome , lucide , heroicons) -- this is left to implementation
    | discretion ; per-EdgeKind GraphQL fields exposed to the X-Ray client (collapsed into the unified {xray_edges_resolver} projection in v3 ; existing per-kind fields like
    | Spec.deps remain on the schema for other views but are not consumed by X-Ray) ; restoring xyflow as the X-Ray renderer (the v3 split is deliberate -- xyflow's node-and-edge
    | abstraction does not expose the imperative SVG primitives the redesign requires) ; 3D or WebGL graph rendering (out of scope -- the 2D SVG canvas is the v3 ceiling) ; sharing
    | the {xray_same_domain_filter} state via URL (it is intentionally per-tab via sessionStorage ; the URL-encoded set in {cross_view_navigation} is the closed deep-link contract)

Invariant I1.schema_is_truth [active]
  | the TypeScript types consumed by the frontend are generated from the projection-schema SDL per {typescript_codegen} ; no hand-written TypeScript shape duplicates a GraphQL
  | schema type ; the codegen output is the single source of truth for response shapes

Invariant I2.canvas_owns_graph_state [active]
  | per {viz_state_ownership} the rendering canvas owns the graph state in every view that renders a graph ; xyflow owns it in {feature_card_view} 's SpecHeroGraph ,
  | {dependency_trail_view} , and the {feature_card_view} Architecture tab ; the XRaySvgCanvas component owns it in {xray_view} ; React and zustand state hold only selector inputs
  | and read selection events from the canvas that owns the current view

Invariant I3.l7_l6_from_day_one [active]
  the frontend renders both layers per {l7_plus_l6_from_day_one} ; an L7-only build is NOT a supported configuration

Invariant I4.four_views [active]
  | the frontend ships exactly the four views named in {xray_view} , {feature_card_view} , {dependency_trail_view} , and {status_board_view} ; a fifth view is a v4 amendment ;
  | cutting a view below four is a v4 amendment ; this invariant pins the catalog as a deliverable contract

Invariant I5.no_runtime_schema_drift [active]
  | the frontend uses TypedDocumentNode-style typed queries per {typescript_codegen} ; runtime schema drift between the SDL dump and the embedded queries is caught at build time by
  | graphql-codegen and fails the production build

Invariant I6.closed_top_level_deps [active]
  | per {closed_dependency_set} the top-level npm dependency set in web/package.json is closed at this spec's scope ; CI checks the package.json dependency list against the
  | {tech_stack_pin} allowlist plus the Radix primitive packages that shadcn-ui scaffolds

Invariant I7.typed_id_navigation [active]
  | per {cross_view_navigation} every cross-view transition carries only a typed identifier plus an optional URL-encoded filter from the closed key set ; no ad-hoc query crosses a
  | view boundary ; verified by a routing-test that enumerates every cross-view link in the frontend and asserts each one resolves to a typed root query against the
  | projection-schema

Invariant I8.single_fixture_source [active]
  | per {fixture_single_source} fixture-shaped data in the test tree lives only in web/src/fixtures/corpus.ts ; msw handlers in web/src/test/handlers.ts , Playwright tests under
  | web/tests/ , and the tier-4 seed script all import from the fixture module rather than hardcoding ; hardcoded fixture data outside the fixture module fails CI

Invariant I9.transport_agnostic_resolvers [active]
  | per {transport_abstraction} the GraphQL resolver code in serve-web.GraphQLResolver runs unchanged through HTTP (production via serve-web.ServeDaemon) and async-graphql Schema
  | execute (tier 1 tests) ; the boundary is the serve-web.ProjectionSchema build_schema port , which is the single entry point into the executable schema

Invariant I10.test_stack_closed [active]
  | per {test_stack_pin} the top-level test devDependency entries in web/package.json belong to the closed set ; adding a new top-level test dependency requires an amendment to
  | this spec ; CI checks the test dep list against the {test_stack_pin} allowlist

Invariant I11.mock_widgets_marked [active]
  | any widget in {spec_detail_dashboard} (or in any other surface this spec defines) whose underlying data field is not yet present in the projection-schema today MUST carry a
  | visible "mock" label AND a distinguishing visual treatment (a dashed amber border) so a reader can tell at a glance which signals are real and which are provisional pending
  | corpus grammar amendments ; removing the badge requires the underlying field to actually exist on the GraphQL Spec type with a non-mock resolver ; the invariant exists so that
  | the dashboard can ship structural-layout work ahead of the data fields it would otherwise block on

Invariant I12.xray_edges_unified [active]
  | per {xray_edges_resolver} the X-Ray client consumes exactly one GraphQL edge field , `Query.xrayEdges` ; the v2 per-kind walk (Spec.deps + Spec.extends + Spec.citedBy +
  | Spec.outboundConnections + Spec.inboundConnections stitched client-side) is NOT used in {xray_view} ; the unified projection is the only mechanism by which the X-Ray learns
  | which edges exist

Invariant I13.xray_domain_anchored [active]
  | per {xray_domain_anchors} every L7 spec node and every L6 component node on the X-Ray canvas has a resolved dominantDomain and is bound to that domain's L0 anchor via the
  | cluster forces ; an unanchored node (no dominantDomain) is a layout bug and fails the X-Ray smoke test

Rule R1 [pending]
  Given the mast-spec workspace with serve-daemon spec landed
  Then a directory tree at web/ is created owning the SPA source , configuration , and build pipeline
    MUST directory_layout:
      | web/ contains package.json , vite.config.ts , codegen.ts , tsconfig.json , tailwind.config.ts , postcss.config.ts , components.json (the shadcn-ui CLI config) , src/ , and
      | public/ at minimum ; src/ contains main.tsx , App.tsx , views/ , components/ , components/ui/ (shadcn-scaffolded primitives) , routes/ , lib/ , and generated/
      | subdirectories
    MUST gitignore: web/dist/ , web/node_modules/ , and web/src/generated/ are gitignored ; web/src/components/ui/ is checked in as owned source per {chrome_kit_shadcn}
    MUST package_manager:
      | web/ uses pnpm as the package manager ; a pnpm-lock.yaml file is checked into the repository ; npm and yarn are NOT used because pnpm's content-addressable store and strict
      | dependency hoisting align best with the {closed_dependency_set} discipline
    MUST tsconfig_strict:
      | web/tsconfig.json sets strict to true , noUncheckedIndexedAccess to true , exactOptionalPropertyTypes to true , and noFallthroughCasesInSwitch to true ; loose TypeScript
      | modes are NOT permitted
    MUST license_header_not_required: source files in web/src/ do NOT require a license header ; the workspace-level LICENSE file covers the directory
    open: the SPA ships under web/src and realizes R1-R22 , but the spec declares no Targets and no rule carries a code anchor ; map per-rule anchors before graduating

Rule R2 [pending]
  Given the {tech_stack_pin} closed dependency set
  Then
    | web/package.json declares exactly the named top-level dependencies and no others (excluding shadcn-scaffolded Radix primitives whose acceptance is governed by
    | {closed_dependency_set})
    MUST react: react and react-dom version 18 or later are declared as dependencies
    MUST vite: vite version 5 or later and typescript version 5 or later are declared as dev-dependencies along with @vitejs/plugin-react
    MUST tanstack: @tanstack/react-router and @tanstack/react-query are declared as dependencies
    MUST graphql_client: graphql-request and graphql are declared as dependencies ; @graphql-codegen/cli and @graphql-codegen/typed-document-node are declared as dev-dependencies
    MUST viz_xyflow:
      | reactflow (the xyflow npm package) is declared as a dependency per {viz_canvas_split} for the SpecHeroGraph , {dependency_trail_view} , and the {feature_card_view}
      | Architecture tab ; cytoscape and cytoscape-cose-bilkent are NOT declared
    MUST viz_layout_and_geom:
      | @dagrejs/dagre version 3 or later , d3-force version 3 or later , d3-polygon version 3 or later , and d3-shape version 3 or later are declared as dependencies ;
      | @types/d3-force is declared as a dev-dependency ; d3-force is the primary simulation library for the X-Ray canvas per {viz_canvas_split} (not a relaxation pass on top of
      | xyflow as in v2)
    MUST chrome:
      | the shadcn-ui CLI tool is invoked at scaffolding time and is NOT a runtime dependency ; the Radix primitive packages it scaffolds (radix-ui-react-tabs ,
      | radix-ui-react-dialog , radix-ui-react-dropdown-menu , radix-ui-react-popover , radix-ui-react-tooltip , radix-ui-react-toast , and the other primitives the scaffolded
      | components import) are declared as runtime dependencies per {chrome_kit_shadcn}
    MUST tailwind: tailwindcss , postcss , autoprefixer , and the tailwindcss-animate plugin used by shadcn are declared as dev-dependencies per {tailwind_in_scope}
    MUST state_primitive: zustand is declared as a dependency for cross-view UI state per {viz_state_ownership}
    MUST closed_set:
      | no other top-level dependency is declared beyond standard React ecosystem peer dependencies (@types/react , @types/react-dom) and the Radix primitive packages scaffolded by
      | shadcn-ui ; adding a new top-level dependency requires an amendment to this spec or a follow-up spec per {closed_dependency_set}

Rule R3 [pending]
  Given the projection-schema SDL is committed at the repo root as `schema.graphql` (regenerated via `mast internal schema-dump > schema.graphql` per projection-schema R7)
  When the web frontend builds
  Then graphql-codegen consumes the committed SDL and produces TypeScript types into web/src/generated/
    MUST codegen_config:
      | web/codegen.ts is the graphql-codegen configuration file naming the SDL source and the output target ; the schema source is `process.env.MAST_SCHEMA_PATH ??
      | "../schema.graphql"` and the output is `process.env.MAST_CODEGEN_OUT ?? "./src/generated/"`
    MUST sdl_source:
      | the SDL is read from the committed `schema.graphql` at the repo root , NOT obtained by invoking the mast binary at codegen time ; this lets codegen run without a Rust build
      | (web/AGENTS.md dev loop) ; regenerating the committed SDL after a Rust schema change is the separate manual step `mast internal schema-dump > schema.graphql` , and a Bazel
      | sandbox may override the source path via `MAST_SCHEMA_PATH`
    MUST typed_document_node:
      | the codegen uses the graphql-codegen `client` preset (TypedDocumentNode-style) so that GraphQL query strings in the frontend are typed at the operation level
    MUST output_location:
      | the generated TypeScript lives under web/src/generated/ (the `client` preset emits multiple files , not a single schema.ts) ; the directory is gitignored per R1 gitignore
    MUST build_step:
      | the codegen runs as a pnpm run codegen step that is invoked by the production build script before vite build ; the dev script invokes codegen on startup and on query or SDL
      | changes via a file watcher
    MUST failure_mode: a missing or stale generated directory causes the production build to fail ; the dev server displays an inline error overlay until the codegen succeeds

Rule R4 [pending]
  Given the frontend ships the four views named in {xray_view} , {feature_card_view} , {dependency_trail_view} , and {status_board_view}
  Then the route table declares exactly four primary routes plus a not-found fallback , each mounting one view component
    MUST default_route: the URL path / renders {xray_view} as the default landing route
    MUST feature_card_route: the URL path /spec/:specId renders {feature_card_view} ; the path parameter is typed as SpecId via TanStack Router validateSearch
    MUST trail_route: the URL path /trail/:specId renders {dependency_trail_view} ; the path parameter is typed as SpecId
    MUST board_route: the URL path /board renders {status_board_view}
    MUST not_found: any unmatched path renders a not-found view with a link back to {xray_view}
    MUST search_params_typed:
      | TanStack Router validateSearch declares the typed search parameter set per {cross_view_navigation} -- ?focus=NodeId , ?pinned=NodeId,NodeId,NodeId ,
      | ?filter=key:value,key:value with key in the closed set status , archetype , domain , layer
    MUST shadcn_breadcrumbs:
      | the chrome includes a shadcn-scaffolded breadcrumb component that surfaces the current view name and the typed ID in context , so the user can copy a deep link from the URL
      | bar OR the breadcrumb chrome
    MUST cross_view_links_typed:
      | every cross-view link in any view body resolves to a route navigation with a typed ID per {cross_view_navigation} ; verified by invariant.typed_id_navigation

Rule R5 [pending]
  Given {xray_view} is the default route
  Then the view renders the corpus into a raw SVG canvas (the XRaySvgCanvas component) driven by a single global d3-force simulation
    MUST raw_svg:
      | the X-Ray canvas mounts a `<svg>` element directly (no xyflow wrapper) per {viz_canvas_split} ; pan and zoom are implemented as transform updates on an inner `<g>` ; node
      | positions live in a `useRef` map driven by simulation ticks
    MUST single_sim:
      | exactly one d3-force simulation governs the canvas ; there are no per-lane or per-layer sub-simulations ; the simulation runs at a low alpha target so the layout breathes
      | rather than freezing
    MUST domain_anchors:
      | domains are L0 SimNode entries pinned in a regular hexagon per {xray_domain_anchors} ; cluster-x and cluster-y forces tether L7 specs and L6 components to their
      | dominantDomain anchor
    MUST composite_edges: edges are rendered one per ordered (from , to) pair per {xray_edge_collapse} ; mid-edge chips surface the EdgeKind initials in canonical order
    MUST tiered_nodes: node sizes derive from a weighted PageRank pass per {xray_pagerank_tiers}
    MUST xray_drill: clicking an L7 Spec node highlights its attachedComponents and dims unrelated nodes per the X-ray drill interaction
    MUST layer_slicer: a left-rail toggle hides any layer ; when a layer is hidden every edge whose source or target sits in that layer is also hidden
    MUST focus_mode:
      | double-clicking a node hides every edge whose source and target are both outside its 1-hop neighborhood across the canvas , and caps unfocused-node opacity at 0.4 ; Esc
      | clears focus in a single frame
    MUST node_style_by_kind:
      | node style keys on data.kind and data.layer ; NodeKind Spec renders as an orb (circle with halo) , NodeKind Component renders as a hexagon , NodeKind Domain (the L0 anchor)
      | is invisible by default with the halo rendering as the visible cue
    MUST chrome_command_palette: a shadcn-scaffolded command palette is mounted in {xray_view} for keyboard navigation (paste a spec ID , jump to it)

Rule R6 [pending]
  Given {feature_card_view} renders one spec at a time
  Then the view shows a header and five tabs (Rules , Inbound , Cites , Targets , Architecture)
    MUST header: the header includes id , title , status , archetype , version , filePath (linked via editor:// URI for local IDE deep-linking) , and the extends chain
    MUST rules_tab:
      | the Rules tab lists every Rule with its R-number , status chip (new , queued , active , amended , retired) , normativePrefix , and chips in the existing lint-per-file-chips
      | visual style for continuity with the CLI
    MUST inbound_tab: the Inbound tab groups inbound edges by EdgeKind ; each group shows a count and a clickable list of neighbors
    MUST cites_tab: the Cites tab lists every Rule citation with content-pinned hover preview per the cites spec
    MUST targets_tab: the Targets tab lists every Target by file path with a link to the spec that owns it
    MUST architecture_tab:
      | the Architecture tab embeds a small xyflow swimlane scoped to the spec's L7-to-L6 neighborhood (the extends chain plus the attached L6 components) per
      | {l7_plus_l6_from_day_one} and per {viz_canvas_split}
    MUST close_returns_to_xray: a close affordance returns the user to {xray_view} with this spec set as ?focus= via {cross_view_navigation}

Rule R7 [pending]
  Given {dependency_trail_view} renders the transitive deps chain rooted at one spec
  Then the view shows a directional layered DAG with depth and edge-kind controls rendered via xyflow per {viz_canvas_split}
    MUST direction_toggle: a top-bar toggle switches between Outbound (descendants reachable from the root) and Inbound (ancestors that reach the root)
    MUST edge_kind_filter:
      | a dropdown restricts the trail to one EdgeKind at a time per the no_field_args_other_than_id_and_cursor invariant ; the closed set is DependsOn , Extends , References ,
      | Cites , Targets
    MUST depth_slider: a slider sets the depth from 1 to N hops ; the default is 3 ; the maximum is corpus-bounded
    MUST cross_layer_overlay:
      | a toggle overlays attachedComponents for every L7 node in the trail as ghost L6 nodes hanging off each row ; the overlay is off by default to keep the trail readable
    MUST pin_and_compare:
      | a pin affordance saves the current trail to a session-scoped pin set ; swapping the root and pinning a second trail allows visual diff of the two node sets via
      | shadcn-scaffolded chrome
    MUST dagre_layout: xyflow's dagre layout is used as the sole layout for the trail ; left-to-right for Outbound , right-to-left for Inbound

Rule R8 [pending]
  Given {status_board_view} renders the PM dashboard
  Then the view shows a two-pane dashboard with a virtualized sortable table on the left and a summary widget on the right
    MUST table_columns: the table columns are id , title , status chip , archetype , rule-pending count , inbound count , attached-component count , and filePath
    MUST sortable: every column is sortable client-side after the paginated fetch resolves
    MUST group_by: a group-by selector switches between status , archetype , and domain (via the spec's primary attached component's domain)
    MUST status_filter_chips: status filter chips match the CLI closed set (new , queued , active , amended , retired) ; selecting a chip filters the table
    MUST summary_widget:
      | the right pane renders a stacked-bar plus donut summary (specs-by-status , rules-by-status , attachments-by-domain) computed client-side from the table fetch
    MUST row_to_feature_card: clicking a row navigates to {feature_card_view} for that spec per {cross_view_navigation}
    MUST export:
      | a top-bar action copies the current table view as CSV or JSON ; the JSON shape is the schema-derived shape per projection-schema invariant.schema_is_published_contract
    MUST saved_views: a top-bar action copies the current URL (with all filter and sort state encoded as search params) to the clipboard for sharing
    MUST no_graph_canvas:
      | {status_board_view} does NOT mount any graph canvas (neither xyflow nor SVG) ; the v2 amendment chose tabular plus chart presentation for the PM workflow because PMs read
      | status , not graphs , and v3 carries that forward

Rule R9 [pending]
  Given the {dev_loop} two-terminal workflow
  Then the vite dev server proxies GraphQL requests to the mast daemon
    MUST proxy_config: web/vite.config.ts declares a server.proxy entry mapping /graphql to http://localhost:3030 (the default --port for serve-daemon)
    MUST port_env:
      | the proxy target reads the environment variable MAST_DAEMON_URL if set , falling back to http://localhost:3030 ; this lets developers run the daemon on a different port
    MUST hmr: vite hot module reload works for any source change under web/src/ ; the GraphQL query strings re-typecheck via codegen on save
    MUST schema_watch:
      | graphql-codegen runs in watch mode in the dev script , re-generating types on changes to the SDL output ; the developer re-runs mast internal schema-dump manually when the
      | Rust schema crate changes ; an automated watcher on the schema crate is deferred to a follow-up

Rule R10 [pending]
  Given the {build_output_for_embed} contract producing web/dist/ for the serve-daemon to embed
  When pnpm build runs in web/
  Then vite build produces a flat directory tree at web/dist/ ready for rust-embed inclusion
    MUST output_dir: vite is configured with build.outDir set to dist ; the directory is created relative to web/
    MUST index_html: the build produces web/dist/index.html as the SPA entry point
    MUST assets_subdir: hashed JavaScript and CSS bundles live under web/dist/assets/ per vite's default behavior
    MUST cache_busting: filename hashes are enabled per vite default ; the index.html references the hashed asset filenames
    MUST deterministic:
      | two builds of the same source tree produce byte-identical web/dist/ outputs ; verified by a build-and-diff script in ci scripts ; the determinism contract permits vite to
      | control filename hash generation as long as inputs are stable
    MUST embed_handoff:
      | the serve-daemon embedded_assets contract per serve-daemon R4 includes web/dist/ at build time ; if web/dist/ is missing the serve-daemon falls back to the placeholder per
      | serve-daemon R4 missing_dist_warning

Rule R11 [pending]
  Given the {cross_view_navigation} typed-ID-only transition contract
  Then every cross-view link in any view body resolves to a route navigation with a typed identifier plus an optional URL-encoded filter from the closed key set
    MUST typed_id_only: cross-view links carry only SpecId , ComponentId , RuleRef , or DomainId path parameters ; no opaque-bytes payload , no JSON blob , no encoded query
    MUST closed_filter_keys: the ?filter= search parameter accepts only key:value pairs whose keys are status , archetype , domain , or layer ; unknown keys are rejected on parse
    MUST focus_param: the ?focus=NodeId search parameter names the primary entity in context ; views that consume focus highlight or scroll-to the focused node on mount
    MUST pinned_set:
      | the ?pinned=NodeId,NodeId,NodeId search parameter is a comma-separated set for compare workflows ; pinned entities render with a pin indicator in any view that displays
      | them
    MUST routing_test:
      | web/src/routes has a snapshot test that enumerates every cross-view link in the source tree and asserts each one resolves to a typed root query against the
      | projection-schema ; the test fails the CI if a link emits an untyped payload

Rule R12 [pending]
  Given the {test_pyramid} four-tier shape and the {test_stack_pin} closed test dependency set
  Then test infrastructure ships per tier with the deps named in {test_stack_pin}
    MUST tier_1_rust:
      | tier 1 lives in the projection-schema Rust crate as cargo test targets ; each test builds a serve-web.ProjectionSchema with a fixture corpus and calls async_graphql Schema
      | execute directly ; no HTTP server is started ; no JSON serialization occurs ; sub-millisecond per test on a warm runner
    MUST tier_2_component:
      | tier 2 lives under web/ as vitest test files ; vitest config sets the test environment to jsdom and registers msw setupServer in a global setup hook ; the msw handler
      | module at web/src/test/handlers.ts imports from web/src/fixtures/corpus.ts per {fixture_single_source} ; component tests exercise real fetch plus JSON parsing plus the
      | GraphQL client code path
    MUST tier_3_e2e:
      | tier 3 lives under web/tests/ as @playwright/test files ; the Playwright config starts the vite dev server via the webServer option ; an msw setupWorker is injected into
      | the browser page so tier 2 and tier 3 reuse the same handler module at web/src/test/handlers.ts ; a single handler bug surfaces in both layers
    MUST tier_4_contract:
      | tier 4 lives under web/tests/contract/ ; each contract test spawns target/release/mast-server serve --port <free> against a temp mast root seeded from
      | web/src/fixtures/corpus.ts via the seed script ; the test asserts each msw handler's response shape matches the wire shape returned by the real daemon ; tier 4 is the
      | anti-drift gate ; tier 4 is required to be at least five tests and at most ten tests
    MUST test_deps_closed:
      | web/package.json's top-level devDependency entries that are test-related belong to {test_stack_pin} ; adding a new top-level test dep requires an amendment per
      | {test_stack_pin}

Rule R13 [pending]
  Given the {fixture_single_source} discipline
  Then a single TypeScript fixture module is the only source of test data across all four tiers
    MUST fixture_location: the fixture module lives at web/src/fixtures/corpus.ts and exports a default corpus value typed via the schema-derived types per {typescript_codegen}
    MUST no_inline:
      | msw handlers in web/src/test/handlers.ts , Playwright tests under web/tests/ , and any vitest test file that needs fixture-shaped data MUST import from
      | web/src/fixtures/corpus.ts ; hardcoded fixture-shaped data outside the fixture module is flagged by a lint rule and fails CI
    MUST seed_for_contract:
      | tier 4 contract tests use a seed script at web/tests/contract/seed.ts that projects the TypeScript fixture into a temp directory of .mspec files and boots
      | target/release/mast-server serve against it ; the seed script is the only path from the TS fixture to a real mast corpus

Rule R14 [pending]
  Given {xray_view} renders the corpus into a single global d3-force canvas
  Then
    | the LayerSlicer left rail exposes a per-EdgeKind toggle row separate from the per-Layer toggle row , a preset switcher per {xray_presets} , and a same-domain-only toggle per
    | {xray_same_domain_filter} , and focus mode hides edges outside the focused node's 1-hop neighborhood entirely
    MUST default_kinds_on: the structural-backbone EdgeKinds DependsOn , Extends , attaches , and Connects MUST be on by default
    MUST default_kinds_off: the long-tail EdgeKinds Cites , References , and Targets MUST be off by default to keep the canvas legible on first paint
    MUST kind_toggle_persists: a toggle change persists in URL search params under the closed key set so a shared link reproduces the same edge-kind filter
    MUST focus_hides_non_neighborhood:
      | double-clicking a node enters focus mode , and edges whose source and target are both outside the 1-hop neighborhood of the focused node MUST be hidden entirely (display
      | none) rather than dimmed
    MUST focus_unfocused_opacity: nodes outside the focused neighborhood MUST render at no more than 0.4 opacity globally
    MUST esc_clears_focus: pressing Esc while focus mode is active MUST clear focus and restore the un-focused render in a single frame

Rule R15 [pending]
  Given {feature_card_view} renders one spec at a time
  Then the view body inserts a SpecHeroGraph and a BlockedByCallout and a NeighborhoodPanel above the existing tabbed neighborhood detail
    MUST hero_graph_center: the SpecHeroGraph MUST render the current spec node at the visual center of the focused graph
    MUST hero_graph_one_hop:
      | the SpecHeroGraph MUST render only one-hop neighbors of the current spec , laid out by edge direction (inbound neighbors on one side , outbound neighbors on the other)
    MUST hero_edges_colored_by_kind:
      | edges in the SpecHeroGraph MUST be colored by EdgeKind using the same color mapping that {xray_view} uses , so a user moving between the two views recognizes the same
      | EdgeKind by color
    MUST blocked_by_ready: the BlockedByCallout MUST render a green ready-to-ship pill when the projection-schema Spec.blockedBy field resolves to an empty list
    MUST blocked_by_list: the BlockedByCallout MUST render an amber list of blocking specs (id plus current status) when Spec.blockedBy is non-empty
    MUST neighborhood_panel_counts:
      | the NeighborhoodPanel MUST show one row per EdgeKind with an inbound count and an outbound count derived from the SpecNeighborhood query without a second round-trip
    MUST neighborhood_panel_filters_hero:
      | clicking an EdgeKind count in the NeighborhoodPanel MUST dim non-selected edges in the SpecHeroGraph so the user can isolate one EdgeKind visually without leaving the page

Rule R16 [pending]
  Given {spec_detail_dashboard} renders inside {feature_card_view} between the header and the SpecHeroGraph
  Then the dashboard MUST occupy a 12-column three-row CSS grid sized for hierarchy rather than uniform tiles
    MUST row_1_vitals_and_progress: row 1 MUST place a Vitals card spanning 4 columns alongside a rule-progress sparkbar spanning 8 columns
    MUST row_2_scoreboard_peers:
      | row 2 MUST place four equal-weight peers each spanning 3 columns -- rule prefix mix , impact , footprint , and exports -- in that left-to-right order
    MUST row_3_anchors_and_mocks: row 3 MUST place a target file:method anchor rack spanning 8 columns alongside a stacked column of provisional mock widgets spanning 4 columns
    MUST mock_widgets_visual:
      | every widget in the row-3 mock column MUST carry the visual treatment from {invariant.mock_widgets_marked} -- a visible "mock" badge AND a dashed amber border
    MUST grid_no_overlap_with_hero:
      | the dashboard MUST NOT render any graph canvas of its own ; the SpecHeroGraph beneath it owns the graph-topology surface so the two zones answer different questions on the
      | same spec
    MUST single_round_trip: the dashboard MUST derive every real widget from the one feature-card SpecNeighborhood round-trip , without issuing a second fetch

Rule R17 [pending]
  Given {xray_view} consumes the unified {xray_edges_resolver} projection
  Then the X-Ray canvas renders one composite edge per ordered (from , to) node pair regardless of how many EdgeKind values connect that pair
    MUST one_link_per_pair: at most one rendered edge element exists between any ordered (from , to) node pair on the X-Ray canvas
    MUST kind_set_preserved: the composite edge's data carries a Set<EdgeKind> enumerating every kind present on the pair ; the set is reachable for styling and chip rendering
    MUST weight_sum:
      | the composite edge's stroke weight derives from `Math.sum(EDGE_WEIGHTS[kind] for kind in kindSet)` so structural-backbone composites read thicker than long-tail ones
    MUST mid_edge_chip:
      | a mid-edge chip MUST surface the EdgeKind initials in canonical order (matching `KIND_ORDER` in `web/src/lib/edgeKinds.ts`) so a reader can recover the kind set without
      | hover
    MUST sim_one_link_per_pair:
      | the d3-force simulation MUST receive one link object per composite , not one per (from , to , kind) triple , so the link force is parameterized by the summed weight and the
      | layout does not over-attract along multi-kind pairs

Rule R18 [pending]
  Given {xray_view} renders into a single global d3-force canvas
  Then
    | every domain in the corpus is promoted to an L0 SimNode pinned in a regular hexagon and every L7 spec node and L6 component node is bound to its dominantDomain anchor via
    | cluster forces
    MUST hex_pinning:
      | domains are placed at fixed positions on a regular hexagon (radius set in `web/src/lib/xrayLayout.ts` as `ANCHOR_R`) and their `fx` and `fy` are set so d3-force treats them
      | as immovable
    MUST cluster_forces:
      | each L7 and L6 node receives `cluster-x` and `cluster-y` forces whose target is the position of its dominantDomain anchor ; the force strength is calibrated so the anchor
      | frame reads clearly without compressing edges into the centroid
    MUST dominant_resolution:
      | dominantDomain for an L7 spec resolves via weighted neighbor vote over the composite edges incident on the spec , with the spec's derived attachment set (the L6 components
      | surfaced by `mast describe attached` , computed from `uses` imports plus component refs in rule chips and text -- there is no `attached_to:` header in mast/3) used as a
      | tiebreaker ; dominantDomain for an L6 component is the component's declared `Component.domain` field
    MUST l0_invisible_default:
      | L0 anchor nodes are NOT rendered as glyphs by default ; the visible cue is the domain's halo and label rendered from the union of its members' positions
    MUST no_centroid_loop:
      | the X-Ray canvas MUST NOT recompute domain positions from per-tick member centroids ; the v2 chicken-and-egg loop where centroids both produced and consumed cluster
      | positions is explicitly retired in v3

Rule R19 [pending]
  Given {xray_view} sizes nodes by structural centrality
  Then node sizes derive from a weighted PageRank pass over the corpus graph using the same EDGE_WEIGHTS table as {xray_edge_collapse}
    MUST pagerank_inline:
      | the PageRank implementation lives inline in `web/src/lib/pagerank.ts` (no third-party graph-algorithm dependency) and is bounded in size at this spec's scope
    MUST weighted_edges:
      | the PageRank input is the weighted composite edge set ; the EDGE_WEIGHTS table is the single source of truth for both PageRank input and {xray_edge_collapse} stroke weights
    MUST tier_quantiles: PageRank scores bucket into a closed set of tiers (currently five) defined by quantile cutoffs in `web/src/lib/tiers.ts`
    MUST tier_to_radius: each tier maps deterministically to a node radius and a halo intensity so the visual gradient across the canvas is monotonic in PageRank score

Rule R20 [pending]
  Given {xray_view} exposes a preset switcher per {xray_presets}
  Then the sidebar declares exactly four named lens presets and any toggle change reverts the active preset back to a custom state
    MUST preset_catalog:
      | the v3 preset catalog is closed at four entries , defined in `web/src/lib/presets.ts`: - Structure : DependsOn + Extends + attaches + Connects on ; L6 + L7 visible -
      | Citations : Cites only ; L7 only - Domain Map : attaches + Connects only ; L6 emphasized - Full Corpus : every EdgeKind on ; L6 + L7 visible
    MUST one_click_apply: selecting a preset MUST apply its EdgeKind + Layer toggle set in one click and highlight the chosen preset
    MUST manual_clears_active:
      | any manual edge-kind or layer toggle change after a preset is active MUST clear the active preset back to "custom" so the highlighted preset accurately reflects the current
      | toggle state
    MUST orthogonal_to_same_domain:
      | per {xray_same_domain_filter} switching presets MUST NOT reset the same-domain-only toggle , and toggling same-domain-only MUST NOT clear the active preset ; the two axes
      | compose
    MUST add_preset_requires_amendment: adding a fifth preset is an amendment to this spec ; the catalog is intentionally closed to keep the sidebar legible

Rule R21 [pending]
  Given {xray_view} exposes the {xray_same_domain_filter} toggle
  Then the toggle is a single boolean in the sidebar that hides every cross-domain composite edge and dims the corresponding layers when on
    MUST sidebar_placement: the toggle is rendered in the sidebar adjacent to the preset switcher
    MUST hide_cross_domain:
      | when on , every composite edge whose endpoints have different dominantDomain values MUST be hidden ; the simulation continues to apply its link force only over the visible
      | composites so the layout reflows
    MUST sessionstorage_key:
      | the toggle state persists under the sessionStorage key `xray.sameDomainOnly` (string-encoded `"true"` / `"false"`) so the per-tab choice survives route navigation
    MUST sessionstorage_guards:
      | the read and write of sessionStorage MUST be guarded for non-browser contexts (typeof window check plus try/catch) so the toggle initializer never throws in SSR , vitest
      | jsdom , or storage-blocked contexts
    MUST not_in_url:
      | the toggle state MUST NOT be encoded in the URL search-param set defined by {cross_view_navigation} ; per the cross_view_navigation rationale the same-domain-only lens is
      | per-tab ephemeral , not a shareable deep-link parameter

Rule R22 [pending]
  Given the X-Ray query needs the full spec-to-spec , spec-to-component , and component-to-component edge set
  Then
    | the projection schema exposes exactly one unified edge field named `Query.xrayEdges` returning a non-null list of non-null `XrayEdge` , and the X-Ray client consumes it as
    | the sole edge source
    MUST resolver_location:
      | the resolver lives as a `CatalogEntry` named `XrayEdges` in `store/src/catalog.rs` and is wired into the schema via `schema/src/l7.rs` (the `XrayEdge` GraphQL object) and
      | `schema/src/query.rs` (the `Query.xrayEdges` field)
    MUST kind_aggregation:
      | the resolver aggregates seven EdgeKind values into one flat list of `XrayEdge { from , to , kind }`: - DependsOn : spec -> spec - Extends : spec -> spec (child extends
      | parent) - Cites : spec -> spec (deduped per ordered (from , to) pair) - References : spec -> spec (deduped per ordered (from , to) pair) - Targets : spec -> spec (deduped
      | per ordered (from , to) pair) - attaches : spec -> component (cross-layer link) - Connects : component -> component (directed per Connection declaration)
    MUST self_edges_dropped: edges where `from == to` MUST be dropped at the resolver
    MUST refs_targets_deduped:
      | References and Targets MUST be deduped per ordered (from , to) pair alongside Cites , so a many-to-many shared-target file does not inflate the payload quadratically
    MUST client_is_kind_agnostic:
      | the X-Ray client MUST NOT walk per-kind GraphQL fields (Spec.deps , Spec.extends , Spec.citedBy , Spec.outboundConnections , Spec.inboundConnections) to learn which edges
      | exist in {xray_view} ; the unified {xray_edges_resolver} projection is the sole edge source ; per-kind fields remain on the schema for other views per Boundary out
    MUST component_id_format:
      | component IDs in the projection use the dotted `<domain-id>/<component-name>` form so the X-Ray client can resolve them against the same node ID set used for L6 nodes
