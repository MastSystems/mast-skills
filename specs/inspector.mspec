spec: inspector
title: mast-inspector: GitHub Actions spec compliance certification agent
status: pending
version: 1

uses { component:InspectorAction, component:InspectorPrompt, component:SkipPolicy, component:LoopGuard } from inspector
uses { component:ScopeFilter, component:VerdictEngine, component:PrComment, component:ForkPolicy } from inspector
uses { component:RustCi } from release-ci

Depends on
  index-discovery >= 1
  lint-check >= 1
  lint-per-file-chips >= 1
  mast-bot-automation >= 1

Define
  spec_inventory:
    | the structured listing of every discovered spec with its ID, status, file paths from References and Targets blocks, and rule summaries, obtained through the mast CLI corpus
    | surface (`mast list specs` plus `mast spec read` per spec) rather than by hand-walking .mspec files; the CLI itself discovers via index.Discover
  changed_files: the set of file paths modified in a pull request, obtained via gh pr diff --name-only
  file_match:
    | a case-sensitive comparison between a {changed_files} entry and a spec anchor path after stripping the #Symbol and :Method suffixes and normalizing leading ./ prefixes
  reactive_trigger: a pull_request opened or synchronize event that causes the inspector to compute {file_match} between {changed_files} and every spec in the {spec_inventory}
  inspection_trigger_label:
    | a label of the form mast:inspect or spec:XXX applied to a pull request, causing the inspector to run against the labeled PR via the pull_request_target labeled event
  skip_modifier_label:
    | a label of the form mast:skip or mast:skip-certify applied to a pull request, suppressing inspection entirely or suppressing only the {certification} phase of an
    | otherwise-triggered run
  compliance_verdict: the per-rule outcome of inspecting code against a Given/Then rule, exactly one of Satisfied, Violated, Not applicable, or Unable to determine
  certification:
    | the act of writing {code_anchor} entries into a spec file, updating all {status_chip} values from new to active, transitioning the spec status from new to active, and
    | committing the result to the PR branch
  code_anchor: a line of the form $alias @file=path#Symbol in a References or Targets block, binding a spec alias to a code location
  status_chip: the bracketed annotation on a Rule header indicating lifecycle state, one of [pending], [active $alias], [amended $alias], or [retired]
  hidden_marker: the HTML comment mast-inspector:v1 embedded in a PR comment to enable find-and-update on re-inspection
  escape_hatch: a {skip_modifier_label} that either suppresses the inspector run entirely or suppresses only the {certification} phase of a run that would otherwise have fired
  fork_pr: a pull request from a forked repository where the inspector has no push access and secrets may be unavailable
  bot_identity:
    | the actor name of the bot that posts inspector comments and certification commits, used for loop-prevention checks; fixed as the `mast-bot` identity (commits authored as
    | `mast-bot[bot]`) per the mast-bot-automation identity contract
  inspector_prompt: the markdown file at .github/mast-inspector-prompt.md that instructs the Claude Code agent on inspection methodology, certification criteria, and guard rails

Boundary
  in:
    | triggering and skip logic for the inspector workflow, file-to-spec matching, label-based spec association, per-rule compliance evaluation, anchor writing and certification,
    | updatable PR comment format, fork PR degradation, developer escape hatches
  out:
    | source code modification, spec authoring, non-GitHub forge support, multi-repo inspection, incremental or cached inspection, Slack or email notifications, custom GitHub App
    | registration

Invariant I1.no_source_modification [active]
  the inspector never modifies source code files; only .mspec files are written

Invariant I2.no_fork_push [active]
  a certification commit is never pushed to a fork PR branch

Invariant I3.single_commit_per_run [active]
  at most 1 certification commit is created per inspector run

Rule R1 [pending]
  Given a pull_request event fires with action opened or synchronize and the PR does not carry a mast:skip label and the triggering actor does not match the {bot_identity}
  Then the inspector obtains the {spec_inventory} through the mast CLI corpus surface and the {changed_files} via gh pr diff --name-only and computes {file_match} for every spec
    MUST completeness: every spec in the {spec_inventory} is checked against every entry in {changed_files}
    MUST path_normalization: anchor paths have #Symbol and :Method suffixes stripped and leading ./ removed before comparison
    MUST new_mspec: a PR that adds or modifies a .mspec file includes the corresponding spec automatically regardless of anchor paths
    MUST cli_mediated: the inventory is read via `mast list specs` and `mast spec read` , never by hand-walking and hand-parsing .mspec files , per the spec-access contract

Rule R2 [pending]
  Given a pull_request_target labeled event fires with label mast:inspect
  Then the inspector performs spec inference and compliance inspection in a single run without re-triggering via labels
    MUST inference_order:
      | first match specs whose anchor paths overlap with {changed_files}, then match specs whose .mspec files appear in the diff, then fall back to semantic overlap between
      | Boundary in declarations and the diff
    SHOULD no_match_fallback: if no specs match, post a PR comment listing all available specs from {spec_inventory} and request the developer to apply specific spec:XXX labels

Rule R3 [pending]
  Given the inspector has identified 1 or more relevant specs for a PR
  Then
    | for each spec read the full .mspec file, run mast lint check on the spec file, read the PR diff for files relevant to that spec, and evaluate every Given/Then rule to produce
    | a {compliance_verdict}
    MUST verdict_values: each rule receives exactly one of Satisfied, Violated, Not applicable, or Unable to determine
    MUST constraint_eval: constraint lines under each rule are evaluated alongside the rule text
    MUST new_rules: rules with [pending] status chips are evaluated normally; chip status indicates lifecycle state not inspection eligibility
    MUST lint_scope: run mast lint check per relevant spec file, not repo-wide, to avoid failing on unrelated specs

Rule R4 [pending]
  Given the inspector has produced {compliance_verdict} values for all rules of all relevant specs
  Then post or update a single PR comment containing a {hidden_marker} and a per-spec verdict table with columns Rule, Verdict, and Notes
    MUST marker_presence: the comment body begins with the HTML comment containing {hidden_marker}
    MUST update_not_duplicate: on re-inspection the inspector finds its previous comment via the {hidden_marker} and updates it in place
    MUST multi_spec: when multiple specs are relevant each spec gets its own section within the same comment

Rule R5 [retired]
  Given every {compliance_verdict} for a spec is Satisfied or Not applicable and no mast:skip-certify label is present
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

Rule R6 [retired]
  Given all relevant specs have been certified
  Then submit a PR review with APPROVE action via gh pr review --approve
    MUST approval_gate: the inspector never approves if any spec has a Violated or Unable to determine verdict

Rule R7 [pending]
  Given at least 1 rule is Satisfied but at least 1 other rule is Violated or Unable to determine
  Then the PR comment includes a checklist per rule with completed and open items and specific guidance on what code changes would satisfy remaining rules
    MUST no_editable_checkboxes: use emoji or text markers for non-editable verdicts in the verdict table; reserve markdown checkboxes only for the summary checklist
    MUST re_inspection: on subsequent synchronize events the inspector re-runs full inspection and updates the comment via the {hidden_marker}

Rule R8 [pending]
  Given the PR originates from a {fork_pr} and push access is unavailable
  Then the inspector posts the {code_anchor} content as a formatted code block in its comment with copy-pasteable .mspec content and explains the developer must add anchors manually
    MUST no_secret_exposure: fork PRs triggered via pull_request never receive repository secrets; the pull_request workflow declares no secrets on the inspector job
    MUST label_only_target:
      | pull_request_target is used only for label events on fork PRs and never checks out fork code; the job checkout step pins ref to the base branch head rather than
      | github.event.pull_request.head.ref
    MUST pull_request_target_permissions:
      | the pull_request_target job declares the minimum GITHUB_TOKEN permission set needed to post comments and push commits to base-branch PRs, namely pull-requests write and
      | contents write, with every other permission set to none
    MUST label_authorization_model:
      | the pull_request_target job relies on the GitHub-native rule that only users with repository write access can apply labels to a PR; this is the sole authorization boundary
      | for {inspection_trigger_label} triggers on fork PRs
    MUST no_fork_secret_forwarding:
      | no repository secret is forwarded from the pull_request_target job into any step that reads fork-controlled input, including the PR diff content and the PR body text
    MUST fork_no_push: on a {fork_pr} the inspector never runs the {certification} push step regardless of verdict; R5 is suppressed to comment-only output

Rule R9 [pending]
  Given the mast:skip label is present on a PR
  Then the workflow exits at the job level before the agent runs, consuming 0 runner minutes
    MUST job_level: the skip is implemented as a job-level if condition, not an agent-level check

Rule R10 [retired]
  Given the mast:skip-certify label is present on a PR
  Then the inspector runs compliance inspection and posts feedback but skips anchor writing, status transitions, and PR approval
    MUST documentation: the inspector comment states that certification was skipped per mast:skip-certify label

Rule R11 [pending]
  Given the latest commit on the PR branch was authored by the {bot_identity}
  Then the inspector does not proceed with inspection, preventing infinite loops from certification commits
    MUST defense_in_depth:
      | bot-loop prevention operates at 3 layers: workflow skips if actor is bot, workflow skips if latest commit author is bot, agent prompt instructs verification before
      | proceeding
    MUST concurrency: the workflow uses a concurrency group keyed on the PR number with cancel-in-progress true so a new push cancels any running inspection
    open: the workflow file at .github/workflows/mast-inspector.yml and the {inspector_prompt} at .github/mast-inspector-prompt.md have not yet landed; this spec describes the
    open: target state before those assets exist
