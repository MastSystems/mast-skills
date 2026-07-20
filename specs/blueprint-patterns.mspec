spec: blueprint-patterns
title: Blueprint mode: canonical pattern detection in the inspect crate and visual notation overlay in the web frontend for expert architectural review
status: active
version: 1
archetype: feature
phase: building

uses { component:ProjectionSchema, component:WebFrontend } from serve-web
uses { component:List } from cli

Targets
  $detect_all @file=inspect/src/patterns.rs#detect_all

Depends on
  web-frontend >= 2
  data-plane >= 3
  corpus-graph-unification >= 1
  projection-schema >= 5

Exports
  pattern_catalog
  detection_in_inspect
  visual_notation_overlay
  sequenced_rollout
  architect_persona

Define
  pattern_catalog:
    | the closed set of canonical structural motifs the corpus exposes ; the shipped catalog is fifteen detectors with canonical kebab-case slugs (three-phase-pipeline ,
    | parent-catalog , extension-chain , fan-out-hub , spec-trio , shared-target-conflict , co-citation-cluster , l6-reciprocal-pair , skill-and-hook-footprint , articulation-point
    | , target-coverage-gap , component-type-gravity , cross-domain-fan-in , edge-type-monotony , l6-sink-cluster) plus two anti-pattern detectors (circular-dependency ,
    | boundary-breach) ; the `PatternKind` enum in the inspect export crate is the closed encoding ; slugs are the canonical names and prose may use the long form for readability ;
    | the catalog is closed at this spec's scope ; adding a detector requires an amendment to this spec or a follow-up spec
  detection_in_inspect:
    | detection lives in inspect/src/patterns.rs per the inspect crate's contract as pure functions over mast_store::Corpus ; every detector is O(N) or O(N log N) over Corpus
    | facets with at most a two-or-three hop walk ; no subgraph-isomorphism library is introduced because the largest matched motif is four nodes ; no third-party dependencies are
    | added to inspect
  visual_notation_overlay:
    | visual notation uses shape and stipple only and never an additional color hue beyond the five semantic channels already declared in docs/web-frontend-design.md (status ,
    | edge-kind , layer , accent , accent-pinned) ; the catalog of seven stamps documented in docs/web-frontend-design.md Blueprint Mode section is the visual contract ; four
    | detectors without a stamp (parent-catalog , shared-target-conflict , co-citation-cluster , skill-and-hook-footprint) surface as chips in the Blueprint right rail rather than
    | as glyphs ; three rendering modes exist (off , overlay , replace) with overlay as default ; the mode toggle persists to localStorage under mast.ui.patterns and is not part of
    | the shareable URL contract because pattern visibility is a per-user preference
  sequenced_rollout:
    | pattern recognition lands in three waves ; v2.x ships three conservative detectors from the canonical catalog (fan-out-hub , co-citation-cluster , circular-dependency) as
    | chips on existing Feature Card headers and X-Ray nodes behind a query parameter , additive , with no amendment to web-frontend invariant.four_views_v2 ; v3 amends
    | web-frontend invariant.four_views_v2 to introduce a fifth blueprint view with the full catalog rail and glyph overlay ; v4 considers user-defined patterns via DSL but is
    | deferred indefinitely
  architect_persona:
    | the fifth user persona Alex documented in docs/web-frontend-design.md Journey 5 ; principal architect performing a system audit ; ten-minute time budget ; success exit is a
    | nine-bullet audit document exported as a mast spec patch script ; the persona is validated in v2.x usage data before the v3 amendment is filed

Boundary
  in:
    | the inspect/src/patterns.rs module owning the fifteen detectors and two anti-pattern detectors per {detection_in_inspect} ; the projection-schema fields exposing the
    | projected PatternMatch fields (kind , participants , summary , confidence -- the `is_anti_pattern` classifier is internal to the inspect crate and is deliberately not
    | projected) and the PatternMatch and PatternKind types plus a corpus.patterns root resolver ; the mast list patterns CLI subcommand ; the v2.x chip increment on Feature Card
    | and X-Ray nodes per {sequenced_rollout} ; the docs/web-frontend-design.md Blueprint Mode section as the visual contract per {visual_notation_overlay} ; the gates from v2.x to
    | v3 documented in the design doc (architect usage , false-positive rate under twenty percent , badge click-through over ten percent)
  out:
    | subgraph-isomorphism libraries (every motif fits within facet walks per {detection_in_inspect}) ; ML or unsupervised clustering (the corpus is orders of magnitude too small)
    | ; user-defined patterns (deferred to v4 per {sequenced_rollout}) ; the fifth blueprint view itself (requires v3 amendment to web-frontend invariant.four_views_v2) ; runtime
    | pattern authoring or tuning (patterns are code not data in v1) ; per-corpus threshold configuration in mast.toml (deferred to v3) ; lint integration of the two anti-pattern
    | detectors (UI-only in v3 , lint integration considered in v4)

Invariant I1.detection_pure [active]
  | detection is implemented as pure functions over mast_store::Corpus per the inspect crate's contract per {detection_in_inspect} ; no filesystem access , no mutation , no
  | third-party dependencies introduced to the inspect crate

Invariant I2.shape_and_stipple_only [active]
  | visual notation uses shape and stipple only per {visual_notation_overlay} ; no additional color hue is added to the design tokens defined in docs/web-frontend-design.md beyond
  | the five semantic channels already declared for status edge-kind layer accent and accent-pinned

Invariant I3.amendment_gated [active]
  | the fifth blueprint view is gated behind a v3 amendment to web-frontend invariant.four_views_v2 per {sequenced_rollout} ; v2.x ships only as chips on existing views and
  | surfaces no new top-level route

Invariant I4.detected_not_authored [active]
  | patterns are detected from the live corpus not authored by a human editor per {detection_in_inspect} ; the corpus is the single source of truth and detected patterns cannot
  | drift from it the way authored C4 or Structurizr diagrams can

Rule R1 [active $detect_all]
  Given the mast-spec workspace with the inspect crate as the home for pure functions over mast_store::Corpus
  Then pattern detection is added as a new module inspect/src/patterns.rs per {detection_in_inspect}
    MUST inspect_placement:
      | the detection code lives at inspect/src/patterns.rs and is exposed through the inspect crate's public API ; no separate mast-patterns crate is introduced in v1
    MUST no_new_deps: no third-party dependencies are added to inspect/Cargo.toml in v1 ; detection uses only mast_store::Corpus facets and the standard library
    MUST big_o_bound:
      | every detector runs in O(N) or O(N log N) over Corpus rows where N is the total entity count ; the existing five-hundred-millisecond mast lint check performance floor
      | remains under-budget after the patterns module lands

Rule R2 [pending]
  Given the {pattern_catalog} closed set of fifteen detectors plus two anti-pattern detectors
  Then the shipped catalog is exactly that set and no more
    MUST seventeen_variants:
      | the PatternKind enum carries exactly the seventeen variants enumerated in {pattern_catalog} and `is_anti_pattern` returns true for exactly circular-dependency and
      | boundary-breach ; the kebab-case slugs are the canonical identifiers used in code , UI , and other spec rules
    MUST closed_set:
      | adding a detector requires an amendment to this spec or a follow-up spec ; the amendment must name the missed instance type and the live count expected on the mast-spec
      | corpus
    MUST grounded_in_corpus:
      | each detector ships with a smoke test that asserts at least one live instance fires on the mast-spec corpus today (anti-pattern detectors assert a pinned expected count ,
      | which may be zero) ; the detector is grounded in a real motif not a textbook abstraction
    open: no pattern smoke tests exist yet (inspect/tests has zero pattern coverage) ; add them and demote dead detectors before this rule graduates
    open: three-phase-pipeline and extension-chain currently fire zero live matches on the mast-spec corpus

Rule R3 [pending]
  Given the {visual_notation_overlay} commitment that notation uses shape and stipple only
  Then the seven visual stamps defined in docs/web-frontend-design.md Blueprint Mode section are the visual contract
    MUST no_additional_color:
      | no additional color hue is introduced beyond the five semantic channels (status , edge-kind , layer , accent , accent-pinned) per {visual_notation_overlay}
    MUST localstorage_persistence:
      | the patterns mode toggle (off , overlay , replace) persists to localStorage under mast.ui.patterns ; URL search params are unaffected because pattern visibility is per-user
      | not part of the shareable view contract
    MUST overlay_default: when patterns mode is enabled , overlay is the default rendering mode per {visual_notation_overlay}
    MUST chips_for_unsketched:
      | the four detectors without a stamp (parent-catalog , shared-target-conflict , co-citation-cluster , skill-and-hook-footprint) surface as chips in the Blueprint right rail
      | rather than as canvas glyphs
    open: the six detectors added after the original nine-plus-two catalog have no stamp-or-chip assignment in docs/web-frontend-design.md ; assign before the v3 view ships

Rule R4 [pending]
  Given the {sequenced_rollout} v2.x increment shipping three conservative detectors as chips
  Then the v2.x increment is additive and does not amend web-frontend invariant.four_views_v2
    MUST v2x_chips_only: v2.x surfaces patterns as chips on existing Feature Card headers and X-Ray nodes behind a query parameter ; no new view , no glyph overlay , no right rail
    MUST v2x_three_detectors:
      | v2.x ships exactly fan-out-hub , co-citation-cluster , and circular-dependency as the initial three (all members of the {pattern_catalog} canonical set) ; the remaining
      | catalog detectors land with the v3 blueprint view
    MUST gate_to_v3:
      | the v3 amendment to web-frontend invariant.four_views_v2 is filed only after the three gates documented in docs/web-frontend-design.md Blueprint Mode section pass ; at
      | least one architect usage report , false-positive rate under twenty percent on the mast-spec corpus , and badge click-through over ten percent of Feature Card sessions over
      | two months

Rule R5 [pending]
  Given the {architect_persona} fifth user journey Alex documented in docs/web-frontend-design.md
  Then v3 Blueprint mode ships the surfaces Alex's ten-minute audit journey requires
    MUST catalog_rail: v3 ships a right-rail finding count per pattern kind ; rail rows are click-targets that filter the canvas to that kind
    MUST detector_inspectable:
      | hovering a stamp reveals the detector definition and the criterion that matched ; black-box labels are not acceptable per the journey's friction-point list
    MUST export_findings:
      | v3 ships an export-findings action that emits a mast spec patch script the user can review and apply ; the export is the audit deliverable Alex carries out of the session
