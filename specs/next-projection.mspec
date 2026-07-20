spec: next-projection
title: mast next -- stateless ranking surface for actionable corpus candidates; surfaces and ranks, never decides
status: draft
version: 1
design: docs/mast-next-design.md

Depends on
  data-plane >= 3
  cli-api-contract >= 4
  subagent-contract >= 1

Define
  candidate:
    | an actionable corpus entity mast next can surface -- a spec ready to graduate , a spec carrying pending rules , a spec the git working-tree diff just brought into scope , a
    | blocked spec , or a stale design anchor ; a candidate is always a real corpus entity , never a synthesized suggestion
  standing:
    | the deterministic stateless status of a {candidate} computed from mast_store::Corpus plus the git working tree -- ready , blocked , pending , in-scope , or stale ; it is the
    | Tier-1 corpus-standing surface in docs/HUMAN_CONTINUITY_LAYER.md , reusing the inspect scope , pending , status , and graduate projections rather than recomputing readiness
  ranking_signal:
    | an objective corpus-derived ordering key over {candidate} values -- graduation eligibility , transitive-blocker count , working-diff overlap , pending-rule count , or
    | design-anchor staleness ; every signal is a pure function of {standing} and carries no human-supplied weight baked into the tool
  surface_not_decide:
    | the load-bearing contract that mast next emits an ordered list of {candidate} values , each carrying its {standing} and {ranking_signal} rationale , and never collapses them
    | to a single mandated answer ; selecting among ranked candidates is a value judgment owned by the caller -- the guide skill plus the human -- not the tool

Boundary
  in:
    | the mast next read-only verb as a pure projection over mast_store::Corpus plus the git working tree ; deterministic {standing} computation that reuses the inspect scope ,
    | pending , status , and graduate projections ; objective {ranking_signal} ordering ; the {surface_not_decide} output contract ; a --format json branch
  out:
    | the selection judgment of which ranked {candidate} to act on , owned by the guide skill plus the human per {surface_not_decide} ; in-flight intent spanning specs before bytes
    | land -- the stateless-failure case in docs/HUMAN_CONTINUITY_LAYER.md ; any event log , session state , or daemon-resident memory ; baked-in per-project priority weights

Invariant I1.stateless [pending]
  | mast next computes its entire output from mast_store::Corpus and the git working tree on each invocation ; it reads no event log , session file , or daemon-resident state , so
  | two invocations against an identical corpus and worktree return byte-identical output

Invariant I2.surface_not_decide [pending]
  | the output is an ordered list of {candidate} values , each carrying its {standing} and {ranking_signal} rationale ; mast next MUST NOT emit a single mandated next action ,
  | because selection is a value judgment per {surface_not_decide}

Invariant I3.single_home [pending]
  | {standing} reuses the inspect scope , pending , status , and graduate projections rather than recomputing readiness or blocked-by ; mast next is the one home for the
  | {ranking_signal} composition , so consumers call it rather than re-deriving the corpus standing

Invariant I4.subagent_driven [pending]
  | the guide skill consuming mast next is subagent-driven on every invocation -- it dispatches a sub-agent to call mast next and assemble the ranked {standing} , returning a terse
  | digest to the main thread , so corpus dumps never accumulate in the main context ; this follows the mine and dag-plan orchestration pattern governed by subagent-contract

Rule R1 [pending]
  Given the inspect crate is the home for pure functions over mast_store::Corpus
  Then mast next is implemented there as a pure projection that composes the existing scope , pending , status , and graduate projections
    MUST inspect_placement:
      | the ranking projection lives in the inspect crate , adds no third-party dependency , and reads only Corpus facets , the existing inspect projections , and the git working
      | tree
    MUST single_home:
      | the {ranking_signal} composition exists in one place ; the guide skill and CI digests call mast next rather than re-deriving readiness or ranking
    open: whether mast next reads the git working tree directly or receives the changed-file set as an argument , matching how inspect scope is invoked today

Rule R2 [pending]
  Given {surface_not_decide} forbids a single mandated answer
  Then mast next emits ordered {candidate} rows , each with its {standing} and {ranking_signal} rationale
    MUST ordered_candidates:
      | the default output is a ranked list ; the --format json branch emits an array of {candidate} objects with id , standing , signals , and rank
    MUST NOT auto_select:
      | no flag collapses the output to one answer ; downstream selection is the caller's value judgment
    success.deterministic_order: two `mast next` invocations against an identical corpus and worktree emit byte-identical ranked output

Rule R3 [pending]
  Given mast next adds a top-level verb
  Then landing it amends cli-api-contract to add next to the closed verb set in lockstep
    MUST verb_amendment:
      | landing mast next amends the cli-api-contract user_facing_verb Define and its visible-verb-count rule to include next ; until that lands the verb does not exist and this
      | spec stays draft
    open: top-level `mast next` verb vs a `mast describe next` projection -- the HUMAN_CONTINUITY_LAYER open question ; drafted as a top-level verb for the instrument-flow

Rule R4 [pending]
  Given the guide skill -- skill-suite Wave 5 -- is the judgment layer
  Then the guide skill ships first by composing the read-only projections directly and adopts mast next as a drop-in single-home refactor once it lands
    MUST guide_consumes:
      | the guide skill obtains {standing} and {ranking_signal} from a dispatched sub-agent -- today by composing the scope , pending , status , graduate , and with-blocked-by
      | projections , later by one mast next call -- then layers conversation and human judgment for selection ; it does not heuristically re-scan files
    MUST subagent_driven:
      | the guide skill is subagent-driven always -- the candidate gathering and ranking run inside a dispatched sub-agent , and only the terse ranked digest crosses back to the
      | main thread , per Invariant I4 and the subagent-contract orchestration pattern
