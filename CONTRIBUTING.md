# Contributing to mast-spec

Thanks for your interest. `mast-spec` is a small, opinionated parser, formatter, and linter for `.mspec` files, and we'd rather keep it that way — contributions that sharpen it are welcome; contributions that pile on features or configuration are a harder sell. Read the principles below before writing code.

## Ground rules

- **Fork model.** Fork the repo on GitHub, branch from `main`, and open a PR back to `MastSystems/mast-skills:main`. All CI checks run on fork PRs automatically.
- **TDD.** Write a failing test first, then the implementation. PRs without tests for new behavior will be asked to add them.
- **Small, focused PRs.** One change per PR. A refactor bundled with a bug fix bundled with a new feature is three PRs.
- **Discuss before building.** For non-trivial changes, open an issue first so we can agree on the shape of the solution before you invest time.

## Contribution model

The project is maintained on a batch cadence through an anonymized mirror: this public repo receives periodic syncs from a private source of truth. External PRs opened here are CI-tested immediately and reviewed on a roughly daily cadence. Accepted changes are imported into the private source of truth and flow back out in the next sync — contributor attribution is preserved via `Co-authored-by` trailers on the imported change.

## Development setup

```bash
git clone https://github.com/<your-username>/mast-spec.git
cd mast-spec
cargo test --workspace
cargo build --release -p mast
./target/release/mast lint ci .
```

Requires Rust stable. The workspace is at the repo root (`Cargo.toml`); shared deps in `[workspace.dependencies]` are `clap`, `toml`, `proptest`, `serde`, `serde_json`, `thiserror`. Every crate root has `#![forbid(unsafe_code)]`.

### Pre-push gate via lefthook

This repo ships a `lefthook.yml` at the root that mirrors CI exactly so you don't push red. Install once:

```bash
brew install lefthook   # or: cargo install lefthook
lefthook install        # writes .git/hooks/pre-push
```

On every `git push`, lefthook runs the six gates the CI workflows run, in parallel. **Every gate delegates to `mast ci <gate>`** per cli-api-contract R22 and ci-gates R8 `mast_ci_as_ssot`: the gate set lives in `mast_cli::ci::GATES` as the single source of truth across `.github/workflows/`, `lefthook.yml`, and local invocations. Adding or removing a gate is a one-line edit in `mast_cli::ci::GATES` plus a synchronized cli-api-contract R22 amendment; no workflow or lefthook changes needed.

```bash
mast ci                     # runs every gate sequentially, fail-fast (default)
mast ci fmt                 # cargo fmt --check
mast ci clippy              # cargo clippy --workspace --all-targets -- -D warnings
mast ci test                # cargo test --workspace
mast ci machete             # cargo machete --skip-target-dir
mast ci keep-sorted         # keep-sorted --mode lint $(git ls-files)
mast ci specs               # mast lint ci .  (fmt-check + cross-spec linker + AGENTS.md context-drift per cli-ci v2)
```

If you don't have the `mast` binary installed, every invocation works as `cargo run --release --quiet -p mast -- ci <gate>`. CI and lefthook use the latter form for portability.

The `specs` gate is what catches stale `AGENTS.md` zones: if you amended a spec without re-running `mast context render .`, the rendered zone goes stale and `mast ci specs` fails. Pre-push catches it before CI does.

To skip the hook for a single push (use sparingly): `LEFTHOOK=0 git push`.

### keep-sorted

The repo uses [Google's `keep-sorted`](https://github.com/google/keep-sorted) to enforce sortedness inside regions delimited by paired marker comments (see the upstream README for the exact byte sequence; documenting it here would be self-triggering). CI rejects unsorted regions; lefthook's pre-push runs the same lint locally so you don't push red. Install once:

```bash
go install github.com/google/keep-sorted@latest   # requires a Go toolchain on PATH
# or, on macOS:
brew install keep-sorted
```

Fix all marked regions in place:

```bash
keep-sorted $(git ls-files)
```

Check without writing (mirrors CI / lefthook):

```bash
keep-sorted --mode lint $(git ls-files)
```

Use `keep-sorted` markers on lists where order is a maintenance burden but not load-bearing — long alphabetical sets, dependency lists, enum variants without a canonical sequence. Do NOT add a marker around a list whose order carries semantic weight (e.g. `STATUS_GROUP_ORDER` in `cli/src/context.rs`, which is `active → amended → new → queued → draft → retired` by status priority, not alphabet). See keep-sorted's [docs](https://github.com/google/keep-sorted#usage) for per-block options like `prefix_order`, `case`, and `sticky_comments`.

## Project principles

These are firm. If a change conflicts with one of these, expect pushback.

- **Grammar stays under the line caps.** `grammar/spec-v3.ebnf` (the live grammar) and the frozen `spec.ebnf` reference each carry a hard budget (raised from 100 to 200 by lang-march R2 for the unified `.mspec`/`.march`/`.mtypes` grammar). Every new production must earn its place; count lines before you add any.
- **Minimal interfaces.** No method without a caller. No config key without a use case. No abstraction for a single implementation. Read existing interfaces before proposing new ones.
- **Weasel words are errors, not warnings.** The linter rejects hedging language (`should`, `might`, `usually`, `roughly`, etc.) in specs. The project dogfoods its own linter — the specs under `specs/` get checked in CI.
- **Soft keywords only.** The lexer emits every word as `IDENT`. Do not add keyword-specific token types — the parser resolves keywords by literal match. See `lang/AGENTS.md` for the rationale.
- **Parser defers semantics.** The parser produces a partial AST even for invalid input; validation lives in `lint/`. Don't move checks into the parser.
- **No mocks in tests.** `lint/` tests use real file I/O against `mast_lang_testutil::TempProject` (an RAII guard over a per-test temp directory). Fakes at seams are fine; mocks are not.
- **Spec file conventions.** Lowercase metadata keys (`lang`, `status`), Title Case block names (`References`, `Targets`, `Define`, `Given`).

## Package layout

Dependencies flow in one direction: `cmd → cli → {store, inspect} → lint → lang`. Backward imports are rejected at `bazel build` analysis time by the `visibility` package_groups in the root `BUILD.bazel`, and the `build-topology` spec's importer allowlists are enforced by `cli/tests/it/dep_topology.rs`.

Crate naming follows one export-surface convention: the owning crate keeps the plain name, and consumer-facing companion crates should live under `<owner>/export` when nesting is practical. When that layout is awkward in the workspace, use a root-level fallback named `<name>-export`.

The core crates (the full workspace is larger — see the root `Cargo.toml` `[workspace].members`):

| Crate (path) | Purpose | May import |
|------|---------|-----------|
| `lang/token`, `lang/lexer`, `lang/parser`, `lang/ast`, `lang/format`, `lang/debug` | Language frontend — tokens → AST → canonical text + S-expression debug printer | stdlib (+ proptest in tests) |
| `lang/testutil` | `TempProject` + `write_file` + `read_fixture` for spec-staging tests | stdlib |
| `grammar/` | EBNF grammar, guarded by `grammar/tests/line_cap.rs` line budget check | stdlib only |
| `lint/` | Per-file validation and cross-spec linker — see [`docs/adrs/001-three-phase-linker.md`](docs/adrs/001-three-phase-linker.md) | `lang/*`, `lint/schema`, `index/`, `config/`, `internal/utils`, stdlib |
| `lint/export` | Consumer-facing shared linker graph/data shapes re-exported by `mast-lint` | `lang/ast`, `lint/schema`, serde, stdlib |
| `lint/schema/` | Immutable 6-field core schema + extension-field parser | `lang/ast`, stdlib |
| `store/` | In-memory data plane — `Corpus` with named facet methods over 7 entity kinds | `lang/ast`, `lang/format`, `lint/`, `lint/schema`, `config/`, stdlib (zero third-party) |
| `inspect/` | Read-only projections over `Corpus` for PR review and graduation | `store/`, `lint/`, `lang/ast`, `lang/format`, stdlib |
| `index/` | Spec file discovery (`.mastignore` aware) | stdlib |
| `config/` | `mast.toml` loader (R2 hard-fail when missing) | `toml`, stdlib |
| `cli/` | Clap subcommands (`lint`, `inspect`, `query`, `spec`, `init`, `hook`) | `lang/*`, `lint/`, `store/`, `inspect/`, `index/`, `config/`, `internal/utils`, clap, serde_json |
| `cmd/mast/` | Binary entry point — thin wrapper over `cli` | `cli/`, clap |
| `internal/utils/` | Workspace-private helpers (sort/path/serde) | stdlib |
| `bench/` | Wall-time perf-floor harness (`mast lint check` < 500ms) | stdlib |

## Where to add tests and fixtures

- **Unit tests** live inline in `src/lib.rs` under `#[cfg(test)] mod tests`. Integration tests live next door under each crate's `tests/` directory.
- **Spec fixtures** go under `lang/testutil/testdata/` — `valid/` for parser-accepted specs, `valid/goldens/` for comprehensive real-world examples, `invalid/` for error-case fixtures. Fixtures are bundled via `include_str!` in `lang/testutil/src/lib.rs`'s `read_fixture` match — when you add or remove a fixture file, update that match arm.
- **Linker tests** in `lint/tests/link_test.rs` use `mast_lang_testutil::TempProject` + `write_file` to stage specs in temp dirs. `TempProject::new()` creates an isolated root pre-seeded with a minimal `mast.toml`, and the directory is cleaned up on drop. Example:

  ```rust
  use mast_lang_testutil::{TempProject, write_file};
  use mast_lint::link;

  let proj = TempProject::new();
  write_file(&proj.path, "single.mspec",
      "spec: single\ntitle: Single spec\nstatus: active\nversion: 1\n\n\
       Rule R1 [pending]\n  Given input is provided\n  Then produce output\n");
  let graph = link(&proj.path);
  assert!(graph.errors.is_empty(), "{:#?}", graph.errors);
  ```
- **Sexp goldens.** `lang/debug/tests/dump_test.rs::corpus_goldens` walks every `.sexp` under `lang/debug/testdata/{,goldens/}` and asserts the dumper's output is byte-identical to the frozen golden. Add or remove a fixture? The walker picks it up automatically from disk.

## Common change recipes

### Adding a new lint check

Per-file checks and cross-spec checks live in different places:

- **Per-file check.** Define a unit struct in `lint/src/lib.rs`, `impl Validator` for it (`fn run(&self, spec: &SpecFile, schema: &Schema) -> Vec<Result>` plus `fn name(&self) -> &'static str`), and append `&MyCheck` to the `CORE_VALIDATORS` slice (M11 trait registry). Required-field checks run first so later checks can assume fields exist. Add a passing and a failing fixture under `lang/testutil/testdata/` and a test in `lint/tests/lint_test.rs`.
- **Cross-spec check.** Define a unit struct, `impl LinkVerifier` for it (`fn verify(&self, ctx: &VerifyCtx<'_>) -> Vec<LinkError>` plus `fn name(&self) -> &'static str`), and append `&MyVerify` to the `LINK_VERIFIERS` slice (M12 trait registry). Don't add ad-hoc validations to `lint()` or `check()`. The top-level `pub fn check(root: &str, paths: Option<&[String]>) -> Vec<Result>` is the entry point that drives discovery, per-file lint, and the linker; it is not where you add new validations. Read [`docs/adrs/001-three-phase-linker.md`](docs/adrs/001-three-phase-linker.md) before touching the linker.
- Pick the right severity (see the severity table in `lint/AGENTS.md`).

### Adding a new spec block type

This touches several crates; follow the order in `lang/AGENTS.md` (look for *"How to add a new block type"*). Summary: AST → parser → format → tests. Don't skip the format round-trip test — the formatter must be idempotent.

### Touching the grammar

`grammar/spec-v3.ebnf` is the live grammar and the contract — new productions go there (`spec.ebnf` is the frozen mast/2 historical reference; never extend it). Both carry hard line budgets enforced by `grammar/tests/line_cap.rs`; if your change pushes the live file over, remove something else to earn the space. Also update the lexer/parser to match.

## Pull request workflow

1. Fork and clone.
2. Create a topic branch from `main`.
3. Write the failing test, then the implementation.
4. Install lefthook (`lefthook install`) so pre-push runs the same checks as CI. Otherwise run `cargo test --workspace` and `./target/release/mast lint ci .` locally before pushing.
5. Open a PR against `main`. The title must be a Conventional Commit matching `^(feat|fix|docs|style|refactor|perf|test|build|ci|chore|revert)(\([^)]+\))?!?: .+` — for example `feat(lang): support dotted constraint keys`, `fix: reject duplicate Define names`, not `fix stuff`. The `pr-title` workflow rejects titles that do not match.
6. CI gates every PR. On this public repo, the `ci.yml` GitHub Actions workflow runs parallel gating jobs on every PR, including PRs from forks: `bazel` (`bazelisk test //...` with the fmt+clippy aspects from the checked-in `.bazelrc`, plus `bazel run //parity/cargo-bazel:check`), `cargo-test` (`cargo test --workspace`), `clippy` (`cargo clippy --workspace --all-targets -- -D warnings`), and `fmt-and-spec-lint` (`cargo fmt --all --check` + `mast lint ci .`), alongside the `pr-title` Conventional Commit check. All jobs must be green before merge. (PRs to the private source-of-truth repo run the same gate set via GCP Cloud Build.)
7. Merges to `main` are squash-only — the PR title becomes the single commit subject on `main`, which is what release-please parses. Only `feat:` and `fix:` commits cut a release; `chore:`, `ci:`, `docs:`, `refactor:`, `test:`, `build:`, `style:`, `perf:`, and `revert:` appear in git history but do not open a release PR. A `!` after the type (e.g. `feat!:`) or a `BREAKING CHANGE:` footer bumps the major version.
8. Address review feedback with additional commits; don't force-push during review unless asked.

Keep PR descriptions practical: what changes, why, how to verify.

## Reporting bugs and proposing features

Bugs and feature discussions belong in [GitHub Issues](https://github.com/MastSystems/mast-skills/issues). Include the smallest `.mspec` file that reproduces the problem, the exact command you ran, and what you expected to happen. Search existing issues first.

## License

By contributing to `mast-spec`, you agree that your contributions will be licensed under the Apache License, Version 2.0 that covers the project (see `LICENSE`).
