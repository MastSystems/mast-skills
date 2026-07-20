spec: mast-bot-automation
title: mast-bot identity and autonomous loop CI workflow
status: pending
version: 1
archetype: feature
phase: planning

Targets
  $mast_toml @file=mast.toml

Depends on
  release-conventions >= 1
  ci-gates >= 1
  claude-code >= 1
  mast-config >= 1

Define
  bot_workflow:
    | the GitHub Actions workflow file at `.github/workflows/mast-loop-bot.yml` that runs the autonomous mast loop ; absent from the repository at the time this spec is drafted and
    | created by the implementation that satisfies this spec
  mast_bot_identity:
    | a single-purpose GitHub identity named `mast-bot` , surfaced in the GitHub PR UI as a distinct author from any human contributor , whose commits MUST use `git config
    | user.name "mast-bot[bot]"` and `git config user.email "<bot-user-id>+mast-bot[bot]@users.noreply.github.com"`
  github_app_form: the canonical form of {mast_bot_identity} as a registered GitHub App with installation tokens minted per workflow run ; the App is the Phase 2 target form
  pat_form:
    | the MVP form of {mast_bot_identity} as a fine-grained Personal Access Token scoped to the repository with `Contents: RW` and `Pull requests: RW` permissions ; PRs opened with
    | the {pat_form} show the human PAT owner as the author until the {github_app_form} lands
  unattended_workload:
    | a GitHub Actions workflow that runs `mast loop run` without an interactive `@claude` mention , including {bot_workflow} ; an unattended workload competes for no human seat
    | quota
  interactive_mention_workflow:
    | a GitHub Actions workflow whose activation requires a literal `@claude` mention in the triggering event body or title ; this is the sanctioned interactive use case ; the
    | workflow file is created by the implementation that satisfies this spec
  api_key_auth:
    | authentication to Claude via the `ANTHROPIC_API_KEY` repository secret , billed against a metered Anthropic API account ; the only auth method permitted for an
    | {unattended_workload}
  oauth_token_auth:
    | authentication to Claude via the `CLAUDE_CODE_OAUTH_TOKEN` repository secret , drawn from a human Claude Code subscription seat ; permitted for {interactive_mention_workflow}
    | only
  installation_token:
    | a short-lived GitHub App installation token minted for {bot_workflow} via the App private key , used to push branches and open pull requests ; equivalent in trust to
    | {pat_form} for the MVP
  default_github_token:
    | the `secrets.GITHUB_TOKEN` automatically issued by GitHub Actions ; PRs opened with this token do not trigger downstream `pull_request` workflows and therefore would silently
    | bypass the gates required by ci-gates
  pr_creation_token: the token passed to the PR-opening step ; MUST be {installation_token} or {pat_form} ; MUST NOT be {default_github_token}
  trigger_dispatch: the `workflow_dispatch` event with a required `spec_id` input ; the only trigger permitted for {bot_workflow} in the MVP
  trigger_push_specs: a `push` event filtered to paths under `specs/**` ; reserved for Phase 2 once blast radius is trusted
  bot_branch_pattern:
    | the regex `^mast-loop/<spec-id>(-<run-id>)?$` that {bot_workflow} MUST match when pushing ; the `main` branch never matches this pattern , preserving the
    | `refuse_default_branch` guard from mast-loop
  conventional_pr_title:
    | a PR title satisfying the regex enforced by release-conventions , by default prefixed `feat(loop):` when the iteration is intended to bump the version on merge or
    | `chore(loop):` to defer release until graduation
  coauthor_trailer:
    | a `Co-authored-by: <human-name> <human-email>` trailer in the pull request body ; survives squash-merge onto `main` ; the human identity is read from {human_coauthor_field}
  human_coauthor_field:
    | a new field `[loop].human_coauthor` in $mast_toml carrying the human contributor name and email used for {coauthor_trailer} ; absent in current $mast_toml and added by this
    | spec
  loop_invocation:
    | the literal command `target/release/mast loop run --spec <spec-id> --max-iter <N>` invoked by {bot_workflow} with `<spec-id>` bound to the `spec_id` workflow input ; bare
    | `mast loop run` errors on non-TTY per cli/src/loop_cmd.rs and MUST NOT be used
  default_branch_checkout:
    | the step `git checkout -b mast-loop/<spec-id>-<run-id>` run before {loop_invocation} so that the loop's `refuse_default_branch` guard from mast-loop is satisfied
  no_change_exit: the post-loop check `git diff --quiet HEAD origin/main` ; when the diff is empty {bot_workflow} MUST exit 0 without opening a pull request
  events_jsonl_state:
    | the runner-local file `.mast/loop/events.jsonl` ; gitignored and ephemeral per CI run in the MVP ; each {bot_workflow} run is treated as iter-0 with no cross-run resume
  fingerprint_neutrality:
    | the property that the `arg0` rename in loop/src/lib.rs used by loop/src/runner.rs does not leak the human's Claude Code session fingerprint when paired with {api_key_auth} ;
    | pairing the rename with {oauth_token_auth} requires explicit review
  actions_pr_setting:
    | the repository setting at Settings to Actions to General to "Allow GitHub Actions to create and approve pull requests" ; without this setting enabled the PR creation step
    | returns HTTP 403
  runner_topology:
    | the GitHub-hosted `ubuntu-latest` runner with `actions/cache@v4` keyed on `${{ runner.os }}-cargo-${{ hashFiles('**/Cargo.lock') }}` for `~/.cargo` and `target/` ;
    | self-hosted runners are reserved for Phase 2

Boundary
  in:
    | the {mast_bot_identity} identity contract ; the auth separation between {api_key_auth} for {unattended_workload} and {oauth_token_auth} for {interactive_mention_workflow} ;
    | the {pr_creation_token} requirement that excludes {default_github_token} ; the trigger model , branch naming , title convention , and {coauthor_trailer} requirements for
    | {bot_workflow} ; the {human_coauthor_field} addition to $mast_toml ; the {loop_invocation} form ; the {no_change_exit} idempotence rule ; the {events_jsonl_state} lifecycle ;
    | the {fingerprint_neutrality} review condition ; the {actions_pr_setting} configuration prerequisite ; the {runner_topology} for the MVP
  out:
    | the implementation of `mast loop run` itself which lives in mast-loop ; the conventional commits regex enforced by release-conventions ; the four required CI checks enforced
    | by ci-gates ; the activation rules and tool restrictions for {interactive_mention_workflow} which live in claude-code ; the GitHub branch-protection UI ; the Anthropic
    | billing dashboard ; the human contributor's editor and shell setup ; the substantive loop steering logic ; app-name availability for `mast-bot` on GitHub ; Mac mini always-on
    | availability as a self-hosted runner candidate for Phase 2 ; the choice between `feat(loop):` and `chore(loop):` as the default PR title prefix ; whether
    | {human_coauthor_field} ultimately belongs in this spec or under mast-loop

Invariant I1.no_oauth_in_unattended [active]
  no file under `.github/workflows/` that runs an {unattended_workload} references the `CLAUDE_CODE_OAUTH_TOKEN` secret

Invariant I2.no_default_token_for_pr [active]
  no PR-opening step in any workflow uses {default_github_token} for the `token:` input

Invariant I3.bot_branch_never_main [active]
  a branch matching {bot_branch_pattern} never equals `main`

Rule R1 [pending]
  Given an autonomous loop run opens a pull request against `main`
  Then the commit author and PR author MUST be the {mast_bot_identity}
    MUST commit_user_name: the workflow runs `git config user.name "mast-bot[bot]"` before the first commit
    MUST commit_user_email: the workflow runs `git config user.email "<bot-user-id>+mast-bot[bot]@users.noreply.github.com"` before the first commit
    SHOULD app_form: the {github_app_form} is the canonical Phase 2 form of {mast_bot_identity}
    success.pr_author_distinct: the PR detail page renders the author as `mast-bot[bot]` rather than the human contributor
    invariant.single_purpose: {mast_bot_identity} is the only GitHub identity authorized to push to a branch matching {bot_branch_pattern}

Rule R2 [pending]
  Given Phase 1 is in flight and the {github_app_form} is not yet registered
  Then {bot_workflow} MAY authenticate to the GitHub API via {pat_form}
    MUST scope: the PAT is fine-grained , scoped to this repository only , with `Contents: RW` and `Pull requests: RW` and no other write permissions
    MUST tradeoff_documented: the workflow comment block records that PRs opened with {pat_form} display the human PAT owner as the author until the {github_app_form} lands
    SHOULD migration_planned: a tracking issue or follow-up spec captures the work to graduate from {pat_form} to {github_app_form}
    success.pat_unblocks_mvp: the MVP {bot_workflow} opens a PR using {pat_form} without a registered GitHub App
    invariant.no_org_token: the {pat_form} is never an org-wide or classic PAT with `repo` scope

Rule R3 [pending]
  Given a workflow under `.github/workflows/` is an {unattended_workload}
  Then it MUST authenticate to Claude via {api_key_auth} and MUST NOT reference the `CLAUDE_CODE_OAUTH_TOKEN` secret
    MUST api_key_only: the workflow passes the `ANTHROPIC_API_KEY` secret to the loop runner
    MUST no_oauth_reference: the workflow YAML contains no occurrence of the literal string `CLAUDE_CODE_OAUTH_TOKEN`
    MUST quota_isolation: an {unattended_workload} consuming {api_key_auth} does not deplete the human's interactive Claude Code subscription quota
    success.unattended_uses_api_key: {bot_workflow} authenticates via `ANTHROPIC_API_KEY` and runs without touching the human's subscription seat
    success.interactive_keeps_oauth: any interactive mention workflow continues to authenticate via `CLAUDE_CODE_OAUTH_TOKEN` because it is not an {unattended_workload}
    invariant.policy_alignment: the auth split aligns with the Anthropic policy that permits OAuth for Claude Code in CI but prefers metered API for unattended workloads

Rule R4 [pending]
  Cites ci-gates.R1
  Given {bot_workflow} opens a pull request against `main`
  Then the PR-opening step MUST use {pr_creation_token} where {pr_creation_token} is {installation_token} or {pat_form} and MUST NOT be {default_github_token}
    MUST not_default_token: no `peter-evans/create-pull-request` step or equivalent passes `${{ secrets.GITHUB_TOKEN }}` to the `token:` input
    MUST downstream_triggers: PRs opened by {bot_workflow} fire the `pull_request` event so the gates of ci-gates run on the bot's PRs
    success.pr_triggers_gates:
      | a PR opened by {bot_workflow} causes the Cloud Build pipeline (`cloudbuild.yaml`) and `.github/workflows/pr-title.yml` to run as required checks ; a PR opened with
      | {default_github_token} would NOT fire these gates
    invariant.no_silent_bypass: no workflow that opens PRs ever uses {default_github_token} for the `token:` input

Rule R5 [pending]
  Given {bot_workflow} is dispatched in the MVP
  Then the only trigger MUST be {trigger_dispatch} with a required `spec_id` input
    MUST workflow_dispatch_only: the `on:` block of {bot_workflow} contains exactly the key `workflow_dispatch`
    MUST spec_id_input: the `workflow_dispatch.inputs.spec_id` entry has `required: true` and a description naming the spec to iterate
    MUST NOT push_trigger: the `on:` block does not include `push:` paths under `specs/**` in the MVP
    SHOULD phase_two_push: {trigger_push_specs} is reserved for Phase 2 once the bot's blast radius is trusted
    success.dispatch_only: a push to `specs/foo.mspec` does not trigger {bot_workflow} in the MVP
    invariant.explicit_dispatch: every {bot_workflow} run is initiated by a human or scheduled dispatch , not by an organic spec push

Rule R6 [pending]
  Given {bot_workflow} pushes a branch to the remote
  Then the branch name MUST match {bot_branch_pattern}
    MUST pattern: the branch name matches `^mast-loop/<spec-id>(-<run-id>)?$` where `<spec-id>` is the dispatch input and `<run-id>` is `${{ github.run_id }}`
    MUST NOT main_collision: the branch name is never `main`
    success.branch_named: a dispatch with `spec_id=foo` produces a push to `mast-loop/foo-<run-id>`
    invariant.refuse_default_branch_aligned: the loop's `refuse_default_branch` guard from mast-loop rejects any attempt by {bot_workflow} to push directly to `main`

Rule R7 [pending]
  Cites release-conventions.R1
  Given {bot_workflow} opens a pull request against `main`
  Then the PR title MUST be a {conventional_pr_title} satisfying the regex enforced by release-conventions
    MUST regex_match: the PR title matches `^(feat|fix|docs|style|refactor|perf|test|build|ci|chore|revert)(\([^)]+\))?!?: .+`
    MUST prefix_default: the default prefix is `feat(loop):` when the iteration is intended to bump the version on merge or `chore(loop):` to defer release until graduation
    success.title_passes_pr_title_workflow: the PR opened by {bot_workflow} passes the `.github/workflows/pr-title.yml` check enforced by ci-gates R4
    invariant.release_train_intentional: the choice of `feat` vs `chore` is the explicit author signal that controls whether release-please cuts a release on merge
    open: whether `feat(loop):` or `chore(loop):` is the default prefix the implementation emits absent an explicit author signal
    open: whether {human_coauthor_field} ultimately belongs in this spec or under mast-loop ; the Boundary out records this as undecided
    open: whether the `mast-bot` GitHub App name is available , gating the Phase 2 {github_app_form} migration

Rule R8 [pending]
  Given {bot_workflow} opens a pull request against `main`
  Then the PR body MUST include a {coauthor_trailer} naming the human contributor sourced from {human_coauthor_field}
    MUST trailer_format: the PR body contains a line of the form `Co-authored-by: <name> <email>` where `<name>` and `<email>` come from {human_coauthor_field}
    MUST config_source: the workflow reads the human identity from $mast_toml `[loop].human_coauthor` rather than from a hardcoded YAML literal
    MUST NOT per_commit_trailer:
      | the workflow does not install a `prepare-commit-msg` hook because squash-merge erases per-commit history and only the PR-body trailer survives on `main`
    success.coauthor_present: the merged commit on `main` carries the {coauthor_trailer} in its body
    invariant.config_not_hardcoded: the human's name and email never appear as literal strings inside {bot_workflow}

Rule R9 [pending]
  Given {bot_workflow} runs on GitHub-hosted infrastructure in the MVP
  Then it MUST run on {runner_topology}
    MUST runner_image: the `runs-on:` value is `ubuntu-latest`
    MUST cargo_cache: an `actions/cache@v4` step caches `~/.cargo` and `target/` keyed on `${{ runner.os }}-cargo-${{ hashFiles('**/Cargo.lock') }}`
    SHOULD self_hosted_phase_two: a self-hosted runner is reserved for Phase 2 if cold-cache build time or Actions minutes become limiting
    success.cache_hit_present: the workflow log shows a `Cache restored from key: ${{ runner.os }}-cargo-` line on the second dispatch of the same `Cargo.lock`
    invariant.no_self_hosted_mvp: the MVP does not depend on any self-hosted runner

Rule R10 [pending]
  Given {bot_workflow} invokes the loop runtime
  Then the invocation MUST be {loop_invocation}
    MUST explicit_run_subcommand: the workflow runs `target/release/mast loop run --spec ${{ inputs.spec_id }} --max-iter <N>` where `<N>` is the per-run iteration cap
    MUST NOT bare_invocation: the workflow does not run bare `mast loop run` because it errors on non-TTY per cli/src/loop_cmd.rs
    SHOULD release_binary: the workflow runs the release binary at `target/release/mast` rather than `cargo run` to amortize compile cost
    success.run_completes: a dispatch with a valid `spec_id` invokes the loop and either commits or exits cleanly per R12
    invariant.no_tty_assumption: the invocation form does not rely on a TTY

Rule R11 [pending]
  Given {bot_workflow} is staged for invocation of the loop runtime
  Then the workflow MUST run {default_branch_checkout} before {loop_invocation}
    MUST checkout_step: the step `git checkout -b mast-loop/${{ inputs.spec_id }}-${{ github.run_id }}` runs before any `mast loop run` invocation
    MUST aligns_with_loop_guard: the resulting branch is not `main` so the loop's `refuse_default_branch` guard from mast-loop accepts the run
    success.guard_satisfied: a fresh dispatch checks out a feature branch and {loop_invocation} proceeds without the `refuse_default_branch` error
    invariant.never_run_on_main: the workflow never invokes {loop_invocation} from a checkout pointing at `main`

Rule R12 [pending]
  Given the {loop_invocation} produces no commits during a run
  Then {bot_workflow} MUST exit 0 without opening a pull request
    MUST diff_check: the workflow runs `git diff --quiet HEAD origin/main` after the loop step to detect a no-change condition
    MUST skip_pr_open: when the diff is empty the PR-creation step is skipped and the workflow exits 0
    success.idempotent_no_op:
      | a dispatch whose loop produces no commits leaves `git diff --quiet HEAD origin/main` exiting 0 , the PR-creation step skipped , and the workflow concluding green with no PR
    invariant.no_empty_pr: an empty PR is never opened by {bot_workflow}

Rule R13 [pending]
  Given {events_jsonl_state} is the runner-local loop event log
  Then the MVP MUST treat each {bot_workflow} run as iter-0 with no cross-run resume , and the file MUST remain gitignored
    MUST gitignored: `.mast/loop/events.jsonl` is matched by an entry in `.gitignore`
    MUST iter_zero_on_dispatch: each new dispatch begins with no events from a prior run
    SHOULD phase_two_cache: Phase 2 MAY persist `.mast/loop/events.jsonl` across runs via `actions/cache` keyed on `spec_id`
    success.no_resume:
      | a second dispatch of the same `spec_id` starts with an empty `.mast/loop/events.jsonl` (iter-0) ; no event row from the prior run is present in the new run's log
    invariant.events_never_committed: the events log is never committed to the repository

Rule R14 [pending]
  Given the loop runner uses the `arg0` rename in loop/src/lib.rs when invoking `claude` from loop/src/runner.rs
  When {api_key_auth} is the active auth method
  Then the rename MAY be retained inside {bot_workflow}
    MUST api_key_paired: the rename is in effect only when `ANTHROPIC_API_KEY` is the active auth secret , preserving {fingerprint_neutrality}
    MUST review_before_oauth: pairing the rename with {oauth_token_auth} in any future workflow requires an explicit review of {fingerprint_neutrality}
    SHOULD documented_in_runner: a comment in loop/src/runner.rs records the auth precedence so future contributors do not pair the rename with OAuth without review
    success.fingerprint_safe: the rename does not leak the human's Claude Code session fingerprint when running under {api_key_auth}
    invariant.no_oauth_with_rename: no workflow ships the `arg0` rename together with `CLAUDE_CODE_OAUTH_TOKEN` without a recorded review

Rule R15 [pending]
  Given {bot_workflow} attempts to open a pull request via the GitHub API
  Then {actions_pr_setting} MUST be enabled in the repository settings
    MUST setting_on: Settings to Actions to General to "Allow GitHub Actions to create and approve pull requests" is checked
    MUST documented: the prerequisite is documented near the {bot_workflow} YAML or in a contributor-facing README so a fresh fork knows to enable it
    success.pr_creation_succeeds: with the setting on , a {bot_workflow} dispatch opens a PR ; with the setting off , the create step returns HTTP 403
    invariant.setting_required: the setting is a hard prerequisite , not a recommendation
