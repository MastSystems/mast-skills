# mast

[![Latest release](https://img.shields.io/github/v/release/MastSystems/mast-skills)](https://github.com/MastSystems/mast-skills/releases)
[![License: Apache-2.0](https://img.shields.io/badge/license-Apache--2.0-blue.svg)](LICENSE)
[![Claude Code plugin](https://img.shields.io/badge/Claude%20Code-plugin-D97757)](#mast-with-ai-agents)
[![CI](https://github.com/MastSystems/mast-skills/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/MastSystems/mast-skills/actions/workflows/ci.yml)

[Install](#install) · [30-second demo](#30-second-demo) · [Spec format](#what-a-spec-looks-like) · [Two file kinds](#two-file-kinds-features-and-architecture) · [CLI](#cli-tour) · [AI agents](#mast-with-ai-agents) · [Editor (LSP)](#editor-integration-lsp) · [Web UI](#web-ui) · [Library](#library) · [Architecture](#architecture)

> **mast turns the contract your code promises into a queryable, lintable corpus.**

Write one rule per paragraph in a `.mspec` file and pin it to the function that satisfies it. The linter rejects hedging words like *should* and *probably* as errors. Rename the symbol and CI tells you, by name, which spec is now lying. One `lint::check` pipeline drives the CLI, an LSP adapter, and an optional autofixer — so a diagnostic shown in the editor behaves identically to one rendered in CI.

This repository is its own canary: **78 specs** governing every byte of behavior the binary ships, every one enforced by the binary itself.

---

## Why mast

Teams shipping with AI agents — Claude Code, Cursor, Cline, Codex — hit the same wall. The agent rewrote the subsystem. Tests pass. Nobody knows whether the rate-limiter still denies inside the lock window, whether the parser still produces a non-nil AST on bad input, whether the migration is still idempotent. Docs lie because nothing rejects them. Test names lie because they're free-form English. `AGENTS.md` lies because the agent appended to it last Tuesday and nobody noticed.

Three things follow from making the contract a first-class file:

- **Drift detection without grep.** A rule pinned to `lang/parser/src/lib.rs#parse` fails CI the instant that symbol is renamed or the file deleted. `mast describe inbound lang-parser` lists every spec depending on the one that changed.
- **A linter that rejects vagueness.** Sixteen hedging words — `should`, `probably`, `roughly`, `usually`, `often`, … — are errors in rule text and constraints, case-insensitive at word boundaries. The list is `lint/src/lib.rs::WEASEL_WORDS`. There is no "warning" mode.
- **AGENTS.md as a generated artifact.** `mast context onboard` carves a sentinel zone into your `AGENTS.md`; `mast context render` populates it from the corpus deterministically (offline, no clock, no RNG). Run `--check` in CI and stale zones fail the build. The contract your agents read at session start is the contract your linter owns.

---

## Install

### `./bin/mast` shim (recommended)

```sh
./bin/mast lint ci .
```

A POSIX shim checked into this repo. Fetches the prebuilt binary pinned in `.mast-version` from GitHub Releases, verifies SHA-256, and caches it under `$XDG_CACHE_HOME/mast/<TAG>/mast`. Supports Linux x86_64, macOS x86_64, macOS arm64. Other hosts fall back to `cargo run --release -p mast`. Env knobs: `MAST_CACHE_DIR`, `MAST_FORCE_REFRESH=1`, `MAST_OFFLINE=1`. This is the recommended entry point for CI gates and read-only invocations.

### Prebuilt binary (GitHub Releases)

Every [GitHub Release](https://github.com/MastSystems/mast-skills/releases) ships `mast` for Linux x86_64, macOS Intel, and macOS Apple Silicon with a `.sha256` sidecar. This is the supported install path for macOS and Linux — Homebrew distribution has been retired in favor of pinned GitHub artifacts.

```sh
TARGET=aarch64-apple-darwin   # or: x86_64-apple-darwin, x86_64-unknown-linux-gnu
curl -L "https://github.com/MastSystems/mast-skills/releases/latest/download/mast-${TARGET}.tar.gz" | tar -xz
sudo install -m 755 mast /usr/local/bin/
```

Pin to a specific tag instead of `latest` by replacing `latest/download` with `download/v<X.Y.Z>` — this matches what the `./bin/mast` shim does via `.mast-version`.

### From source

```sh
cargo install --git https://github.com/MastSystems/mast-skills.git mast
```

### Claude Code plugin

```text
/plugin marketplace add mastsystems/mast-skills
/plugin install mast@mastsystems
```

The plugin's version is pinned to the workspace binary version on every commit to `main`. See [mast with AI agents](#mast-with-ai-agents).

---

## 30-second demo

```sh
cd your-project
echo 'specs_dir = "specs"' > mast.toml
mast context onboard                                  # carve a mast-managed zone into AGENTS.md
mast spec create rate-limiter --title "Token bucket"
mast context render                                   # populate the zone from the corpus
mast lint ci .                                        # CI gate: fmt --check + cross-spec lint
```

Sixty seconds to a working corpus. `mast lint ci .` is what runs on every PR.

---

## What a spec looks like

A spec is a single text file. Every section earns its place. `mast/3` is the only supported version — mast/1 and mast/2 are retired, and the parser rejects retired constructs with teaching errors. (The optional `lang:` header is a legacy carry-over: current scaffolds omit it entirely, and deleting the line is always valid; when present it must still read `mast/2`, the historical literal the validator pins.)

```
spec: rate-limiter
title: Token bucket rate limiter for the API gateway
status: active
version: 1
extends: gateway-base >= 1
attached_to: billing.RateLimiter

References
  $bucket @file=src/rate_limit/bucket.rs#TokenBucket
  $middleware @file=src/middleware/limit.rs#apply

Targets
  $bucket_impl @file=src/rate_limit/bucket.rs

Depends on
  api-gateway >= 1

Exports
  burst, refill_rate, exhaustion

Define
  burst: the maximum number of tokens the bucket holds at any instant
  refill_rate: the tokens added per second when the bucket is below capacity
  exhaustion: the state in which a request is denied because the bucket is empty

Boundary
  in: token accounting, refill timing, denial response shape
  out: per-tenant quota policy, billing for overage, request retry behavior

Invariant I1.capacity_fixed [active]
  the bucket capacity equals {burst} for every tenant

Invariant I2.one_token_per_request [active]
  no request consumes more than one token

Rule R1 [active $bucket]
  Given a request arrives at the gateway
  When the bucket holds at least one token
  Then one token is removed and the request is forwarded
    MUST atomic: the token decrement is atomic across concurrent requests
    MUST observability: a counter labeled tenant_id is incremented on success

Rule R2 [active $bucket $middleware]
  Cites api-gateway.R7
  Given a request arrives at the gateway
  When {exhaustion} holds
  Then the request is denied with status 429
    MUST retry_after: the response carries a Retry-After header in seconds
    MUST no_token_change: the bucket count is unchanged on a denied request
```

Five `mast/3` features carry the format:

| Feature | What it does |
|---------|--------------|
| `extends: parent >= N` | Inherit Define entries, Targets, and rule scaffolding from a parent spec with optional version floor. |
| `Exports` | Restrict which Define entries are visible to importers. |
| `Invariant I<n>.name` | Spec-wide assertions as headers in the rules section, each with an optional `[status]` chip. (The mast/2 `Invariants` preamble block is retired.) |
| `Rule R<n> [<status> $sym ...]` | Numbered rules with a required status chip — `[pending]`, `[active $anchor]`, `[amended $anchor]`, or `[retired]` — pinning active/amended rules to symbols. |
| `Cites <spec>.R<n>` | Rule-to-rule citation content-pinned by BLAKE3-256 hash in `specs/mast.lock`; goes `stale` when upstream wording changes. |

Beyond those five: an optional `When` guard sits between `Given` and `Then`, constraints carry normative prefixes (`MUST`, `MUST NOT`, `SHOULD`, `SHOULD NOT`, `MAY`), reserved dotted keys (`success.<name>`, `invariant.<name>`) name success criteria, and `|` pipe blocks hold multi-line prose (the mast/2 triple-quote `"""` form is retired).

Parsing is permissive on purpose — a spec with an empty `References` block parses but lints as an error. The live grammar is ISO 14977 EBNF in `grammar/spec-v3.ebnf` (hard line caps enforced by `grammar/tests/line_cap.rs`); `grammar/spec.ebnf` is the frozen mast/2 reference.

---

## Two file kinds: features and architecture

mast distinguishes the **feature layer** from the **architecture layer** so behavior contracts and component layout don't bleed into each other.

| Kind | Purpose | Cardinality |
|------|---------|-------------|
| `.mspec` | One feature contract per file — rules, references, citations, invariants. | Many per project. |
| `.march` | One domain's architecture per file — components, ports, edges to other domains. | One per domain. |
| `.mtypes` | The project's edge-type vocabulary — which transports a connection can take. | One per project. |

A feature spec attaches to an architecture component via the `attached_to:` header (`attached_to: billing.RateLimiter`). The L6 surface is queryable like any other facet:

```sh
mast list domains                          # one per .march file
mast list components --domain billing      # components inside a domain
mast list connections                      # every edge declared across .march files
mast list edge-types                       # vocabulary from arch.mtypes
mast describe component billing.RateLimiter
mast describe attached billing.RateLimiter # every feature spec attached here
mast graph billing.RateLimiter --edge connects --depth 2
```

The same parse/lint/format pipeline runs over all three file kinds; the layer-dispatch crate routes each to its layer-specific validators.

---

## CLI tour

`mast --help` is the closed verb set. Six global flags — `--root`, `--format`, `--quiet`, `--verbose`, `--strict`, `--color` — apply uniformly. Exit codes: `0` ok, `1` user error, `2` validation error (or a blocked agent hook), `3` internal error. `--strict` upgrades warnings to `2`. `--format json` emits exactly one JSON document on stdout.

### Validate

```sh
mast lint check .                # per-file rules + cross-spec linker
mast lint fmt --check .          # exit non-zero if any spec is not canonical
mast lint fmt .                  # rewrite specs into canonical form
mast lint ci .                   # CI gate: fmt --check then check
mast ci --gate specs             # the unified CI gate (fmt, clippy, test, machete, keep-sorted, specs)
```

Two layers run on every `lint check`. **Per-file:** 23 validators including weasel-word detection, rule-status chips, reserved `success.*`/`invariant.*` prefixes, citation structure, completeness for `active`/`amended` specs. **Cross-spec verify:** 15 sub-checks in fixed order with one-hop dependency-aware suppression for target conflicts and ref/target overlap.

### Query

```sh
mast list specs --status active
mast list rules --spec rate-limiter --status new
mast list scope --file src/parser.rs   # specs whose targets or refs intersect a changeset
git diff --name-only | mast list scope --file -

mast graph rate-limiter --edge deps                  # outbound dependency walk
mast graph data-plane --edge extends --direction in  # ancestors in the extends graph
mast graph billing.RateLimiter --edge connects       # L6 component connections

mast describe inbound rate-limiter   # depended-by, extended-by, target-shared, referenced-by, cited-by
mast describe status rate-limiter    # graduation eligibility
mast describe attached billing.RateLimiter
```

Every list subcommand accepts `--count` for an integer and `--format json` for scripting. Closed-value flags are typed at parse time. Output shape never morphs based on flag presence.

### Edit (CLI-mediated CRUD)

```sh
mast spec create rate-limiter --title "Token bucket"        # default kind: mspec
mast spec create billing --kind march                       # architecture file
mast spec read rate-limiter --with-rules --with-blocked-by  # augmented read
mast spec write rate-limiter < new-content.mspec            # overwrite via stdin
mast spec patch rate-limiter rule set-status 1 --status active
mast spec delete rate-limiter --confirm
```

Every spec-mutating operation flows through one shared pipeline: parse → per-file lint → canonical format → atomic rename. A lint error rolls the file back; the filesystem never sees an intermediate state.

### Cite, loop, serve

```sh
mast cite list                           # every rule-to-rule citation with state
mast cite ack <spec>.R<n>                # re-pin one rule's citations
mast cite ack --check                    # exit non-zero on missing-lock or unknown

mast loop run --spec rate-limiter        # event-sourced autonomous iteration runner
mast loop schedule next --format json    # AI-agnostic: which mode/model/work-unit is next?

mast serve --port 3030                   # GraphQL daemon + embedded web frontend
```

Run `mast --help` for the full verb set; nothing outside `--help` exists.

---

## mast with AI agents

The Claude Code plugin delivers three things:

**PreToolUse hooks** intercept `Read`/`Write`/`Edit`/`MultiEdit` on `.mspec`, `.march`, and `.mtypes` files. Direct edits exit 2 and redirect to the appropriate skill. Malformed payloads fail open, never closed. A SessionStart probe prints a one-line stderr hint when the `mast` binary is missing from `PATH`.

**Six skills** — three primary, two auxiliary, one machine-only:

| Skill | Purpose |
|-------|---------|
| `/mast:spec` | Read, create, rewrite, or patch any `.mspec`/`.march`/`.mtypes` file. Intent-routed: read, write, or patch mode. The only legal path to spec content. |
| `/mast:orient` | Orientation: corpus overview, spec deep-dive, task routing, code-to-spec reverse lookup, conceptual Q&A. |
| `/mast:check` | Verification: pre-push local CI (default), CI-fix, full repo audit with scored health report, pre-flight file checks. |
| `/mast:start` | First-time onboarding tutorial. Detects project state, guides the user's first session, routes to other skills. |
| `/mast:mine` | Extract a candidate `.march`/`.mtypes`/`.mspec` set from an existing codebase. Subagent-orchestrated. |
| `/mast:mast-loop` | Per-iteration protocol for `mast loop run`. Machine-only. |

**Four subagents** (`spec-author`, `spec-explorer`, `spec-red-team`, `spec-refactor`) ship under a thin contract: their `tools` allowlist is exactly `Skill`, `Bash`, `Read` — no mutating tools — so every spec mutation flows through the skills above and the hooks.

Pair the plugin with `mast context`. `onboard` carves the `<!-- MAST:BEGIN -->` / `<!-- MAST:END -->` zone; `render` populates it deterministically (offline, no clock, no RNG). Run `mast context render --check` in CI and stale zones fail the build. `mast context import` walks the other direction: existing hand-written `AGENTS.md` parses into draft `.mspec` files you graduate on your own schedule.

For non-Claude harnesses, the `mast agent hook` family is generic; the loop's `iter_runner_trait` and `mast loop schedule next --format json` give you an AI-agnostic surface any driver can implement. `AGENTS.md` itself is a cross-tool convention — Cursor, Cline, Codex, and OpenCode all read it.

---

## Editor integration (LSP)

mast ships one validation pipeline, exposed at three surfaces: the CLI, an LSP adapter, and an optional autofixer. The `diagnostic-surface` spec (v2) makes the contract normative — every diagnostic_client is a thin projection over the same `result_waist` value with no parallel finding shape.

```sh
mast lsp    # synchronous JSON-RPC server on stdio
```

The LSP adapter is built on `lsp-server` + `lsp-types` (rust-analyzer's synchronous JSON-RPC transport), so `tokio` stays out of the dep tree. It runs the existing `lint::check` over open buffers (via the `Overrides` map so unsaved bytes lint correctly) and projects each finding into an LSP diagnostic mechanically: severity maps to LSP severity, the `Range` type at `lang-ast` maps to `lsp_types::Range` with no length-to-end math, `hint` and `example` append to the diagnostic message, and `fix` (when present) surfaces as an LSP code action whose `TextEdit` shares its apply path with the future `mast lint fix` subcommand. A fix shown in your editor behaves identically when applied from the CLI.

See [`specs/lsp-adapter.mspec`](specs/lsp-adapter.mspec) (R1-R7, all active) and [`specs/diagnostic-surface.mspec`](specs/diagnostic-surface.mspec) for the binding text.

---

## Web UI

`mast serve` exposes the corpus over GraphQL (the [`projection-schema`](specs/projection-schema.mspec) spec is the single source of truth) and embeds a React + xyflow single-page app. Four views ship under [`web-frontend.mspec`](specs/web-frontend.mspec): X-Ray (every spec at a glance), Domain Graph (L6 components and edges), Feature Card (one spec's full surface), and Drift (broken pins). The frontend is read-only by design — every write goes through the CLI so the parse/lint/format pipeline owns the write path.

```sh
mast serve --port 3030 --open    # daemon + browser tab
```

In dev, a vite middleware bridges the SPA to your working-tree `mast` binary so schema changes are reflected end-to-end without a deploy step. See [`web/AGENTS.md`](web/AGENTS.md).

---

## Library

The 27-crate workspace exposes three primary public Rust crates.

### `mast-lint` — validate

```rust
use mast_lint::{check, Severity};

let findings = check(".", None);
let errors: Vec<_> = findings.iter()
    .filter(|r| r.severity == Severity::Error)
    .collect();

for f in &errors {
    eprintln!("{}:{} {:?} {}", f.file, f.pos.line, f.code, f.message);
}
```

`check` returns `Vec<Result>` where every result carries either a `file` path (per-file finding) or a `spec_id` (cross-spec finding). The linker runs corpus-wide regardless of which subset of paths you ask to lint.

### `mast-store` — query

```rust
use mast_store::Corpus;

let corpus = Corpus::load(".")?;
let importers     = corpus.importers("data-plane");           // transitive
let direct        = corpus.importers_within("data-plane", 1); // depth-bounded
let pending       = corpus.pending_rules();
let cited_by_rule = corpus.cited_by_rule("data-plane", 7);    // who cites this rule?
```

Read-only, fully materialized at construction, every facet method returns a freshly allocated slice in deterministic order. Zero third-party runtime deps except `serde` derives.

### `mast-inspect` — project

```rust
use mast_inspect::scope;
use mast_store::Corpus;

let corpus = Corpus::load(".")?;
let changed = vec!["src/parser.rs".into(), "specs/lang-parser.mspec".into()];

for entry in scope(&corpus, &changed) {
    if entry.is_spec_touched()   { println!("spec touched: {}",   entry.spec_id()); }
    if entry.is_target_touched() { println!("target touched: {}", entry.path());   }
}
```

`ScopeEntry` is a sum type with typed accessors — no discriminant exposed to callers.

---

## Architecture

Higher layers depend on lower; reverse imports are forbidden by bazel `visibility` package_groups in the root `BUILD.bazel` and the `build-topology` importer allowlists enforced by `cli/tests/it/dep_topology.rs`.

| Layer | Crates | Role |
|-------|--------|------|
| Binary | `cmd/mast` | Thin clap wiring; `target/release/mast`. |
| CLI | `cli` | Subcommand bodies for the closed verb set. |
| Daemon | `serve` | HTTP + GraphQL endpoint, embedded web assets. |
| Schema | `schema` | Canonical typed GraphQL projection — single source of truth. |
| Loop | `loop` | Event-sourced iteration runner (`events.jsonl`), runner trait, schedule cascade. |
| Projections | `inspect` | Read-only views: scope, status, graduate, pending. Pure functions over `Corpus`. |
| Validation | `lint`, `lint/export`, `lint/schema` | `lint` owns validation/linking, `lint/export` is the consumer-facing shared-types companion, and `lint/schema` holds field/severity schema data. |
| Data plane | `store` | In-memory `Corpus` over 7 entity kinds with 7 pre-built indexes. Zero third-party deps except `serde` derives. |
| Language | `lang/{token,lexer,parser,ast,format,debug,layer-dispatch,testutil}` | Lex → parse → AST → format. Idempotent formatter: `format(parse(format(parse(x)))) == format(parse(x))`. |
| Discovery | `index`, `config` | `.mspec`/`.march`/`.mtypes` walker (honors `.mastignore`); `mast.toml` loader with ancestor walk. |
| Grammar | `grammar` | ISO 14977 EBNF: `spec-v3.ebnf` (live) + frozen mast/2 `spec.ebnf`; hard line caps enforced by test. |
| Web | `web` | React + xyflow SPA, GraphQL client over `mast serve`. |

Per-crate guidance lives in nested `AGENTS.md` files. Start at [`AGENTS.md`](AGENTS.md). `forbid(unsafe_code)` on every crate root, backstopped workspace-wide by the toolchain's `-Funsafe_code` flag.

Crate naming follows one export-surface convention: the owning crate keeps the plain name, consumer-facing companions should prefer a nested `<owner>/export` crate, and the fallback when nesting is awkward is a root-level `<name>-export` crate.

---

## Project status

- **Corpus:** 78 specs governing this repo — 62 `.mspec`, 15 `.march`, 1 `.mtypes`. Status breakdown: 39 active, 20 new, 2 draft, 1 retired.
- **Workspace version:** see [`Cargo.toml`](Cargo.toml) `[workspace.package].version`. Releases are cut by `release-please` on `feat:` and `fix:` commits to `main`.
- **CI gates:** `cargo test --workspace`, `cargo clippy -D warnings`, `cargo fmt --check`, `mast lint ci .`, Conventional Commits PR-title check. Concurrency group cancels superseded runs.
- **Build:** `cargo build --workspace` · **Test:** `cargo test --workspace` · **Lint specs:** `./bin/mast lint ci .`

Origin story: the current Rust workspace is a full-parity port of an earlier Go implementation, written end-to-end by a Claude Code agent loop in **23 hours and 23 minutes** of wall clock — 130 commits, zero human edits to source. The corpus was the contract; the agent was the typist.

---

## Contributing

PR titles follow [Conventional Commits](https://www.conventionalcommits.org/) — `feat:` and `fix:` cut releases; `chore:`, `docs:`, `refactor:`, `test:`, `ci:`, `perf:`, `build:`, `style:`, `revert:` land without a version bump. CI gates on every PR to `main`. Architectural invariants live in [`specs/core.mspec`](specs/core.mspec); per-crate guidance in nested `AGENTS.md` files. See [`CONTRIBUTING.md`](CONTRIBUTING.md).

---

## License

MIT. See [LICENSE](LICENSE).
