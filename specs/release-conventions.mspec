spec: release-conventions
title: Conventional Commits, squash-merge, and release-please gating
status: active
version: 1

uses { component:ReleasePlease, component:ReleaseConfig, component:PrTitle } from release-ci

References
  $agents_md @file=AGENTS.md
  $contributing_md @file=CONTRIBUTING.md

Targets
  $pr_title_workflow @file=.github/workflows/pr-title.yml
  $release_please_workflow @file=.github/workflows/release-please.yml
  $release_please_config @file=release-please-config.json
  $release_please_manifest @file=.release-please-manifest.json

Define
  conventional_commit:
    | a commit subject matching the pattern `^(feat|fix|docs|style|refactor|perf|test|build|ci|chore|revert)(\([^)]+\))?!?: .+` where the token before the colon is the type , an
    | optional parenthesized value is the scope , an optional `!` marks a breaking change , and the remainder is the description
  allowed_type: one of the eleven tokens feat , fix , docs , style , refactor , perf , test , build , ci , chore , revert that may appear as the type of a {conventional_commit}
  release_cutting_type: a {conventional_commit} whose type is feat or fix ; these are the only types that cause release-please to open or update a release PR
  non_release_type:
    | a {conventional_commit} whose type is one of docs , style , refactor , perf , test , build , ci , chore , revert ; these are visible in git history but do not cut a release
    | on their own
  breaking_change_marker:
    | either the literal token `!` placed between the type or scope and the colon , or a `BREAKING CHANGE:` footer in the commit body ; presence of either causes release-please to
    | bump the major version
  pr_title_check: the status check produced by the `lint` job of $pr_title_workflow that fails when the PR title does not match the {conventional_commit} pattern
  squash_merge: the GitHub merge strategy that collapses all PR commits into a single commit on the base branch and uses the PR title as the commit subject
  release_train:
    | the sequence of release PRs that release-please opens on `main` , each accumulating {release_cutting_type} commits since the last tag and bumping the version recorded in
    | $release_please_manifest
  release_please_gate:
    | the job `release-please` defined in $release_please_workflow that runs on every push to `main` , parses the commit history via $release_please_config , and opens or updates a
    | release PR when at least one {release_cutting_type} commit is present since the last tag
  release_strategy:
    | the `release-type: simple` configuration in $release_please_config , including `bump-minor-pre-major: true` and the changelog section mapping that governs which types appear
    | in `CHANGELOG.md`

Boundary
  in:
    | the rule that PR titles are conventional commits ; the PR-title lint gate ; the squash-only merge policy on `main` ; how the PR title becomes the `main` commit subject ;
    | which commit types cut releases ; how breaking changes bump major ; how $release_please_manifest and $release_please_config participate
  out:
    | individual workflow step semantics , runner image choices , Go toolchain versions , the test matrix , CI gates unrelated to release automation , the content of `CHANGELOG.md`

Compliance mast-governance
  certified: yes

Invariant I1.conventional_main [active]
  every commit subject on `main` is a {conventional_commit}

Invariant I2.tag_version_match [active]
  every release tag on `main` corresponds to a version recorded in $release_please_manifest

Invariant I3.no_empty_release [active]
  no release PR is opened by $release_please_gate when the commits since the last tag contain no {release_cutting_type}

Rule R1 [active $pr_title_workflow]
  Given a pull request is opened , edited , reopened , or synchronized against `main`
  Then the {pr_title_check} MUST run and MUST fail when the PR title is not a {conventional_commit}
    MUST types:
      | the accepted type set is exactly: feat | fix | docs | style | refactor | perf | test | build | ci | chore | revert
    MUST scope: a scope is permitted but not required
    MUST breaking: a `!` between the type or scope and the colon is permitted and marks a breaking change
    success.title_accepted: a PR titled `feat(lang): add dotted key support` passes the check
    success.title_rejected: a PR titled `fix stuff` fails the check
    invariant.no_bypass: the check runs on every PR event listed in $pr_title_workflow and cannot be skipped by retitling after merge

Rule R2 [active $release_please_workflow]
  Given a pull request is merged into `main`
  Then the merge MUST use {squash_merge} so that the PR title becomes the single commit subject on `main`
    MUST policy: squash-merge is the only merge strategy enabled for the repository on `main`
    MUST subject: the squashed commit subject is exactly the PR title at merge time
    success.subject_matches: the commit subject on `main` is identical to the PR title
    invariant.single_commit_per_pr: each merged PR contributes exactly one commit to `main`

Rule R3 [active $release_please_workflow $release_please_config]
  Given a push to `main` adds one or more commits whose subjects are {conventional_commit} entries
  When at least one added commit is a {release_cutting_type}
  Then the {release_please_gate} MUST open a release PR or update the existing one , bumping the version in $release_please_manifest according to $release_please_config
    MUST trigger: the workflow runs on every push to `main`
    MUST config: the `release-please-action@v4` step reads $release_please_config and $release_please_manifest
    MUST bump_minor_pre_major: while the recorded version is below 1.0.0 , `feat` bumps the minor version and `fix` bumps the patch version per `bump-minor-pre-major: true`
    success.release_pr_opened: a commit `feat: add dotted keys` on `main` results in a release PR updating $release_please_manifest
    success.release_pr_patch: a commit `fix: correct lexer offset` on `main` results in a release PR with a patch-level bump

Rule R4 [active $release_please_workflow]
  Given a push to `main` adds commits only of {non_release_type}
  Then the {release_please_gate} MUST NOT open a release PR
    MUST hidden:
      | the changelog-sections entries marked `hidden: true` in $release_please_config cover docs , style , chore , refactor , test , build , ci and suppress them from
      | `CHANGELOG.md`
    MUST no_bump: the version recorded in $release_please_manifest does not change
    success.chore_no_release: a commit `chore: update deps` on `main` does not cause a release PR
    success.ci_no_release: a commit `ci: add workflow` on `main` does not cause a release PR

Rule R5 [active $release_please_config]
  Given a commit merged to `main` carries a {breaking_change_marker}
  Then the {release_please_gate} MUST bump the major version in $release_please_manifest regardless of whether the type is feat or fix
    MUST bang_form: a type written as `feat!:` or `feat(scope)!:` is recognized as breaking
    MUST footer_form: a commit body containing a line starting with `BREAKING CHANGE:` is recognized as breaking
    success.breaking_bang: a commit `feat!: remove foo` bumps the major version
    success.breaking_footer: a commit `fix: drop x` with footer `BREAKING CHANGE: public API removed` bumps the major version

Rule R6 [active $release_please_config $release_please_manifest]
  Given the repository declares its release strategy
  Then
    | $release_please_config MUST set `release-type` to `simple` and MUST declare a changelog-sections mapping , and $release_please_manifest MUST record the current version under
    | the root package key `.`
    MUST simple_type:
      | the release strategy uses release-please's generic `simple` strategy , relying on extra-files entries in $release_please_config to keep language-specific manifests in sync
    MUST manifest_shape: $release_please_manifest is a single JSON object whose only key is `.` and whose value is the current semver string
    MUST changelog_path: $release_please_config sets `changelog-path` to `CHANGELOG.md`
    success.manifest_tracked: updating $release_please_manifest is the only mechanism by which the recorded version changes
    invariant.single_package: the configuration declares exactly one package at the repository root

Rule R7 [active $agents_md $contributing_md]
  Given the reader is a contributor consulting $agents_md or $contributing_md
  Then the commit and PR conventions described there MUST match this spec exactly for type set , breaking-change markers , squash-merge policy , and the release-cutting types
    MUST agents_alignment: the "Commit & PR conventions" section of $agents_md states the regex , the squash-only rule , and the release-cutting type set
    MUST contributing_alignment: the "Pull request workflow" or equivalent section of $contributing_md states the same policy in human-facing prose
    invariant.single_source: drift between $agents_md , $contributing_md , and this spec is a documentation bug
