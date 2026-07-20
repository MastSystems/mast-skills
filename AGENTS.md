# mast-spec — AGENTS.md

## Purpose

`mast-spec` is the reference implementation of the `.mspec` specification language: a Rust workspace for parsing, formatting, linting, cross-spec linking, querying, and editing spec files. Only `mast/3` is supported (mast/1 and mast/2 were retired; the parser rejects retired constructs with teaching errors). The optional `lang:` header is a legacy carry-over: when present on a `.mspec` it must still read `mast/2` (the historical literal the validator pins); current scaffolds omit it entirely, and deleting the line is always valid.

**mast/3 features:**
- `extends` — spec inheritance (parent spec ID with optional `>=` version constraint)
- `Exports` block — restricts which `Define` entries are visible to importers
- `Invariant I<n>.name` — spec-wide assertions as headers in the rules section, each with an optional `[status]` chip (the mast/2 `Invariants` preamble block is retired)
- `Rule R<n>` — named rule headers with numeric IDs and a required `[status $anchor]` chip (`[pending]`, `[active $anchor]`, `[amended $anchor]`, or `[retired]`)
- `When` clause — optional conditional guard between `Given` and `Then`
- Normative prefixes on constraints (`MUST`, `MUST NOT`, `SHOULD`, `SHOULD NOT`, `MAY`)
- Multi-level indentation (1 indent = Given/When/Then, 2 indents = constraints, deeper `|` pipe lines = multi-line prose)
- Reserved dotted constraint keys (`success.<name>`, `invariant.<name>`) and `|` pipe-block multi-line values (the mast/2 triple-quote `"""` form is retired); the formatter reflows pipe-block prose to the `line_width` budget (default 180)

This file is the entry point for AI coding agents working in this repository. Per-crate guidance lives in nested `AGENTS.md` files — read the one for the crate you're touching.

## Repository layout

| Path | Purpose | Has AGENTS.md |
|------|---------|---------------|
| `lang/` | `.mspec` language frontend (workspace member crates: `token/`, `lexer/`, `ast/`, `parser/`, `format/`, `debug/`, `testutil/`) | [`lang/AGENTS.md`](lang/AGENTS.md) |
| `lint/` | Per-file `lint()`, cross-spec `link()`, unified `check()`, single-parse `load()`, plus `lint/export/` for consumer-facing shared types and `lint/schema/` for FieldDef/Severity | [`lint/AGENTS.md`](lint/AGENTS.md) |
| `inspect/` | Read-only projections over `mast_store::Corpus` for PR scope, rule pending/status, and graduate | [`inspect/AGENTS.md`](inspect/AGENTS.md) |
| `store/` | Zero-dependency in-memory data plane: `Corpus` with named facet methods over 7 entity kinds | [`store/AGENTS.md`](store/AGENTS.md) |
| `cli/` | Clap subcommand bodies: `lint`, `inspect`, `query`, `spec`, `init`, `hook` | [`cli/AGENTS.md`](cli/AGENTS.md) |
| `cmd/mast/` | Binary entrypoint — `cargo run -p mast` (or `target/release/mast`) | |
| `index/` | `.mspec` discovery walker (`discover`, `is_spec_file`, `.mastignore`) | |
| `cfg/` | `mast.toml` loader (crate name `mast-config`); directory is `cfg/` not `config/` to dodge a `rules_rust` splicer bug — see [`cfg/AGENTS.md`](cfg/AGENTS.md) | |
| `grammar/` | ISO 14977 EBNF grammars: `spec-v3.ebnf` is the LIVE grammar (tracks the parser); `spec.ebnf` is the frozen mast/2 reference — hard line caps gated by `grammar/tests/line_cap.rs` | |
| `internal/` | Workspace-private crates: `utils` (sort/path/serde helpers), `catalog-core`/`catalog-macros` (CatalogEntry trait + registry macros), `convert`, `entity-core`, `graph-core`, `op-core` | |
| `bench/` | Perf-floor harness (mast lint check < 500ms over specs/) | |
| `specs/` | The project's own `.mspec` specifications (flat layout, filename = spec ID) | |
| `docs/` | Design notes, ADRs, type-system reflexes, plans | |
| `web/` | React + xyflow SPA implementing `web-frontend.mspec`; runs against the local `mast` CLI in dev via a vite middleware bridge | [`web/AGENTS.md`](web/AGENTS.md) |

Rust 2021 edition. Workspace dependencies in `Cargo.toml`'s `[workspace.dependencies]` — only `clap`, `toml`, `proptest`, `serde`, `serde_json`, `thiserror` are shared. Every crate root declares `#![forbid(unsafe_code)]`; the toolchain also passes `-Funsafe_code` workspace-wide (`MODULE.bazel` `rust.toolchain.extra_rustc_flags`) so a missing attribute on a new crate still fails to compile.

Crate naming follows one export-surface convention: keep the owning crate on the plain name, prefer a nested `<owner>/export` companion for consumer-facing re-exports, and fall back to a root-level `<name>-export` crate when nesting is awkward in the workspace.

## Working in this repo

- **Touching `lang/`?** Read [`lang/AGENTS.md`](lang/AGENTS.md) before changing the lexer, parser, AST, or formatter. The soft-keyword strategy (every word is an `IDENT`) and the strict block phase map are easy to break.
- **Touching `lint/`?** Read [`lint/AGENTS.md`](lint/AGENTS.md). The two layers (per-file `lint()` vs. cross-spec `link()`) are unified by `check()`, and both delegate to `load()` for a single-parse pass. Dependency-aware suppression of `target-conflict` and `ref/target-overlap` warnings is one-hop only and never rewrites severity.
- **Touching `store/`?** Read [`store/AGENTS.md`](store/AGENTS.md). Zero third-party deps, read-only `Corpus`, fresh-vec returns, and the "all cross-spec analytics go through Corpus" rule are load-bearing architectural invariants (`specs/core.mspec`).
- **Touching `inspect/`?** Read [`inspect/AGENTS.md`](inspect/AGENTS.md). Pure functions over `mast_store::Corpus`, no filesystem access.
- **Querying the spec corpus?** Use `mast_store::Corpus` facet methods or the `mast list` / `mast describe` / `mast graph` CLI — never traverse AST/SpecGraph directly. Architectural invariant in `specs/core.mspec`.
- **Reading or editing `.mspec` files as an agent?** Use the `/mast:spec` skill (spec-access). Direct `Read`/`Edit`/`Write` on `.mspec` is blocked by a PreToolUse hook when the workflow is active.
- **Adding a CLI command?** Implementation lives in `cli/`; `cmd/mast/src/main.rs` stays a thin wiring layer (`std::process::exit(mast_cli::run(Cli::parse()))`).
- **Adding a `.mspec` language feature?** It almost always touches `grammar/spec-v3.ebnf` — the live grammar; `spec.ebnf` is the frozen mast/2 reference (mind the line caps gated by `grammar/tests/line_cap.rs`), then `lang/` (lex → parse → AST → format, in that order), then `lint/` (validation). The parser must accept "semantically suspect" input and defer rejection to the linter.
- **Writing source comments or context files?** Source comments and context files are written as-if-public; the mirror's forbidden-strings verifier is the backstop, not the policy.

## Type-system reflexes

The five reflexes (ADTs, parametricity, purity, monads, type-driven design) that drove the Rust port are documented in [`docs/TYPE_SYSTEMS_REFLEXES.md`](docs/TYPE_SYSTEMS_REFLEXES.md). Iters performing structural cleanup MUST consult this doc before designing data types or signatures.

[`PRINCIPLES.md`](PRINCIPLES.md) is the practical distillation: the layered-architecture, code-style, and review conventions for this repo (Rust toolchain + `web/` SPA), each reflex anchored to the crate, spec, or CI gate that enforces it, plus a "code smells → reflexes" review table.

## Tech debt backlog

Known build-time, autogen, and vertical-slice consolidation opportunities are tracked in [`docs/TECH_DEBT.md`](docs/TECH_DEBT.md), organised into seven tiered PRs (quick build wins → GraphQL feature-gating → baseline binary → code deletions → `schema_bridge.rs` collapse → test consolidation → payload-envelope refactor). Consult this doc before opening a refactor/perf PR so the work is sequenced consistently and doesn't fight the `cli-schema-client` spec amendment in Tier 5.

## Agent behavior

- **Bias toward action over clarification.** When exploring a codebase or answering research questions, use subagents to explore rather than asking clarifying questions. Investigate first, ask only when genuinely stuck.
- **Autonomous loop advancement.** When running autonomous loops with a progress doc, actually advance to the next task after completing one. Never declare DONE without checking for remaining tasks. If a task is blocked, note the blocker and move to the next task.
- **Loop scope guards.** Done-when criteria must be verified with concrete checks (run tests, grep for patterns, compile) — not by self-assessment. If two consecutive iterations produce no measurable progress, emit a BLOCKED note and skip to the next task. Each task should touch no more than 10 files; split larger tasks.

## Rust conventions

- **`slices` over `sort`.** Use `Vec::sort` / `slices::sort_unstable` and the `mast-internal-utils::sort` helpers (`sorted_keys`, `sorted_keys_by`) rather than ad-hoc orderings, matching the existing style in `store/` and `lint/`.
- **`thiserror` for rich error enums.** M29 migrated all crate-public error types to `thiserror`-derived enums; new errors should follow the same pattern (named variants, derive `#[derive(Error, Debug)]`, source field via `#[from]`).
- **`forbid(unsafe_code)` on every crate root.** Enforced by the toolchain's `extra_rustc_flags = ["-Funsafe_code"]` in `MODULE.bazel` — a missing per-file attribute still fails to compile because the flag is applied at the crate level.
- **`serde_json` for any `--format json` branch.** Don't hand-roll JSON escapes — every CLI JSON branch uses `serde_json::json!(...) + serde_json::to_string`.

## CI workflow changes

- When modifying CI workflows, always verify: (1) `GITHUB_TOKEN` has the required permissions, (2) git operations work in CI's detached HEAD state, (3) `if`-condition logic is correct (no silent skips), and (4) local `cargo test --workspace` and `mast lint ci .` still match the CI steps. Push CI fixes as single atomic commits to minimize fix cycles.

## Testing

- For E2E and integration tests, use real backend logic with fakes at external boundaries — not seeded or mocked data. Never substring-match when exact matching is needed.
- `lint/` and `inspect/` tests use `mast_lang_testutil::write_file(dir, name, content)` and `TempProject::new()` to stage specs under temp dirs — don't hand-roll file writes in new tests.
- Per-file lint tests construct `SpecFile` values in-memory and call `lint()` directly; linker and check tests use real file I/O under temp dirs.

## Commit & PR conventions

- **Conventional Commits required.** PR titles must match `^(feat|fix|docs|style|refactor|perf|test|build|ci|chore|revert)(\([^)]+\))?!?: .+`. Enforced by `.github/workflows/pr-title.yml` (runs on every `pull_request` event via `amannn/action-semantic-pull-request@v5`). `specs/release-conventions.mspec` is the normative spec.
- **Commit without asking.** When asked to commit, commit all changes without asking for confirmation unless there are untracked files that seem unrelated to the task.
- **Squash-only merges.** The PR title becomes the commit subject on `main`, which is what release-please parses to cut release PRs.
- **Only `feat:` and `fix:` cut releases.** `chore:`, `ci:`, `docs:`, `refactor:`, `test:`, `style:`, `perf:`, `build:`, `revert:` are visible in git history but do not trigger a release PR. A `!` after the type/scope or a `BREAKING CHANGE:` footer bumps the major version.
- See [`CONTRIBUTING.md`](CONTRIBUTING.md) for the human-facing version.

## Tooling

- **Run mast without compiling:** `./bin/mast <args>` — POSIX shim that fetches the prebuilt binary pinned in `.mast-version` from GitHub Releases, verifies SHA-256, and caches it under `${MAST_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/mast}/<TAG>/mast`. Supports `Linux x86_64`, `Darwin x86_64`, `Darwin arm64`. Other hosts fall back to `cargo run --release -p mast`. Env knobs: `MAST_CACHE_DIR`, `MAST_FORCE_REFRESH=1`, `MAST_OFFLINE=1`. This is the recommended entry point for read-only invocations and CI gates.
- **Build:** `cargo build --workspace`
- **Tests:** `cargo test --workspace`
- **Build the binary (release):** `cargo build --release -p mast` → `target/release/mast`
- **Run the binary against working-tree code (use when testing changes to mast itself):** `cargo run -p mast -- <args>` (or `cargo run --release -p mast -- <args>`).
- **Lint specs (CI mode — format-check + linker):** `./bin/mast lint ci .`
- **Per-file + linker check:**
  - Human-readable: `mast lint check .`
  - Structured (for programmatic consumers): `mast lint check --format json .` — emits `{"findings":[{"code":"...","severity":"...","spec":"...","file":"...","line":N,"col":N,"message":"...","hint":...,"example":...}],"summary":{"error":N,"warning":N}}` on stdout
  - Exit codes: `0` = clean or warnings-only; `2` = any error (or any finding with `--strict`); `3` = IO failure
  - Prefer `--format json` for programmatic consumers — stable codes, not grep-fragile prose
- **Check formatting only:** `./bin/mast lint fmt --check .`
- **Format in place:** `./bin/mast lint fmt .`
- **List corpus records:** `mast list specs|rules|refs|targets|deps|defines|invariants|extends|cites|symbols|pending|scope|components|connections|domains|edge-types ...` — every subcommand supports `--root` and `--count`. The four L6 subcommands (`components`, `connections`, `domains`, `edge-types`) project the architecture layer surfaced by `.march` / `.mtypes` files per `lang-march` R14.
- **Graph traversal:** `mast graph <id> --edge deps|extends|cites|connects [--direction in|out] [--depth N]`. For `--edge connects`, the `<id>` is a dotted `<domain>.<component>` and the walk yields component IDs (lang-march R14 / R21).
- **Structured projections:** `mast describe stats|inbound|cited-by|status|graduate|component|domain|attached ...`. `mast describe attached <spec-id>` returns the L6 attachment set (explicit `attached_to:` values or implicit cross-layer refs) per lang-march R15.
- **CRUD on specs:** `mast spec create|read|write|patch|delete ...` (per `spec-access`; mediated by the `/mast:spec` skill). `spec create` accepts `--kind mspec|march|mtypes` (default `mspec`) per cli-api-contract R16.
- **CI gates on PRs to `main`:** GCP Cloud Build orchestrates CI (config private). Every gate runs on every build; a Bazel HTTP remote cache (4-day object TTL) absorbs the no-op case for bazel targets, and pnpm/vite caching does the same for the web step. The rust steps cover clippy / test / build / spec-lint (including schema-drift check against committed `schema.graphql`); the web step runs pnpm install / codegen / typecheck / build. On the public repo, a GitHub Actions workflow (`ci.yml`) runs the bazel / cargo-test / clippy / fmt + spec-lint gates on every mirror PR. `pr-title.yml` (Conventional Commit title check) stays in GitHub Actions YAML. `specs/ci-gates.mspec` is the normative spec.
- **Release automation:** `googleapis/release-please-action@v4` via `.github/workflows/release-please.yml`, driven by `release-please-config.json` and `.release-please-manifest.json` (`release-type: simple`, `bump-minor-pre-major: true`). Workspace version pinned in `Cargo.toml` `[workspace.package].version`.

## What NOT to do

- Don't add keyword token types to the lexer — all words stay `Type::Ident`, resolved by the parser via string comparison. See `lang/AGENTS.md`.
- Don't validate semantics in the parser — that's `lint/`'s job. The parser must produce a non-nil partial AST even on error for IDE integration.
- Don't import `cli/` or `cmd/` from `lang/`, `lint/`, `inspect/`, `store/`, or `index/` — they're libraries. Enforced by bazel `visibility` package_groups in the root `BUILD.bazel` (`cli_consumers`, `lint_consumers`, `store_consumers`, `lang_*_consumers`); a forbidden dep edge fails at `bazel build` analysis time.
- Don't exceed the grammar line caps (200 hard for both `.ebnf` files, 190 headroom for the live `spec-v3.ebnf`; enforced by `grammar/tests/line_cap.rs`). New grammar surface goes in `spec-v3.ebnf`, never the frozen `spec.ebnf`.
- Don't bypass `index::discover()` to walk the filesystem yourself. It is the sole discovery path.
- Don't add third-party dependencies to `store/` — it is zero-deps by spec (`data-plane`); only `serde` is in the workspace allowlist.
- Don't `unsafe` — toolchain-level `-Funsafe_code` (`MODULE.bazel` `rust.toolchain.extra_rustc_flags`) plus `#![forbid(unsafe_code)]` on every crate root.
- Don't rewrite a finding's `Severity` downstream of the emitter. `check()` copies severities from `lint()` and the linker verify phase without inspection.

<!-- MAST:BEGIN -->
<!-- MAST:GENERATED -->
<!-- This zone is auto-generated by `mast context render`. Do not edit by
     hand -- re-render replaces between MAST:BEGIN and MAST:END only. -->

## Specs governing `.` (85 of 85)

### Active (69)

| Spec                       | v | Title |
|----------------------------|---|-------|
| `manager-layer`            | 4 | Manager layer: Repository access control, Manager trait, apply... |
| `cli-api-contract`         | 6 | Top-level CLI surface -- namespaces, global flags, exit codes, and... |
| `mast-governance`          | 1 | mast-spec project governance constitution |
| `manager-transact`         | 2 | Transactional atomicity: transact method, validation-inside-lock,... |
| `lang-march`               | 1 | L6 architecture layer: .march file format, unified parser entry with... |
| `data-plane`               | 3 | Queryable data plane: zero-dependency in-memory store with named facet... |
| `gov-constitution`         | 2 | Constitution spec kind: Tiers block, tier total order, and kind-indexed... |
| `gov-linker-verify`        | 1 | Governance linker verify: GovernanceIndex, roots overlap, compliance... |
| `lang-parser`              | 2 | Parser contract and structural guarantees |
| `gov-compliance`           | 1 | Compliance certification: certify/pending/waive states, ratchet... |
| `lint-kind-dispatch`       | 1 | Kind-indexed per-file lint dispatch: SpecKind enum, exhaustive... |
| `gov-domain-enforcement`   | 1 | Domain enforcement: roots, enforces headers, governance binding through... |
| `corpus-graph-unification` | 2 | Corpus graph unification: typed-graph ADT for the data plane with... |
| `build-topology`           | 14 | Package dependency topology: who may import whom in the mast toolchain |
| `gov-cli`                  | 1 | Governance CLI surface: list constitutions, describe governance,... |
| `lang-lexer`               | 2 | Lexer tokenization contract and soft-keyword strategy |
| `lint-linker-verify`       | 3 | Verify-phase sub-check catalog: missing deps, unresolved refs, target... |
| `lint-per-file`            | 2 | Per-file validator catalog: Lint contract, Result shape, severity... |
| `cites`                    | 1 | Rule-to-rule citations with content-pinning via mast.lock |
| `lang-format`              | 1 | Canonical formatter and idempotency law |
| `projection-schema`        | 6 | Canonical typed projection layer: GraphQL schema as the single source... |
| `lang-ast`                 | 2 | AST data model and position tracking |
| `custom-headers`           | 2 | Unified header fields with core and extension schemas |
| `lang-sci`                 | 4 | Language augmentation: success criteria, invariants, and multi-line... |
| `lint-linker-phases`       | 2 | Three-phase linker contract: collect, resolve, verify |

_... and 44 more active specs. Run `mast list specs --status active` for the full list._

### Pending (10)

| Spec                      | v | Title |
|---------------------------|---|-------|
| `corpus-encoding`         | 1 | Corpus encoding: ASCII-only input contract enforced by the AsciiBuffer... |
| `inspector`               | 1 | mast-inspector: GitHub Actions spec compliance certification agent |
| `inspector-certification` | 1 | Inspector certification engine: anchor writes, chip transitions,... |
| `march-typing`            | 2 | Component type system for .march: polymorphic keywords, composes... |
| `mast-bot-automation`     | 1 | mast-bot identity and autonomous loop CI workflow |
| `op-core`                 | 5 | Operation core: infrastructure vocabulary for the operation lifecycle,... |
| `spec-access-enforcement` | 1 | PreToolUse hook enforcement and CLI-mediated spec access skill files |
| `subagent-contract`       | 1 | Mast subagent role and tool-allowlist contract |
| `type-reflexes`           | 1 | Type-system reflexes: ADT, typed-id, purity, and single-home invariants... |
| `web-frontend`            | 4 | Web frontend SPA: React rendering four views (X-Ray, Feature Card,... |

### Draft (3)

| Spec                 | v | Title |
|----------------------|---|-------|
| `core`               | 1 | Core architectural invariants |
| `foreign-blind-eval` | 1 | Foreign-blind eval harness: hermetic ship-bundle sandboxes, blind-agent... |
| `next-projection`    | 1 | mast next -- stateless ranking surface for actionable corpus... |

### Retired (3)

| Spec                    | v | Title |
|-------------------------|---|-------|
| ~~`cli-schema-client`~~ | 1 | CLI GraphQL bridge spec -- superseded; schema_bridge.rs deleted, CLI... |
| ~~`mast-loop`~~         | 1 | mast loop: context-aware autonomous iteration DAG with event-sourced... |
| ~~`rust-rewrite`~~      | 1 | Full-parity Rust port of the mast toolchain |

Specs MUST be read/written via `mast spec read|create|write|patch|delete` -- parse, lint, format runs before bytes land on disk.

## Discovering the CLI

- `mast --help` lists the closed top-level command set (verbs and noun-groups).
- `mast <command> --help` lists subcommands and flags within a group -- e.g. `mast spec --help`, `mast list --help`, `mast describe --help`, `mast context --help`.
- The closed verb set is normative -- if a command is not surfaced by --help, it does not exist. Agents MUST NOT invent CLI invocations.

## Discovery pointers

- `mast spec read <id> [--with-rules]` -- full spec content.
- `mast spec read <id> --with-blocked-by` -- non-Active specs in this one's transitive `Depends on` and `extends` closure; empty = ready to ship.
- `mast describe cited-by <spec> R<n>` -- rules elsewhere that cite this rule (content-pinned).
- `mast describe cites <spec> R<n>` -- what a rule depends on.
- `mast describe inbound <id>` -- every inbound relationship for a spec.
- `mast graph <id> --edge deps --direction out` -- walk the dependency graph.
<!-- MAST:END -->
