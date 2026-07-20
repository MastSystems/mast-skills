spec: inspector-certification
title: Inspector certification engine: anchor writes, chip transitions, lint-gated push
status: pending
version: 1

uses { component:CertificationEngine, component:ApprovalGate, component:VerdictEngine, component:ScopeFilter } from inspector

Depends on
  inspector >= 1
  lint-check >= 1
  lint-per-file-chips >= 1
  spec-access >= 1

Define
  certification:
    | the act of writing {code_anchor} entries into a spec file, updating all {status_chip} values from new to active, transitioning the spec status from new to active, and
    | committing the result to the PR branch
  code_anchor: a line of the form $alias @file=path#Symbol in a References or Targets block, binding a spec alias to a code location
  status_chip: the bracketed annotation on a Rule header indicating lifecycle state, one of [pending], [active $alias], [amended $alias], or [retired]

Boundary
  in: anchor writing into .mspec files, status chip transitions, lint-gated certification commit, PR approval gating, mast:skip-certify suppression of the certification phase
  out: per-rule compliance evaluation, PR comment formatting, file-to-spec matching, trigger and skip logic, fork PR degradation policy

Invariant I1.mspec_only_writes [active]
  certification never modifies source code files; only .mspec files are written

Invariant I2.single_commit_per_run [active]
  at most 1 certification commit is created per inspector run

Rule R1 [pending]
  Given every compliance verdict for a spec is Satisfied or Not applicable and no mast:skip-certify label is present
  Then
    | perform {certification} for that spec by writing {code_anchor} entries into the .mspec file, updating every {status_chip} according to the chip_transition rule below, running
    | mast lint fmt --write then mast lint check, and committing the changes to the PR branch
    MUST validation_gate: if mast lint check fails after anchor writing the inspector does not commit and instead posts the errors in its comment
    MUST alias_convention: alias names use descriptive snake_case matching existing spec conventions
    MUST chip_transition:
      | a rule with verdict Satisfied receives an [active $alias] chip bound to exactly one {code_anchor} written to References or Targets; a rule with verdict Not applicable
      | receives a [retired] chip with zero anchors so the linter prohibition on [active] chips without anchors does not fire
    MUST no_mixed_new: after {certification} the spec contains zero [pending] chips; every rule is either [active $alias] or [retired]
    MUST idempotent: if anchors are already present and valid the inspector does not duplicate them
    open: the inspector workflow assets (.github/workflows/mast-inspector.yml and the agent prompt) have not landed, so no certification run has executed yet; see inspector R11
    open: whether anchor writes go through batched `mast spec patch rule set-status` calls (the spec-graduate surface) or a single `mast spec write` round-trip is undecided

Rule R2 [pending]
  Given all relevant specs have been certified
  Then submit a PR review with APPROVE action via gh pr review --approve
    MUST approval_gate: the inspector never approves if any spec has a Violated or Unable to determine verdict

Rule R3 [pending]
  Given the mast:skip-certify label is present on a PR
  Then the inspector runs compliance inspection and posts feedback but skips anchor writing, status transitions, and PR approval
    MUST documentation: the inspector comment states that certification was skipped per mast:skip-certify label
