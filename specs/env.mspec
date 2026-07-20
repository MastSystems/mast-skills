spec: env
title: Developer environment setup and local tooling
status: active
version: 2

References
  $agents_md @file=AGENTS.md

Targets
  $cargo_toml @file=Cargo.toml
  $rust_ci @file=cloudbuild.yaml
  $lefthook @file=lefthook.yml
  $mise @file=mise.toml
  $bazelversion @file=.bazelversion
  $gitattributes @file=.gitattributes
  $gitignore @file=.gitignore

Depends on
  ci-gates >= 2

Define
  edition_pin:
    | the Rust edition declared on the `edition` key of the workspace.package table in $cargo_toml , currently `2021` , the single source of truth for edition across every member
  workspace_version:
    | the version on workspace.package.version in $cargo_toml ; release-please bumps it on every merged feat/fix commit , so the live value is read from
    | `.release-please-manifest.json` and is never pinned as a literal here
  workspace_dependency:
    | a crate declared in the `[workspace.dependencies]` table of $cargo_toml that members opt into via `workspace = true` ; the table is the single source of truth for the shared
    | set , so this spec names the discipline rather than enumerating the members (which rot on every dependency change)
  toolchain_pin:
    | the Rust , bazelisk , node , and pnpm versions pinned in $mise and the bazel release pinned in $bazelversion ; $mise is generated from MODULE.bazel plus web/package.json by
    | `//tools/gen-mise` and kept fresh by the `//tools/gen-mise:mise_check` diff_test ; no `rust-toolchain.toml` or `rust-toolchain` file is checked in
  mast_ci_gate:
    | the gate runner `mast ci <gate>` ; `<gate>` is one of fmt , clippy , test , machete , keep-sorted , specs , perf , or all and the gate set lives in `mast_cli::ci::GATES` ;
    | this is the Docker-free way to run the same logical checks CI runs
  clippy_gate: the `mast ci clippy` gate that invokes `cargo clippy --workspace --all-targets -- -D warnings` and treats every warning as an error
  rustfmt_gate: the `mast ci fmt` gate that invokes `cargo fmt --all --check`
  machete_gate: the `mast ci machete` gate that invokes `cargo machete` to detect unused workspace dependencies
  mast_binary:
    | the release executable at `target/release/mast` from `cargo build --release -p mast` (or the working-tree binary via `cargo run -p mast --`) ; used by local lint commands ;
    | $lefthook does not need it because lefthook calls `cargo` directly
  lefthook_hooks:
    | the git-hook command sets in $lefthook ; pre-commit runs `cargo fmt --all` with `stage_fixed: true` so committed bytes are always formatted , and pre-push runs `cargo clippy
    | --workspace && cargo test --workspace` ; lefthook is a fast local backstop while $rust_ci (Cloud Build , bazel) remains the authoritative gate
  linguist_opt_out:
    | the $gitattributes entry mapping `*.mspec` to `linguist-language=Text` and `linguist-detectable=false` so `.mspec` files do not skew GitHub's repository language statistics
  absent_tooling: a category of common developer-environment tool this project intentionally does not use , documented so contributors do not add it without discussion

Boundary
  in:
    | edition and workspace-version pinning in $cargo_toml ; the {workspace_dependency} discipline ; toolchain pinning via $mise and $bazelversion ; the {clippy_gate} ,
    | {rustfmt_gate} , and {machete_gate} reachable through {mast_ci_gate} ; the {mast_binary} build step ; {lefthook_hooks} as the local backstop ; $gitattributes linguist
    | annotation ; documentation of intentionally {absent_tooling} ; local-to-CI parity for lint and test commands
  out:
    | CI workflow triggers , concurrency groups , permissions , and runner configuration which are covered by ci-gates ; release automation and Conventional Commits enforcement ;
    | individual test case contents ; branch-protection in the GitHub UI ; per-crate dependency selections inside member Cargo.toml files ; the bazel build graph and remote cache

Invariant I1.edition_single_source [active]
  the Rust edition used locally and in CI is determined solely by {edition_pin} in $cargo_toml and no `rust-toolchain.toml` or `.tool-versions` file overrides it

Invariant I2.toolchain_single_source [active]
  the Rust , bazel , node , and pnpm versions are pinned solely by {toolchain_pin} so local and CI toolchains resolve identically

Invariant I3.workspace_dep_single_source [active]
  every shared crate in the `[workspace.dependencies]` table of $cargo_toml is the single source of truth for that crate's version across all members

Rule R1 [active $cargo_toml $mise]
  Cites ci-gates.R1
  Given a developer clones the repository
  Then the Rust edition MUST be declared in $cargo_toml and the toolchain MUST resolve from {toolchain_pin} so local and CI compilers stay aligned
    MUST edition: $cargo_toml declares `edition = "2021"` on the `[workspace.package]` table
    MUST version_tracked:
      | $cargo_toml declares the current {workspace_version} on workspace.package.version ; the literal is never pinned here because release-please bumps it -- the live value is
      | read from `.release-please-manifest.json`
    MUST toolchain_from_mise: $mise pins the Rust toolchain (alongside bazelisk , node , and pnpm) and is the file a fresh checkout installs from via `mise install`
    MUST no_toolchain_file: neither `rust-toolchain.toml` nor `rust-toolchain` is checked into the repository
    success.mise_install_matches_ci: running `mise install` from a fresh clone yields the same toolchain versions CI resolves from the same $mise file
    invariant.generated_mise: $mise is generated from MODULE.bazel + web/package.json by `//tools/gen-mise` and is not hand-edited

Rule R2 [active $cargo_toml]
  Given a developer adds a third-party crate that more than one workspace member needs
  Then the crate MUST be declared in the `workspace.dependencies` table of $cargo_toml and members MUST opt in via `workspace = true`
    MUST shared_table: a cross-member crate is listed exactly once under `[workspace.dependencies]` in $cargo_toml
    MUST member_opt_in: member Cargo.toml files reference shared crates via `workspace = true` rather than restating the version
    MUST single_source_table:
      | the `[workspace.dependencies]` table is the sole enumeration of the shared set ; this spec names the discipline and does not restate the member list , which rots on every
      | edit
    MUST machete_unused: `cargo machete` reports zero unused workspace dependencies , gated by {machete_gate}
    success.version_single_source: bumping a shared crate's version is a one-line edit in $cargo_toml under `[workspace.dependencies]`
    invariant.no_per_member_pin: a workspace member does not pin its own version of a `[workspace.dependencies]` crate

Rule R3 [active $lefthook]
  Cites ci-gates.R1
  Given a developer runs the local Rust checks before pushing
  When the developer wants a Docker-free local run of the CI gate set
  Then `mast ci <gate>` MUST reach the same logical checks the authoritative gate runs , and $lefthook MUST run `cargo` directly as a fast pre-push backstop
    MUST fmt_command: format checking is reachable via `mast ci fmt` (`cargo fmt --all --check`) ; $lefthook pre-commit runs `cargo fmt --all` with `stage_fixed: true`
    MUST clippy_command: clippy is reachable via `mast ci clippy` (`cargo clippy --workspace --all-targets -- -D warnings`) ; $lefthook pre-push runs `cargo clippy --workspace`
    MUST test_command: tests are reachable via `mast ci test` (`cargo test --workspace`) ; $lefthook pre-push runs `cargo test --workspace`
    MUST machete_command: unused-dependency detection is reachable via `mast ci machete` (`cargo machete`)
    MUST lefthook_calls_cargo: $lefthook invokes `cargo` directly (not `mast ci`) so the hook stays fast and needs no built `mast` binary
    success.lefthook_blocks_dirty_push: a push carrying a clippy warning or a failing test is rejected by the $lefthook pre-push `ci` command unless `LEFTHOOK=0` is set
    invariant.cloudbuild_is_authority: $rust_ci (Cloud Build , bazel) is the authoritative gate ; $lefthook is a local sanity check , not a substitute

Rule R4 [active $gitattributes]
  Given the repository is viewed on GitHub
  Then $gitattributes MUST declare the {linguist_opt_out} so `.mspec` files do not skew GitHub's language statistics
    MUST linguist_text: the entry maps `*.mspec` to `linguist-language=Text` so the extension is not misclassified
    MUST linguist_hidden: the entry includes `linguist-detectable=false` so the extension is omitted from the repository language bar
    success.no_mspec_in_language_bar: GitHub does not promote `.mspec` files in the repository language breakdown

Rule R5 [active $agents_md]
  Cites ci-gates.R7
  Given a developer consults $agents_md for local workflow instructions
  Then the documented commands MUST match the actual build , test , lint , and binary invocations so that local-to-CI parity is maintained
    MUST build_command: $agents_md documents `cargo build --workspace` for workspace builds
    MUST release_build: $agents_md documents `cargo build --release -p mast` as the way to produce the {mast_binary} at `target/release/mast`
    MUST test_command: $agents_md documents `cargo test --workspace` as the local test command
    MUST lint_specs: $agents_md documents `./bin/mast lint ci .` and `./bin/mast lint fmt --check .` for spec-level checks
    success.contributor_parity: a contributor who follows $agents_md and passes all local checks also passes CI
    invariant.docs_match_ci: drift between the commands in $agents_md , the gates in $rust_ci , and the hooks in $lefthook is a documentation bug

Rule R6 [active $mise]
  Given the repository tooling is evaluated for common developer-environment features
  Then the following categories of {absent_tooling} MUST remain absent unless a decision to adopt them is explicitly made
    MUST no_husky_precommit: no husky or `pre-commit` framework is configured ; $lefthook is the sole git-hook manager
    MUST mise_is_the_version_manager: $mise is the version manager for Rust , bazelisk , node , and pnpm ; no asdf , `.tool-versions` , or `rust-toolchain.toml` competes with it
    MUST no_task_runner: no Makefile , Taskfile , or justfile provides task automation ; `cargo` , `mast ci <gate>` , and bazel are the canonical entrypoints
    MUST no_editorconfig: no `.editorconfig` file normalizes editor settings
    success.minimal_tooling: the repository relies on $cargo_toml and $mise for version pinning , `cargo` / `mast ci` / bazel for build and test , and $lefthook for hooks
    invariant.intentional_absence: adding a new {absent_tooling} category requires explicit justification and a spec amendment
