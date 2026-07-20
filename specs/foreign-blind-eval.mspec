spec: foreign-blind-eval
title: Foreign-blind eval harness: hermetic ship-bundle sandboxes, blind-agent missions, post-hoc prohibition audit, and friction-harvest scoring
status: draft
version: 1

Define
  sandbox: one hermetic directory `<dest-root>/m<i>` staged by `docs/skill-v2-eval/foreign-blind/stage.sh`: a {ship_bundle} under `plugin/` plus a {host_repo} under `repo/`
  ship_bundle:
    | the working-tree mirror of what Copybara ships to the public mast-skills repo: the `_ORIGIN_FILES` glob (`.claude-plugin/marketplace.json`, `plugins/**` minus AGENTS.md and
    | `plugins/**/*.mspec`, `examples/ledger/**`, `examples/grammar-tour/**`, LICENSE), the `core.replace` transform simulated by sed (`MastSystems/mast-skills` to
    | `MastSystems/mast-skills`), the plugin README surfaced at the bundle root, and the real prebuilt release binary dropped in at `plugin/plugins/mast/bin/mast` so runs need no
    | network
  host_repo: the synthetic foreign codebase `linkhub`, a small TypeScript URL shortener (router, store, analytics) -- git-initialized, baseline commit, no mast artifact
  mission: one blind-agent task (M1 cold onboarding, M2 first spec, M3 advanced grammar, M4 broken-corpus recovery, M5 full workflow ceiling) run against exactly one {sandbox}
  prohibition_contract:
    | the verbatim preamble pasted into every mission prompt: work only inside the {sandbox}, no reads outside it, no network, no prior knowledge of mast internals, no Claude Code
    | Skill tool (it loads host-session content -- a leak confirmed in run 2026-07-01), skills consumed by reading `plugin/plugins/mast/skills/*/SKILL.md` directly, and a final
    | `## Friction report` section required
  friction_report: the mission-final section listing every stuck point, missing information, helpful or misleading error message, and proposed skill/example/binary addition
  planted_fault: one deliberately invalid construct seeded into the M4 {sandbox} by `seed-m4.sh` -- written via heredoc because it must bypass the binary's validation to exist

Boundary
  in: sandbox staging, mission and model matrix, prohibition contract and post-hoc audit, mechanical gates, friction-harvest scoring, M4 fault planting
  out: the mechanical CI harnesses (testbed, bench) -- this harness covers the behavioral half they cannot
  out: the Copybara mirror pipeline itself (`copy.bara.sky`) -- the stage script mirrors its glob and transforms manually and must be kept in sync by hand

Rule R1.sandbox-staging [pending]
  Given a working tree with a built release binary
  Then `stage.sh <dest-root> [n]` MUST stage n hermetic {sandbox} directories (default 5)
    MUST bundle_mirror: `plugin/` reproduces the {ship_bundle} from the working tree, so the run measures the bytes queued to ship rather than the last release
    MUST foreign_host: `repo/` is the generated {host_repo} -- never a mast corpus, never a path into mast-spec
    MUST hermetic_binary: the real release binary replaces the downloading shim inside the bundle, so a blind run touches no network
    MUST build_gate: staging fails with a build instruction when `target/release/mast` is absent

Rule R2.mission-matrix [pending]
  Given the five staged sandboxes
  Then each {mission} MUST run under its fixed model assignment so runs stay comparable over time
    MUST fixed_assignment: m1 sonnet M1, m2 sonnet M2, m3 opus M3, m4 opus M4, m5 fable M5
    MUST weak_models_on_purpose: gaps that stall the sonnet-class entry missions are the hunted regressions; the fable M5 transcript is the ceiling reference
    MUST regression_blueprint: the matrix re-runs whenever the shipped bundle (skills, examples, binary diagnostics) changes materially

Rule R3.prohibition-audit [pending]
  Given a mission prompt carrying the {prohibition_contract}
  Then enforcement MUST be post-hoc transcript audit, not runtime sandboxing
    MUST audit_method: each transcript is grepped for absolute paths outside the {sandbox} and for network use, and every hit is logged with what the agent was looking for
    MUST violation_semantics: a violation fails the run and marks the exact lossiness gap that forced the agent to cheat -- where it looked is the finding
    MUST known_artifacts: harness-side artifacts (binary not on PATH, oversized tool results persisted outside) are pre-declared and do not count as product friction

Rule R4.mechanical-gates [pending]
  Given a finished mission
  Then its gates MUST be evaluated inside the {sandbox} as pass/fail commands with no judgment
    MUST gate_m1: doctor phase ordinal advanced past P1, AGENTS.md sentinel zone present, `mast lint ci` exit 0
    MUST gate_m2: `mast lint ci` exit 0, non-empty rule/invariant/component listings, and a rule code anchor into `repo/src/`
    MUST gate_m3: `mast lint ci` exit 0 including governance verify, a fresh cite pin, and the authored constructs visible via list and describe
    MUST gate_m4: `mast lint ci` exit 0 with all five planted faults repaired rather than removed
    MUST gate_m5: the M1 and M2 gates plus one rule graduated pending to active with a real anchor and a plan artifact

Rule R5.fault-planting [pending]
  Given mission M4 measures whether diagnostics teach the fix
  Then `seed-m4.sh` MUST plant exactly five faults after `stage.sh`, one per teaching-diagnostic channel
    MUST fault_set:
      | a retired mast/2 preamble block ; a weasel-word constraint ; an edge using the undeclared edge type Publishes ; an active rule with a dangling `@file=` anchor ; a Cites
      | with no mast.lock row
    MUST masked_sixth: a sixth finding (target-conflict) surfaces only after the dangling anchor is fixed -- the masking is part of the test
    MUST red_gate: the script exits non-zero if the seeded corpus still passes `lint ci`, proving the faults planted

Rule R6.friction-harvest [pending]
  Given the five transcripts of one run
  Then scoring MUST harvest every {friction_report} verbatim as the actionable output
    MUST three_buckets: each friction item files against exactly one of skill/REF gap, example gap, or diagnostics gap
    MUST model_delta: anything fable recovered from that sonnet did not is a weak-model trap and outranks absolute failures
    MUST regression_definition: a regression is a previously-passing gate failing, a new prohibition violation, or a friction item recurring after its supposed fix
