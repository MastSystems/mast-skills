# Tech debt — build, autogen, and vertical-slice consolidation

Findings and recommendations from a 5-agent audit of the workspace (2026-05),
**reconciled 2026-06-16** against the landed schema crate split (ADR-014 /
ADR-015 / ADR-016, branch `swarm/unified-write-dispatch`) and the retirement of
the `cli-schema-client`, `mast-loop`, and `rust-rewrite` specs. Each tier is a
coherent unit of work and can ship as a separate PR.

**Headline update (2026-06):** the original headline — "remove the
`schema_bridge.rs` DTO bridge between the CLI and the schema" — is **DONE**.
`cli/src/schema_bridge.rs` no longer exists, and the `cli-schema-client` spec is
**retired** (`mast list specs --status retired`: "CLI GraphQL bridge spec --
superseded; schema_bridge.rs deleted, CLI now calls Corpus facets directly").
The CLI read path now runs the GraphQL schema **in-process** via
`mast_schema::execute_sync` injected from `cmd/mast`
(`cli/src/read_transport.rs`, ADR-009-A1 Phase 2) — i.e. the bridge's DTO +
`into_record` boilerplate was deleted and the executor moved in-process, rather
than the "revert to direct catalog reads" path Tier 5 originally proposed. See
Tier 5 below for the full superseded record.

> **Cross-ref drift:** `AGENTS.md` ("Tech debt backlog") still describes the
> seven tiers as "… `schema_bridge.rs` collapse → test consolidation → …" and
> refers to "the `cli-schema-client` spec amendment in Tier 5." Both are now
> stale (the bridge is deleted; the spec is retired, not amended). Update on the
> next AGENTS.md pass.

## Tier 1 — Quick build/test wins (low risk) — **shipped**

Pure config edits. No archtest or spec impact. A 2026-05 re-audit found
most of this tier already landed and several rows had drifted (they cite
`.github/workflows/rust-ci.yml`, which no longer exists — Rust CI moved to
GCP Cloud Build in `cloudbuild.yaml`). Status verified again 2026-06.

| # | Change | Status | Evidence |
|---|--------|--------|----------|
| 1 | `axum` `default-features = false` + curated feature list (kills `tungstenite` WS + duplicate `thiserror`/`rand`) | **Shipped** | `Cargo.toml:63` (`default-features = false`, curated `http1`/`tokio`/`json`/`matched-path`/`query`/`tracing`) |
| 2 | `tokio` minimal feature set (drop `["full"]`) | **Shipped** | `Cargo.toml:103` (`["rt-multi-thread","net","time","signal","macros"]`). NB: `tokio` is still in `[workspace.dependencies]`, but that is opt-in — only a few crates declare it (`serve`, `persist`, `cli`, `manager`, `internal/op-core`), so moving it local is cosmetic, not a build win. |
| 3 | Drop `tower-http` `"trace"`, `serde_json` `"preserve_order"`, `rust-embed` defaults | **Shipped** | `tower-http` is `["cors"]`-only (`Cargo.toml:108`); `serde_json` is `{ version = "1" }` (`Cargo.toml:93`) |
| 4 | Add `[profile.dev]` / `[profile.test]` (`line-tables-only`, `codegen-units = 256`, `incremental`) | **Shipped** | `Cargo.toml:117` (`[profile.dev]`), `:123` (`[profile.test]`), plus a hardened `[profile.release]` at `:151` and a `[profile.ci-release]` at `:161` |
| 5 | Replace `cargo install cargo-machete` with a prebuilt install action | **Obsolete** | referenced a deleted GitHub Actions workflow; machete now runs as a Bazel aspect under Cloud Build |
| 6 | Cache the release-binary artifact by content hash | **Obsolete** | no GitHub Actions release-binary job exists; the Bazel HTTP remote cache + `--remote_download_minimal` (`.bazelrc`) now absorb the no-op case |
| 7 | Drop the orphan `check` job | **Obsolete** | the separate `check` job no longer exists; Cloud Build runs a single unified `bazel test` with the clippy + fmt aspects |

Net: the dev/test build is already trimmed. Remaining build-perf headroom
is on the web frontend (Tier 7, also shipped) and in Tier 2 below.

## Tier 2 — Feature-gate the GraphQL stack — **still open (re-scope first)**

Original proposal: move `mast-schema`, `mast-serve`,
`internal/catalog-macros`, `internal/catalog-core`, and the (now-deleted)
`cli/src/schema_bridge.rs` behind a `graphql` cargo feature, default-on for
releases but opt-out for clippy / fmt / non-schema crate tests.

Why it mattered: touching `schema/src/l7.rs` triggered a recompile of
async-graphql + the monolithic `mast-schema`; touching
`internal/catalog-macros/src/lib.rs` rebuilt **store + inspect + schema + cli**
because every catalog impl re-derives `SchemaField`.

**2026-06 status — the schema crate split (ADR-015/016, P2-T1…T4) materially
changed this tier's cost model.** `mast-schema` is now four crates (workspace
members `schema`, `schema/export`, `schema/read`, `schema/write`; plus
`schema/spike` from P2-T0):

- `mast-schema-export` (`schema/export/`) — shared GraphQL vocabulary (scalars,
  `MutationResult`, typed `Finding`); no heavy backing.
- `mast-schema-read` (`schema/read/`) — `QueryRoot` + read resolvers + the
  catalog registry over the `Corpus` (CQRS read half; no manager edge).
- `mast-schema-write` (`schema/write/`) — `MutationRoot` shell (CQRS write half;
  the sole `mast-manager-core` edge).
- `mast-schema` (`schema/src/`) — facade that re-exports the three and assembles
  the async-graphql `Schema`; existing consumers import it unchanged.

The split already narrows the blast radius: a `schema/read/` edit no longer
rebuilds the write side, and vice versa. The remaining feature-gate value is
narrower than originally framed — touching `internal/catalog-macros` still
fans out, and clippy/fmt/non-schema tests still link async-graphql transitively
through the facade. **Re-scope before doing this work:** a `graphql` feature on
the facade + `catalog-macros` consumers is still worth measuring, but the
"38 s recompile of the whole `mast-schema`" justification no longer holds —
re-measure against the split crates first.

## Tier 3 — Baseline binary — **shipped**

Shipped on branch `claude/optimize-codebase-architecture-g78ha` (2026-05);
hardened since (release-please bumps `.mast-version` inside the release PR,
`a5fc69c`). `bin/mast` is a POSIX shell shim that reads `.mast-version`, fetches
the prebuilt binary from the matching GitHub release, verifies SHA-256, caches
it under `${MAST_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/mast}/<TAG>/mast`,
and `exec`s. Supports `Linux x86_64`, `Darwin x86_64`, `Darwin arm64`;
falls back to `cargo run --release -p mast` on other hosts or when
`MAST_OFFLINE=1` is set with no cached binary. The read-only gates route through
`./bin/mast`; the `test` and `clippy` gates intentionally stay on `cargo run`
so they exercise working-tree code. A `bump-mast-version` job in
`.github/workflows/release-please.yml` keeps `.mast-version` pinned after each
release.

**Outstanding drawbacks (carried forward):** cross-platform matrix gaps
(no Windows, no linux-arm64, no linux-musl); first-fetch latency
~5–10 s; no provenance signing beyond SHA-256 — consider `cosign` later.

## ~~Tier 4 — Vertical-slice code deletions~~ *(struck — claims did not survive verification)*

A 2026-05 re-audit found that most targets in this tier had real consumers
or were false positives due to line-number drift. Note that **this whole tier
referenced the now-deleted `cli/src/schema_bridge.rs`** (see the
`default_exports_*` row) — those consumers are gone with the bridge, so the
"actually safe to remove" set has shifted. Only the two language-layer items
below were re-confirmed live in 2026-06:

| Target | Original claim | Actual finding |
|---|---|---|
| `Block` trait + 6 impls | Zero consumers | **False positive** — trait was never defined; `BlockKind` enum exists there and is actively used |
| `default_exports_*` helpers | Tests are the only consumer | **Moot** — was called from `cli/src/schema_bridge.rs` (now deleted) and `cli/src/query.rs`; re-audit against current `cli/src/` if revisited |
| `LintError::Other` variant | No producer | **Confirmed dead** — never constructed; ~5 LOC |
| `*_by_status` typed/string pair | Only one reaches the CLI | **Both used** — string variant in `cli/src/spec.rs`, typed in `cli/src/query.rs` |
| Collapse `parse` / `parse_str` | Three entry points, same engine | **Both have 20–30 call sites each** — not redundant |
| `parse_tokens_test.rs` drop 4 | Tests an internal-impl invariant | **All 5 tests load-bearing** — smoke + dispatch totality + backwards compat |
| Merge `parse_test.rs` ↔ `parser_test.rs` | ~8 near-duplicate cases | **Controlled overlap only** — same-named tests have different inputs and assertions |
| `walk_nodes` | Test-only consumer | **Confirmed test-only** — no CLI surface; ~10 LOC |

**What's actually safe to remove:** `LintError::Other` (~5 LOC) and
`walk_nodes` (~10 LOC). Total ~15 LOC, not 900–1,000. Not worth a
dedicated PR — fold into the nearest relevant fix if either becomes
a nuisance.

## ~~Tier 5 — The schema_bridge collapse (the big one)~~ — **SUPERSEDED / DONE**

This tier's premise no longer exists. `cli/src/schema_bridge.rs` has been
**deleted** and `specs/cli-schema-client.mspec` is **retired** (title:
"CLI GraphQL bridge spec -- superseded; schema_bridge.rs deleted, CLI now calls
Corpus facets directly"). The "amend `cli-schema-client` R1" coordination this
tier hinged on is gone — there is no spec left to amend.

**What actually happened (vs. the original plan):** the resolution was
**ADR-009-A1 Phase 2 (in-process GraphQL), not the "revert to direct catalog
reads" recommendation #2.** The ~1,139 LOC of DTO + `into_record` boilerplate
was deleted, but the GraphQL surface stayed on the read path — it now runs
**in-process** (`mast_schema::execute_sync`, injected from `cmd/mast`) via
`cli/src/read_transport.rs`, with one renderer per response shape. The
`mast-cli` library itself stays schema-free / tokio-free; the executor is
injected as an `InProcessExec` callback (`presentation-layer` v3
`read_dispatch`). So the retirement note's phrase "calls Corpus facets directly"
is slightly imprecise against the code — the CLI calls the in-process schema,
which projects the `Corpus` — but the load-bearing change (no bridge, no DTO
round-trip, schema built once per process) shipped.

**Original recommendations, for the record (all now resolved or moot):**

1. ~~Amend `cli-schema-client` R1: weaken "thin GraphQL client" to "thin catalog
   client."~~ Moot — spec retired.
2. ~~Replace bridge calls with direct `<CatalogEntry as Read>::read`.~~ Resolved
   differently — bridge deleted; reads run in-process GraphQL.
3. ~~Hoist schema construction to `OnceLock` (was 22 `CliSchema::new()` per
   process).~~ Resolved — the in-process executor is injected once from
   `cmd/mast`.
4. Keep one parse-resolve round-trip parity test asserting catalog `Output`
   types match the GraphQL field shape — **still valid discipline**, see the
   GraphQL golden-regen note under "New debt" below.
5. Commit the SDL to the repo and assert byte-equality — **shipped**: the schema
   is committed as `web/schema.graphql` and there is a schema-drift check in CI
   (Cloud Build rust steps "schema-drift check against committed
   `schema.graphql`", per AGENTS.md Tooling).

**The CQRS migration-risk notes from the original tier now live in the
unified-write-dispatch effort** (`docs/unified-write-dispatch-progress.md`,
ADR-013/015/016): `MutationRoot` is still an `EmptyMutation` in the facade until
P2-T12 wires the real merge-mask resolvers; `SpecData.formatted` stays needed
for the write/preview path. Track those there, not here.

## Tier 6 — Test binary consolidation — **largely shipped; residue re-targeted**

The original count (`find . -path "*/tests/*.rs"` = 132 separate integration-test
binaries) is **stale**. As of 2026-06 there are **~44 top-level integration-test
binaries** (excluding `web/` and worktrees), and `cli/tests/` is a **single
binary** (`cli/tests/it.rs`) with a structured `it/` submodule
(`cli/tests/it/{cli_api_contract,cli_lang_march,cli_loop,cli_query,cli_spec,…}.rs`
+ `dep_topology.rs`). The 42 auto-named `r<N>_…` per-rule binaries the doc
described are gone — folded into the `it` binary. So items 1 and 2 are
effectively **done**.

Remaining / re-scoped:

1. ~~Collapse `cli/tests/` to ~6 grouped binaries.~~ **Done** — `cli/tests/` is
   one `it.rs` binary with grouped submodules.
2. Move `mast_bin()` subprocess tests into `cmd/mast/tests/` — **needs
   verification**: the `cli/tests/it/` modules subprocess via the injected
   executor; confirm whether any still reach up a parent dir for
   `CARGO_BIN_EXE_mast` before claiming closed.
3. Promote stable serde round-trip tests
   (`lang/ast/tests/serde_test.rs`, `lint/tests/serde_test.rs`) to
   `#[cfg(test)]` modules inside `src/` — one compile unit, no separate
   link. **Needs verification** — confirm these files still exist and link
   separately.
4. ~~Lower `internal/archtest/tests/test_binary_cap.rs:69` cap from 50 → 30.~~
   **STALE** — `internal/archtest` no longer exists as a crate, and
   `test_binary_cap.rs` is gone. The architectural-invariant tests it held
   (e.g. dep-topology) now live in `cli/tests/it/dep_topology.rs`. **New
   follow-up:** if a per-binary cap is still wanted, re-home it next to
   `dep_topology.rs` — but the consolidation it was meant to enforce already
   happened.
5. Delete schema-completeness tests that build a full `Schema` per test — **the
   named files are stale paths** (`internal/archtest/tests/...` no longer
   exists). The data-golden parity now lives under `schema/tests/graphql_goldens/`
   + `schema/tests/it/` after the crate split. Re-identify the heavy
   build-a-full-Schema tests against the current `schema/tests/` layout before
   acting. **Needs verification.**

Each removed test binary still saves a full async-graphql link pass, so the
residual items (2, 3, 5) retain value — they just need re-targeting to the
post-split, post-consolidation file layout.

## Tier 7 — Web frontend bundle wins (low risk) — **shipped**

All three landed and were re-verified against `web/` (2026-06):

| # | Change | Status | Evidence |
|---|--------|--------|----------|
| 1 | Gate production source maps behind `DEBUG_BUILD` | **Shipped** | `web/vite.config.ts:34` (`sourcemap: process.env.DEBUG_BUILD === "true"`) |
| 2 | Code-split the five views with `lazyRouteComponent` + `manualChunks` for the graph stack and React | **Shipped** | `web/src/router.tsx:5,16-23` (all five views via `lazyRouteComponent`), `web/vite.config.ts:41` (`manualChunks`) |
| 3 | Skip `graphql-codegen` when its inputs are unchanged | **Shipped** | `web/scripts/codegen-if-changed.mjs` present; wired in `web/package.json` |

Not done (deferred, needs measurement): per-view `React.memo`/`useCallback`
on the xyflow canvas and decoupling the d3 force sim from edge-kind
toggles in `XRay.tsx` — runtime smoothness, not bundle size.

## NEW — Crate-split completion debt (unified-write-dispatch, in-flight)

The schema crate split (ADR-015/016, cards P2-T1…T4) landed but left a handful
of completion debts. These are tracked in detail in
`docs/unified-write-dispatch-progress.md` as **REMEDIATION-1** (a single
dispatched-but-not-yet-landed card as of 2026-06-16 — only docs commits sit
between RT-2a `e7d8a55` and HEAD). Captured here for the workspace-level backlog:

1. **`dep_topology` allowlist drift (BLOCKING).** `mast-schema-export`
   (`schema/export/Cargo.toml:16`) and `mast-schema-read`
   (`schema/read/Cargo.toml:19`) both import `mast-internal-graph-core`, but the
   `allowed_graph_core_importers` allowlist in `cli/tests/it/dep_topology.rs:277`
   still names only the pre-split `mast-schema` (and `mast-store-export`). The
   archtest is RED until the two new crates are added there **and** mirrored into
   `specs/build-topology.mspec`. Swarm-introduced; verified real.
2. **Duplicate `MutationResult`.** It is now defined twice:
   `schema/export/src/mutation_result.rs:11` (the canonical home, re-exported by
   the facade at `schema/src/lib.rs:48`) **and** still defined at
   `schema/src/mutation.rs:118`. Collapse `mutation.rs`'s copy to
   `pub use mast_schema_export::MutationResult;` and repoint `serve`'s import.
3. **`schema/export/BUILD.bazel:12` is `//visibility:public`.** Should be scoped
   to its real consumers (`["//schema:__subpackages__"]`) so the topology fence
   isn't defeated. **Latent repo-wide gap (verified):** `//visibility:public` is
   *not* unique to `schema/export` —
   `grep -rn '//visibility:public' --include=BUILD.bazel` shows it on most
   `*/export` leaves (`lint/export`, `inspect/export`, `store/export` peers) and
   several `internal/*` and root targets. The Cargo-level archtest cannot catch a
   too-broad Bazel visibility, so this is a standing hole. The narrow fix is
   `schema/export`; the broader question — should the other `*/export` leaves get
   scoped visibility too? — is a separate topology-hardening task worth a
   dedicated pass.

## NEW — GraphQL data-golden regen discipline

`schema/tests/graphql_goldens/{specs,domains,components,connections,defines}.json`
are committed **data** snapshots, distinct from the SDL-shape drift test. They
drift whenever the corpus or vocabulary changes (e.g. the `new`→`pending`
rule-status rename, `6052fb3` / `a4ba402`) and must be regenerated with
`UPDATE_GRAPHQL_GOLDENS=1 cargo test -p mast-schema graphql_golden` **on a clean
tree** (untracked WIP specs would pollute the snapshot). This is a recurring
maintenance tax, not a one-time fix — any spec/corpus change that touches a
projected field re-runs it. It is the standing regen step in
`docs/unified-write-dispatch-progress.md` ("How to resume"); flagged here so it
isn't rediscovered as a surprise CI red.

## NEW — Pending write-side input types (slated, not debt yet)

`schema/src/mutation.rs` still carries the **pre-merge-mask** input types
(`PatchOp` enum at `:58`, `PatchSpecInput` at `:89`, plus `WriteSpecInput` /
`CreateSpecInput` / `DeleteSpecInput`). ADR-015 supersedes the `@oneof`
discrete-op `PatchOp` wire with a selected-merge-mask (`FieldUpdate` +
`MaskField`), and the `MutationRoot` shell in `schema/write/src/lib.rs` is an
`EmptyMutation` placeholder until **P2-T12** wires the real resolvers. These are
**planned-replacement** surfaces, not orphaned debt — they will be displaced by
the Phase-2 write work. Listed for visibility so a code-deletion pass doesn't
prematurely rip them out; track replacement via the unified-write-dispatch
plan, not here.

## Execution order (revised 2026-06)

Most of the original sequence has shipped. Remaining live work:

1. **REMEDIATION-1** (in-flight, `docs/unified-write-dispatch-progress.md`):
   `dep_topology` allowlist + `MutationResult` collapse + `schema/export` bazel
   scope + golden regen. Blocks the rest of the unified-write-dispatch fan-out.
2. **Tier 2 (re-scoped):** re-measure the GraphQL feature-gate against the
   split crates before committing — the original "rebuild the whole
   `mast-schema`" justification is gone.
3. **Tier 6 residue:** items 2, 3, 5 (re-targeted to the post-consolidation
   `cli/tests/it/` + post-split `schema/tests/` layout); each is "needs
   verification" first.
4. **Topology hardening (new):** decide whether the repo-wide
   `//visibility:public` on `*/export` leaves should be scoped — a single
   coordinated Bazel pass, not per-crate.

**Already banked:** Tier 1 (all), Tier 3, Tier 5 (bridge deleted + SDL
committed + schema built once), Tier 6 items 1–2 (cli/tests consolidated),
Tier 7 (all three).

## Don't touch

- `forbid(unsafe_code)` on every crate root — zero compile cost, load-bearing.
- The architectural-invariant tests now in `cli/tests/it/dep_topology.rs` (the
  former `internal/archtest`) — they enforce the build-topology fence.
- `mast-store` zero-third-party-deps rule — `data-plane` invariant.
- `internal/catalog-macros` proc-macro crate — sole consumer of `mast-schema`
  derive paths; replacing with hand-written would be a much larger change for
  similar wins.
- The async-graphql dependency itself, the SDL emission path, the in-process
  `execute_sync` read path (`cli/src/read_transport.rs`), and `mast-serve` — all
  required by the web frontend and the in-process CLI read surface.

## Deferred from unified-write-dispatch (DRY audit + re-bash)

Three items surfaced during the unified-write-dispatch effort (2026-06)
that were confirmed real but too entangled to fix mid-effort. They slot
adjacent to Tier 5 (cross-crate refactor) and Tier 6 (test consolidation).

### Item A — Persist-backend duplication (~330 LOC, HIGH drift-risk)

`serve/src/write_persist.rs` (`RedbPersistBackend`) and
`executor/src/write_persist.rs` (`FilePersistBackend`) both implement the
same `mast_schema::WritePersist` trait, and both are `pipeline_tail`-backed
— the original DRY-audit "file vs redb" framing was wrong; the redb
snapshot/reconcile work lives in a separate `ReconcileHook`, not in these
impls. The 7 trait methods (`persist` / `persist_march` / `persist_mtypes` /
`persist_batch` / `write_spec` / `create_spec` / `delete_spec`) are
line-for-line near-identical (differences are cosmetic: comment text,
`mast_manager` vs `mast_manager_core` import path, a few error-string
wordings). The `lint_finding_to_wire` and `parse_kind` helpers are
byte-duplicated in both files.

**Drift risk:** a fix to one path (error wording, a new
`PipelineError`/`PersistError` variant, a CAS-contract tweak) can silently
skip the other, producing serve-daemon-vs-CLI behavioral divergence —
invisible until a daemon user hits it. The FIX-2 R25 CAS-message fix had to
be applied to both backends by hand for exactly this reason.

**Why deferred:** cross-crate refactor through the ADR-009-A1 S7 seam,
entangled with the daemon `ReconcileHook` coupling — too much regression
surface to open mid-effort.

**Approach when picked up:** extract a shared generic backend (shared crate
or trait-default methods) parameterized over the persistence sink; keep each
crate's thin newtype + `arc()` constructor.

### Item B — Typed mutation-envelope decoder collapse (~30–50 LOC, MED, test-pinned divergence)

Three GraphQL mutation-result decoders —
`cli/src/read_transport.rs::render_patch_spec_result` and
`::render_typed_patch_result`, plus
`cli/src/spec.rs::render_write_mutation_result` — share envelope extraction
and (as of the P3-CAS card) a now-extracted `render_cas_mismatch` helper.
The safe slice is done. The remaining duplication is the envelope preamble,
but the three decoders have test-pinned, intentionally-divergent
success/exit tails: the R7 1-vs-2 exit split exists only in the write path;
stdout differs byte-for-byte (`formattedPreview`+`baseFingerprint:` vs bare
`.mspec` path vs `success_line`).

**Why deferred:** a full unification into one typed
`render_mutation_envelope` needs strategy params/closures for the divergent
tails and risks subtly changing an exit code or stdout shape that
integration tests pin.

**Approach:** only worth it with appetite for a careful
strategy-parameterized refactor + re-running the cli exit-code/stdout
assertions.

### Item C — Guard test for the `Invariant.multiline` inference heuristic (LOW, latent)

`mast_lang_ast::SpecFile`'s `Deserialize` path (`From<InvariantWire>`) does
not carry `Invariant.multiline` on the wire — it infers it as
`text.contains('\n')`. This is provably sound for all parser-produced ASTs
(lang-sci R11 `fold_plain` guarantees `multiline ⟺ body spans ≥2 physical
lines`) and is unreachable with invariant content through the shipped CLI
today (the only `formatSpecAst` caller, `mast context import`, produces
zero-invariant specs).

**Latent risk:** there is no regression test pinning a multi-line-invariant
round-trip through `format_spec_ast`. If a future `formatSpecAst` /
`formatRuleAst` client (e.g. a GraphQL consumer) ever emits invariant-bearing
JSON where `multiline` and `\n`-presence disagree, formatting could diverge.

**Action when relevant:** add a guard test for the multi-line-invariant
round-trip, or carry `multiline` explicitly on the wire, before any such
client ships.

## Source audit reports

This document is the synthesis of five parallel audit runs (2026-05),
**reconciled 2026-06-16** against the landed schema crate split and the retired
`cli-schema-client` / `mast-loop` / `rust-rewrite` specs. The 2026-06 status
changes cite specific commits (`33197d7`…`199289f` for the crate split,
`6052fb3` / `a4ba402` for the vocab rename) and file:line pairs verified against
the working tree. Re-run with fresh audits before making spec-level decisions —
the line numbers here will drift.
