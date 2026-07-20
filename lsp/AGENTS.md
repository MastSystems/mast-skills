# lsp/ — AGENTS.md

## Purpose

`mast-lsp` is the Language Server Protocol adapter contracted by `specs/lsp-adapter.mspec`. It runs `mast_lint::check` over the editor's open buffers and projects each `Result` value into an LSP `Diagnostic` (and, when `Result.fix` is populated, an LSP `CodeAction`). The crate owns no validation logic of its own — per `diagnostic-surface` `invariant.single_diagnostic_waist` it is a mechanical projection over the lint Result waist.

**Crate name:** `mast-lsp`. Single library crate. The `mast lsp` subcommand is wired in `cli/` and dispatched by `cmd/mast/src/lsp.rs` per `lsp-adapter` R7 + `cli-api-contract` v2 R1 (twelfth verb).

## Architectural invariants

- **Synchronous transport.** `lsp-adapter.invariant.synchronous_transport`: the adapter uses `lsp-server` (rust-analyzer's blocking JSON-RPC), never `tokio`. `async fn` and `spawn_blocking` MUST NOT appear in this crate's source.
- **Size budget.** `diagnostic-surface` R4 `size_budget` + `lsp-adapter.invariant.size_budget_preserved`: target 300 lines, hard cap 500 lines excluding tests. Growth past the cap is a signal that logic belonging in `lint/` or `lang/` has migrated upward and MUST be moved back.
- **ASCII-only buffer contract.** `lsp-adapter.invariant.ascii_only_content`: the lint pass (consumed via `mast_lint::check_with_overrides`) rejects non-ASCII content via `mast_lang_ast::AsciiBuffer::parse` and surfaces a `FindingCode::NonAsciiContent` Error finding which the projection table renders. The byte-set restriction is what makes `position_encoding: utf-8` projection one-to-one across bytes / code points / UTF-16 code units.
- **No writes on didChange.** `lsp-adapter.invariant.no_writes_on_didchange`: editor buffer state lives only in the in-memory `OpenDocuments` map. The buffer reaches `mast_lint::check` via the `Overrides` map (R2 `lint_entry_in_memory_override`); no file write occurs in the sync handlers.
- **No mutation capabilities.** `lsp-adapter.invariant.no_mutation_capability_advertised`: `executeCommandProvider` and `willSaveWaitUntil` are excluded from v1 capabilities. Any addition is an amendment to R1 `capability_field_set` and a byte-bump of the golden at `tests/golden/initialize_capabilities.json`.

## Public API

Module purpose: an LSP server entry point. See `src/lib.rs` for signatures.

### Entry

`run() -> Result<(), Error>` — wires `lsp-server`'s `Connection::stdio()`, drives `initialize` -> `main_loop`, joins the io threads. Returns `Err(Error::Lifecycle(LifecycleError::ExitWithoutShutdown))` if the client sends `exit` without a prior `shutdown`; the CLI binding (`cmd/mast/src/lsp.rs`) maps that to exit code 1 per `lsp-adapter` R1 `shutdown_then_exit`.

### Modules

- `capabilities` — the static `ServerCapabilities` value advertised in `InitializeResult` (R1 `capability_field_set`). Pinned byte-for-byte against `tests/golden/initialize_capabilities.json`.
- `lifecycle` — `initialize` + `main_loop`, the `catch_unwind` wrappers (`run_request`, `run_notification`), and `announce_panic` for R6. Note that `lsp_server::handle_shutdown` consumes both the `shutdown` request and the subsequent `exit` notification internally, so `main_loop` returns `Ok(())` directly when it returns true.
- `session` — `Session` state (workspace_root, OpenDocuments, LifecycleState, seen-non-file-URI dedup set) plus the `LifecycleState` enum. `Session::new` starts in `Running` because `initialize_finish` has already consumed `initialized` by the time it's called; `AwaitingInitialized` remains in the enum for spec parity with R1 `initialized_handshake` but is structurally unreachable.
- `documents` — `OpenDocuments` (the editor-buffered URI -> content map) plus `uri_to_path` + `as_overrides` for plumbing into `mast_lint::Overrides`.
- `sync` — `dispatch_notification`: the four `textDocument/did*` handlers + the `reject_non_file` URI scheme guard (R5). Houses the `__mast_lsp_panic__` debug-only sentinel that drives the R6 `success.panic_recovery` fixture.
- `diagnostics` — `publish_for_all_open` + `publish_clear` + the full R3 `project()` projection (severity passthrough, hint/example append, related-info, code wire string, source field).
- `code_action` — `handle()` for `textDocument/codeAction` + `project_fix()` (R4 `code_action_shape`). Eager edits; no resolve phase.

## Conventions

### Capability changes

Any change to the `ServerCapabilities` value in `src/capabilities.rs` is a deliberate amendment to `lsp-adapter` R1 `capability_field_set`. The change MUST:

1. Update `src/capabilities.rs`.
2. Update `tests/golden/initialize_capabilities.json` so the byte-pinning test passes.
3. Ship in a PR that amends `lsp-adapter` R1.

The golden test (`initialize_capabilities_match_golden` in `tests/it/capabilities_golden.rs`) is the load-bearing assertion — it fails on any drift, intentional or not.

### Error codes

The JSON-RPC + LSP error codes used by the dispatcher are declared as constants in `lifecycle.rs`:

| Code | Constant | Meaning |
|------|----------|---------|
| -32002 | `ERROR_CODE_SERVER_NOT_INITIALIZED` | textDocument/* request before `initialized` (unreachable in v1 — `initialize_finish` blocks until handshake completes; kept for R1 parity) |
| -32600 | `ERROR_CODE_INVALID_REQUEST` | any request received after `shutdown` |
| -32601 | `ERROR_CODE_METHOD_NOT_FOUND` | unknown method in `Running` state |
| -32603 | `ERROR_CODE_INTERNAL_ERROR` | response substituted by `run_request` when `catch_unwind` catches a panic (R6) |

`lsp-server` 0.7 does not re-export these as public constants, so they live here. Update only when LSP itself adds a new mast-relevant code.

### CLI exit codes (`cmd/mast/src/lsp.rs`)

Per `lsp-adapter` R7 + `cli-api-contract` v2 R7:

| Exit | Trigger |
|------|---------|
| 0 | Clean `shutdown` -> `exit` sequence (R7 `success_path`) |
| 1 | `exit` without prior `shutdown` (`LifecycleError::ExitWithoutShutdown`, matches R1 `shutdown_then_exit`) |
| 3 | Transport / IO error, or panic caught at the binding boundary during `initialize` (R7 `internal_path` + R6 `no_panic_in_initialize`) |

## Phase tracker

All six phases have shipped and `lsp-adapter` R1-R7 are graduated to `active`:

- Phase 1 — lifecycle (R1: initialize handshake, capabilities golden, shutdown/exit state machine).
- Phase 2 — document sync + `mast_lint::Overrides` plumbing (R2 + `invariant.no_writes_on_didchange`).
- Phase 3 — full R3 projection table with byte-pinned goldens (per-file and linker cases).
- Phase 4 — `textDocument/codeAction` handler over `Result.fix` (R4).
- Phase 5 — URI scheme allowlist with per-URI dedup'd log (R5) + `catch_unwind` panic isolation (R6).
- Phase 6 — `mast lsp` CLI wiring + `cli-api-contract` R1 amendment to twelve verbs + `lsp-adapter` graduation.

## Testing

Integration tests live in `tests/` and are wired through `tests/it.rs` per the workspace convention (`autotests = false`, single `[[test]]` entry). Each per-rule test file goes under `tests/it/` and is included via `#[path]` mod.

The three `success.*` fixtures from `lsp-adapter` (`R2 didchange_publishes_clean`, `R5 untitled_scheme_handled`, `R6 panic_recovery`) drive the full LSP server end-to-end through `lsp_server::Connection::memory()`. The reusable harness is `tests/it/transport.rs::LspClient`. R6 specifically exercises the `__mast_lsp_panic__` sentinel URI hook in `sync.rs` (gated on `#[cfg(debug_assertions)]` so it's stripped from release builds).
<!-- MAST:BEGIN -->
<!-- MAST:GENERATED -->
<!-- This zone is auto-generated by `mast context render`. Do not edit by
     hand -- re-render replaces between MAST:BEGIN and MAST:END only. -->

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
