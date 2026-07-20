spec: skill-suite
title: V2 skill suite: de-bleed migration to a cited reference layer under a no-information-loss invariant
status: active
version: 1

Targets
  $design_ref @file=docs/skill-v2-design.md
  $inventory @file=docs/skill-v2-fragment-inventory.md
  $ledger @file=docs/skill-v2-fragment-ledger.md
  $dag_plan_skill @file=plugins/mast/skills/dag-plan/SKILL.md
  $guide_skill @file=plugins/mast/skills/guide/SKILL.md
  $spec_eval @file=docs/skill-v2-eval/spec/run.sh
  $ref_hookrule @file=plugins/mast/skill-reference/REF-HOOKRULE.md
  $foreign_blind_results @file=docs/skill-v2-eval/foreign-blind/RESULTS-2026-07-01.md

Depends on
  claude-plugin >= 1
  subagent-contract >= 1
  spec-access-enforcement >= 1

Define
  fragment:
    | an atomic unit of v1 skill content -- one routing rule , one doctrine paragraph , or one machine-coupled literal string ; the v1 baseline enumerates the full fragment set at
    | $inventory across its sections A through E
  disposition:
    | the v2 destination recorded for a {fragment} -- one of absorbed , relocated , retired , carried , or inline-parity ; the canonical machine-checkable disposition registry is
    | the fragment ledger at $ledger , one row per stable fragment id ; $design_ref section 3 is the prose companion to that ledger ($design_ref is a point-in-time migration
    | design ; where the two disagree the ledger wins)
  reference_layer:
    | the single cited body of shared doctrine the v2 skills draw from , the `.mtypes`-analogue for the skill suite , shipped at `plugins/mast/skill-reference/` as twelve `REF-`
    | sections ; doctrine duplicated across v1 skills lives here once and each skill cites it by section id rather than restating it

Boundary
  in:
    | the v2 skill taxonomy and its single-responsibility cut ; the cited de-bleed {reference_layer} ; no-information-loss {fragment} coverage from v1 to v2 ; the skill-grammar
    | template that drives generation ; doctrine-parity across skills and the four subagents
  out:
    | the continuity-companion runtime behind the `guide` skill and the `mast next` command it will single-home into (the `guide` skill body itself shipped post-cutover per R1 ,
    | but its property eval under `docs/skill-v2-eval/guide/` is still owed) ; audit-report persistence (fragment E6 , carried debt) ; the plugin and subagent open questions
    | (fragment E9 , carried debt) -- note the dag-plan packaging gap E2 is in-scope via R6 , not carried out

Invariant I1.no_information_loss [active]
  | every {fragment} in the v1 baseline at $inventory has at least one {disposition} recorded in the ledger at $ledger -- a fragment whose ledger row has a blank disposition or
  | target cell is a coverage gap , and no fragment is dropped without an explicit `retired` row carrying a rationale
    success.coverage:
      | the coverage command at the head of `docs/skill-v2-fragment-ledger.md` exits 0 with no gap rows ; injecting a fragment row with a blank disposition or target cell makes it
      | exit non-zero -- the check is falsifiable , not a prose self-assertion

Invariant I2.doctrine_parity [pending]
  | the migration MUST create the {reference_layer} under `plugins/mast/skill-reference/` , and any doctrine a v2 skill or subagent keeps inline MUST be byte-consistent with its
  | `REF-` section there ; an absent reference layer is itself a violation , not an un-runnable check , so the parity oracle always has both diff operands
    invariant.parity:
      | the `spec-red-team` agent inlines the AnchorKind taxonomy and filename literals (fragment AG-inline) ; `plugins/mast/skill-reference/REF-LIFECYCLE.md` exists , so those
      | inlined bytes equal the `REF-LIFECYCLE` source or the parity check fails -- the same two-existing-files byte-diff shape as `claude-plugin` I2 `hook_byte_parity`

Invariant I3.no_false_merge [pending]
  | a {reference_layer} section holds only content that is a subset present in every one of its citers ; any clause specific to one skill or agent stays in that citer's body rather
  | than being merged into the shared section
    invariant.common_only:
      | the behavioral oracle is R5's doctrine-preservation evals -- each citer must still emit its citer-specific clause after de-bleed ; the load-bearing instances to hold are
      | the `check`-only governance audit judgments (fragment A6-audit) , the per-skill binary rationale (A1-rationale) , and the `start` install-gate (A1-startgate) , none merged
      | into a `REF-` section

Rule R1.taxonomy [active $guide_skill]
  Given the v2 skill suite supersedes the v1 suite
  Then the suite is the six core skills plus the four subagents , with `mast-loop` retired as a skill
    MUST core_skills:
      | the six core v2 skills are exactly `start` , `orient` , `spec` , `check` , `mine` , and `dag-plan` ; `orient` is split so its Mode E conceptual doctrine relocates to the
      | reference layer
    MUST guide_sequenced_last:
      | the `guide` skill at $guide_skill is generated after the core migration completes ; it composes the read-only projections directly per the `next-projection` R4 resolution
      | , with `mast next` as a later single-home refactor rather than a prerequisite
    success.loop_retired:
      | `mast-loop` is absent from the v2 skill set and each of its must-absorb fragments has a {disposition} row at $ledger ; a surviving `mast-loop` SKILL.md is a failure ; the
      | interim `REF-LOOP-VOCAB` holding surface was deleted once the `mast-loop` spec retired , and its fragments carry `retired` ledger rows with rationale per I1

Rule R2.de_bleed_citation [active $spec_eval]
  Given shared doctrine is duplicated across v1 skills
  When a v2 skill uses a shared-doctrine {fragment}
  Then the fragment lives once in the {reference_layer} and the skill cites it by section id
    MUST reference_line:
      | every v2 skill carries a `Reference:` line naming the reference sections it cites ; doctrine the skill states without a matching citation is a grammar violation
    MUST no_broken_link:
      | a `Reference:` id that names no existing reference section is an eval failure ; the per-skill eval at `docs/skill-v2-eval/<skill>/run.sh` (shape at $spec_eval) runs a
      | citation-coverage check and a no-orphan-citation check on every run
    success.uncited_fact:
      | a v2 skill body that asserts a doctrine fact absent from its `Reference:` list fails grammar validation -- the `git` diff shows the fact and no citation covers it

Rule R3.skill_grammar [active $spec_eval]
  Given the v2 skills are generated from one shared template
  Then every generated skill carries the required grammar sections
    MUST required_sections:
      | each skill has a frontmatter description , a Prerequisites section , a `Reference:` line , an Intent-routing table , a When-NOT-to-use section , at least one mode , and a
      | Style-rules section
    MUST mode_shape:
      | each mode declares Gather (the commands it runs) , Render (the output section order) , and Budget (the explicit word or token cap where v1 had one)
    success.missing_section:
      | a generated skill missing any required section fails the per-skill eval's grammar check (CHECK 1 at $spec_eval) ; the validator names the missing section

Rule R4.verbatim_strings [active $ref_hookrule]
  Given machine-coupled strings couple to a binary , a hook , or CI
  Then each string is preserved verbatim in v2 with a recorded source pointer , or single-homed in its generating source and never restated in skill prose
    MUST preserve_marker:
      | each machine-coupled string the v2 suite keeps inline carries a `preserve-verbatim` marker and a pointer to its source of truth (a code file , a generated asset , or the
      | reference layer) -- e.g. the lint-warning trigger words in `check` and the AnchorKind filename literals in `REF-LIFECYCLE` ; preservation is verified by byte-equivalence
      | against that named source , not by human comparison , the same mechanical shape as `claude-plugin` I2 hook byte-parity
    MUST binary_sole_source:
      | strings the binary generates are never restated in skill prose ; the hook block messages (fragment C1) are generated by `cli/src/hook.rs` , and $ref_hookrule states the
      | rule they enforce while forbidding skills from restating or paraphrasing the message bytes
    MUST loop_strings_retired:
      | the mast-loop tripwire and sentinel strings (fragments C4 , C5 , the loop-filename leg of C9 , and D-absorb-tripwires) are retired , not preserved ; their interim home
      | `REF-LOOP-VOCAB` was deleted when the `mast-loop` spec retired , nothing in the v2 suite reads them , and their $ledger rows carry `retired` dispositions with rationale
      | per I1
    success.machine_strings_stable:
      | the verbatim lint trigger-word lists survive in `check` with their `preserve-verbatim` marker , and the hook block message bytes appear nowhere in skill prose -- their
      | sole source is `cli/src/hook.rs`

Rule R5.differential_eval_gate [active $spec_eval $foreign_blind_results]
  Given v2 is proposed to replace v1
  When the differential eval suite runs the same scenario set against both v1 and v2
  Then v2 replaces v1 only after it matches or beats v1 on every scenario ; after cutover the same evals run as permanent regression guards with the v1 baseline pinned at the PR merge-base
    MUST match_or_beat:
      | v2 scores at least as high as v1 on every mechanically-scored scenario -- routing , output-shape , doctrine-preservation , and golden-against-fixture ; a single regression
      | on these blocks the replacement ; the LLM-judge kind is advisory only until its rubric weighting is pinned , because an unfixed rubric is a judgment call not an interface
      | phenomenon
    MUST eval_kinds:
      | the suite includes routing , output-shape , doctrine-preservation (one eval per first-class doctrine pin in the ledger) , golden-against-fixture , and the advisory
      | LLM-judge kind ; the golden fixtures are `examples/ledger` and its `examples/grammar-tour` companion (both ship publicly) , and the foreign-blind harness at
      | $foreign_blind_results exercises the bundle against a synthesized foreign host (5/5 baseline recorded 2026-07-01)
    success.regression_blocks:
      | a v2 skill set that scores lower than v1 on any mechanically-scored scenario is rejected and not shipped ; a routing scenario `"is X ready"` that v1 dispatches to `spec`
      | and v2 does not is a concrete regression that fails the gate
    open: the LLM-judge rubric weighting is still unpinned , so that kind stays advisory ; pinning it (and adding the owed `docs/skill-v2-eval/guide/` property eval) upgrades the
    open: judge kind from advisory to scored

Rule R6.package_dag_plan [active $dag_plan_skill]
  Given `dag-plan` ships in the plugin but no spec previously governed it (fragment E2)
  When the migration runs as a cross-spec effort that may amend the packaging spec
  Then the migration both governs `dag-plan` here and amends `claude-plugin` to package it
    MUST governed_here:
      | this spec governs the `dag-plan` skill file directly via the $dag_plan_skill target , establishing the write-edge `skill-suite` previously lacked to the ungoverned skill
    MUST claude_plugin_amendment:
      | the migration lands a `claude-plugin` amendment adding `dag-plan` to its packaged-skill target set ; that amendment is the actor for packaging , not this spec acting alone
      | ; landed -- `claude-plugin` Targets now carry `$plugin_skill_dag_plan` and `$plugin_skill_guide` and its packaged_skills Define names both
    success.dag_plan_governed:
      | $dag_plan_skill resolves to `plugins/mast/skills/dag-plan/SKILL.md` in this spec's Targets , so `dag-plan` is no longer ungoverned even before the `claude-plugin`
      | amendment lands
