spec: ci-gates
title: Required CI checks on pull requests to main (Cloud Build gates plus the PR-title gate)
status: active
version: 4

uses { component:RustCi, component:PrTitle } from release-ci

References
  $agents_md @file=AGENTS.md
  $cargo_manifest @file=Cargo.toml

Targets
  $cloudbuild @file=cloudbuild.yaml
  $cancel_stale_step @file=cloudbuild.yaml#cancel-stale
  $test_step @file=cloudbuild.yaml#test
  $spec_lint_step @file=cloudbuild.yaml#spec-lint
  $dep_parity_step @file=cloudbuild.yaml#dep-parity
  $pr_title_workflow @file=.github/workflows/pr-title.yml

Depends on
  cli-api-contract >= 1
  release-conventions >= 1

Define
  required_check:
    | a CI gate whose successful conclusion is a precondition for merging a pull request into `main` ; today the gates are the four Cloud Build steps in $cloudbuild plus the GitHub
    | Actions $pr_title_workflow
  cloud_build_pipeline:
    | the GCP Cloud Build pipeline defined in $cloudbuild that runs on every PR build via a Cloud Build trigger ; its step DAG is $cancel_stale_step then $test_step , then
    | $spec_lint_step and $dep_parity_step in parallel (both `waitFor: ['test']`)
  bazel_remote_cache:
    | a GCS-backed bazel remote HTTP cache (4-day object TTL) that absorbs the no-op case for bazel actions across builds ; provisioned by ops tooling outside the repository ,
    | which also grants the CI pipeline write access to the cache
  ci_config:
    | the bazel `--config=ci` configuration applied by $test_step and $dep_parity_step ; it bundles the rustfmt and clippy aspects so a single `bazel test //...` invocation builds
    | the workspace once , runs both aspects during the build phase , and executes every test target
  build_tests_only_false:
    | the `--build_tests_only=false` flag on $test_step that makes `bazel test //...` a true superset -- every target in the workspace , including //cmd/mast:mast and //web:build ,
    | is built , not just test targets and their transitive deps
  cancel_concurrency:
    | the concurrency behavior implemented by $cancel_stale_step : it lists in-flight builds for the same trigger and branch and cancels superseded ones , after a 30 s grace so the
    | sibling build's bazel async remote-cache uploads drain first
  pr_trigger:
    | the `pull_request` event in $pr_title_workflow that fires on PR opened , edited , synchronize , or reopened ; the Cloud Build pipeline is launched by a Cloud Build trigger
    | rather than a GitHub event declared in $cloudbuild
  least_privilege:
    | the policy that a workflow grants only the token permissions it needs ; $pr_title_workflow requests `pull-requests: read` only , and the Cloud Build steps run under the Cloud
    | Build service account rather than a repository token
  fork_pr: a pull request opened from a fork ; repository secrets are not exposed to GitHub Actions workflows running on a {fork_pr}

Boundary
  in:
    | which gates block merges to `main` -- the four $cloudbuild steps and $pr_title_workflow ; their trigger model ; the $cancel_stale_step concurrency behavior ; how the
    | {bazel_remote_cache} absorbs the no-op case ; the bazel `--config=ci` bundling of fmt + clippy aspects + tests ; how forks interact with $pr_title_workflow
  out:
    | release-please (covered by release-conventions) ; the bazel build graph internals (covered by build-topology) ; the local gate set `mast ci <gate>` and lefthook hooks
    | (covered by env) ; individual test case contents ; branch-protection rule wiring in the GitHub UI ; the cache bucket lifecycle policy details , owned by ops tooling

Compliance mast-governance
  certified: yes

Invariant I1.pr_title_pr_trigger [active]
  $pr_title_workflow declares a {pr_trigger} so the PR-title gate runs on every PR event

Invariant I2.pr_title_read_only [active]
  $pr_title_workflow requests only `pull-requests: read` and never write permissions on the repository token

Invariant I3.single_test_invocation [active]
  $test_step builds the workspace and runs every test through one `bazel test //...` invocation under {ci_config} so fmt , clippy , and tests share one action-cache fan-out

Rule R1 [active $test_step $cargo_manifest]
  Given a pull request targets `main`
  Then $test_step MUST run `bazel test //... --build_tests_only=false --config=ci` and MUST succeed before the PR is mergeable
    MUST single_invocation: the gate is one `bazel test //...` invocation , not separate build/test/clippy steps
    MUST superset_flag: {build_tests_only_false} is passed so standalone targets like //cmd/mast:mast and //web:build are built , not just test targets
    MUST ci_config: the invocation passes {ci_config} so the rustfmt and clippy aspects run during the build phase alongside the tests
    MUST schema_drift_in_test:
      | schema drift is enforced by the //schema:it `committed_schema_graphql_matches_dump` test inside this step , reusing the already-compiled mast-schema rlib
    success.bazel_test_command:
      | $test_step runs the literal command: bazel test //... --build_tests_only=false --config=ci --test_output=errors
    success.web_built_under_superset: a PR touching `web/` is built because {build_tests_only_false} makes //web:build part of //...
    invariant.one_action_cache_fanout: the workspace is compiled once in this step and every gate shares the resulting fastbuild action cache

Rule R2 [active $test_step]
  Given a pull request targets `main`
  Then the rustfmt and clippy aspects MUST run inside $test_step under {ci_config} and any violation MUST fail the step before the PR is mergeable
    MUST fmt_aspect: `--config=ci` runs the rustfmt_aspect (propagated through every rust_library/rust_test/rust_binary) so a non-canonically-formatted Rust file fails the build
    MUST clippy_aspect: `--config=ci` runs the rust_clippy_aspect with warnings-as-errors so any new clippy warning fails the build
    MUST no_separate_step: there is no standalone clippy or fmt Cloud Build step ; both are bazel aspects bundled into the single $test_step invocation
    success.clippy_warning_fails: a Rust file that introduces a clippy warning fails $test_step because the clippy aspect treats warnings as errors
    invariant.aspects_cached: per-crate aspect outputs are cached in the {bazel_remote_cache} so unchanged crates do not re-run the aspects

Rule R3 [active $spec_lint_step]
  Given a pull request targets `main`
  Then $spec_lint_step MUST assert zero retired `attached_to:` header lines and MUST run `mast lint ci .` , and each step MUST succeed before the PR is mergeable
    MUST attached_to_gate:
      | the step greps for header-position lines matching `^attached_to:` under `specs/` and exits non-zero if any remain , because mast/3 derives attachment from `uses` imports
      | and rule-chip component bindings
    MUST mast_lint_ci: the step runs `mast lint ci .` (per-file lint + format-check + linker) using the HEAD-built //cmd/mast:mast binary from $test_step
    MUST nonzero_fails: any non-zero exit (exit 2 = error-severity findings , exit 3 = IO/config error) fails the gate
    success.fmt_drift_rejected: a `.mspec` file with non-canonical formatting fails `mast lint ci .` inside $spec_lint_step
    success.attached_to_rejected: a spec carrying an `^attached_to:` header line fails the grep gate before `mast lint ci .` runs
    invariant.head_binary: $spec_lint_step uses the HEAD-built binary produced by $test_step , not a pinned release

Rule R4 [active $pr_title_workflow]
  Cites release-conventions.R1
  Given a pull request is opened , edited , reopened , or synchronized against `main`
  Then $pr_title_workflow MUST run the semantic-PR-title check and MUST succeed before the PR is mergeable
    MUST permissions: the job requests only `pull-requests: read` on the token
    MUST types: the allowed type list matches the set enumerated in release-conventions
    MUST trigger_events: the workflow fires on opened , edited , synchronize , and reopened PR events
    success.title_set_matches_release_conventions:
      | the `types:` list in $pr_title_workflow is exactly: feat fix docs style refactor perf test build ci chore revert -- the same set release-conventions R1 enforces
    invariant.no_release_impact: $pr_title_workflow does not push tags or open release PRs

Rule R5 [active $dep_parity_step]
  Given a pull request targets `main`
  Then $dep_parity_step MUST run `bazel run //parity/cargo-bazel:check` and MUST succeed before the PR is mergeable
    MUST parity_command: the step runs `bazel run //parity/cargo-bazel:check --config=ci`
    MUST first_party_gap:
      | the check asserts every crate's first-party path-deps in Cargo.toml match its first-party deps/proc_macro_deps in BUILD.bazel ; third-party drift is already impossible via
      | `crate.from_cargo` , so this closes the first-party gap nothing else reconciles
    MUST local_parity: the same logic runs locally under `cargo test --workspace` via parity/cargo-bazel/tests/it.rs
    success.dep_drift_fails:
      | a crate whose Cargo.toml first-party deps diverge from its BUILD.bazel deps causes `bazel run //parity/cargo-bazel:check` to exit 1 and fail the gate
    invariant.waits_for_test: $dep_parity_step declares `waitFor: ['test']` so it reuses the workspace already built by $test_step

Rule R6 [active $cancel_stale_step]
  Given a pull request receives multiple pushes in quick succession
  Then $cancel_stale_step MUST cancel superseded in-flight Cloud Build runs for the same trigger and branch so only the latest build consumes CI capacity
    MUST cancel_logic:
      | the step lists builds with `status=WORKING AND id!=${BUILD_ID} AND substitutions.BRANCH_NAME=${BRANCH_NAME}` for the same trigger and cancels them
    MUST drain_grace:
      | the step sleeps 30 s before cancelling so the sibling build's bazel async remote-cache uploads drain (Bazel 7+ `--remote_cache_async`) ; without the grace , SIGTERM kills
      | the upload futures and the next build misses cache for actions the cancelled build already compiled
    success.superseded_build_cancelled: a second push to the same PR branch causes $cancel_stale_step to cancel the still-running first Cloud Build run
    invariant.concurrency_in_cloud_build: PR-run concurrency is handled by $cancel_stale_step in Cloud Build , not by a GitHub Actions concurrency group

Rule R7 [active $agents_md]
  Cites release-conventions.R7
  Given the Tooling section of $agents_md describes how to build and lint locally
  Then the commands listed there MUST stay consistent with the gates run by $cloudbuild so a contributor who passes locally also passes in CI
    MUST lint_parity: $agents_md documents `./bin/mast lint ci .` and `./bin/mast lint fmt --check .` , which are the spec checks $spec_lint_step runs
    MUST test_parity: $agents_md documents `cargo test --workspace` , the local equivalent of the tests $test_step runs through bazel
    MUST ci_description_current: $agents_md describes the CI as Cloud Build (`cloudbuild.yaml`) orchestrating the rust + web gates with `pr-title.yml` staying in GitHub Actions
    invariant.single_source: drift between $agents_md and the actual $cloudbuild steps and $pr_title_workflow is a documentation bug

Rule R8 [active $pr_title_workflow]
  Given $pr_title_workflow runs on a {fork_pr}
  Then it MUST run under {least_privilege} without requiring repository secrets
    MUST no_secrets: $pr_title_workflow reads no repository secret unavailable on fork PRs ; it uses only the automatically provided token
    MUST read_only: the workflow requests `pull-requests: read` and nothing else
    success.fork_pr_title_passes: a fork PR titled `fix: correct lexer offset` receives a green $pr_title_workflow check without maintainer intervention
    invariant.no_fork_escalation: $pr_title_workflow does not elevate permissions for fork PRs relative to same-repo PRs
