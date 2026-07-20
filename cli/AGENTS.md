# cli/ — AGENTS.md

## Purpose

The `mast-cli` crate is the **clap derive** command tree for the `mast`
binary. It is a thin composition layer: every subcommand loads a
`mast_store::Corpus` (or, in the case of `lint`, parses and calls the
linter), invokes a facet method or projection, and renders text or JSON.
No business logic lives here — validation is in `mast-lint`, data-plane
queries are in `mast-store`, projections are in `mast-inspect`, and
syntax lives under `lang/`.

The `mast` binary entry point (`cmd/mast/src/main.rs`) is a one-liner
that calls `mast_cli::run(Cli::parse())` and exits with the returned
`i32`. See `cmd/mast/src/main.rs` for the wiring.

See the root [`AGENTS.md`](../AGENTS.md) for the overall layering
rules. **Nothing outside `mast-cli` or `cmd/mast` may import
`mast-cli`** — `internal/archtest` enforces this (see
`tests/arch_edges.rs` `CLI_CRATES` and `tests/dep_graph.rs`
`assert_imports("mast-cli", …)`).

## Public API surface (clap derive)

`cli/src/lib.rs` defines the top-level command tree as derive-clap
structs and enums (`Cli` → `Commands` → per-command `Args` → leaf
`*Command` enums). For the full type definitions, signatures, and
the list of re-exported `run_*` functions, see `cli/src/lib.rs`.

For the user-facing surface, run `mast --help` and `mast <command>
--help` — the closed verb set is normative.

## Per-subcommand modules

One-line role per module; see each file for signatures and flag
handling.

- `lint.rs` — lint family (`check`, `fmt`, `ci`, `debug`); the only
  family that uses `CliOutcome` (M8).
- `inspect.rs` — `list scope`, `list pending`, `describe status`,
  `describe graduate`. All four call `load_corpus_for_cli` then a
  `mast_inspect` projection.
- `query.rs` — `list specs|rules|refs|targets|defines|invariants|symbols|deps|extends`,
  `graph`, and `describe cited-by|stats|inbound`. Most runners use
  `select_and_load` then `corpus.<facet>(&sel)` then `render(...)`.
- `spec.rs` — `spec create|read|write|patch|delete`. All paths go
  through `valid_spec_id` → `resolve_spec_path`; `spec write` is the
  `WritePipeline<S>` typestate (M14).
- `init.rs` — `agent init` is DEPRECATED (prints a warning): it merges
  `PreToolUse` entries into `.claude/settings.json` only; skills ship
  via the Claude Code plugin at `plugins/mast/`, never embedded.
- `hook.rs` — `agent hook` PreToolUse JSON-payload guard; **fails
  open** on malformed payload (see Pitfalls).

## Conventions

### `run_*` functions are the public test surface

Every clap subcommand variant matches in `dispatch_*` (in `lib.rs`)
and calls a corresponding `run_*` function with parsed inputs and
explicit writers. Tests bypass the clap layer and call `run_*`
directly with `Vec<u8>` or `&[u8]` writers — see `cli/tests/`.
Runners take `root: &str`, optional inputs, `fmt: OutputFormat`,
`out` / `err: &mut dyn Write`, and return a process exit code.
See `cli/src/lib.rs` for exact signatures.

- `root` is forwarded to `mast_store::Corpus::load(root)` (or
  `mast_lint::check(...)`); both walk upward for `mast.toml`.
- `fmt` is parsed by `parse_format`; unknown values produce
  `unknown format "…" (valid: text, json)` to stderr and exit 1.
- Never write directly to `io::stdout()` / `io::stderr()` from a
  runner — always route through the supplied writers.

### `CliOutcome` — pure / IO split (M8)

`outcome.rs` defines `CliOutcome`, the typed runner outcome for the
lint family. It is a closed sum (`Success`, `Findings`,
`ResolveError`, `HookBlock`); `exit_code()` collapses each arm to a
process exit code matching Go's `cli.ExitCode` semantics. See
`cli/src/outcome.rs` for variants and field types.

`Findings(...)` is also used for the missing-`mast.toml` case (a
synthetic `Severity::Error` finding) so the byte-parity oracle with
the legacy Go binary still passes. `ResolveError` and `HookBlock`
exist for future migrations and are currently `#[allow(dead_code)]`.

### `FacetSel` enum (M18) — collapses query dispatch trees

Pre-M18, every `query *` runner had its own `count_nonempty(...) > 1`
mutual-exclusion check followed by an `if/else` decision tree over
which filter flag was set. `facet_select.rs` consolidates that into
`parse_filter_flags` / `select_or_exit`, and `query.rs` further
chains corpus load behind `select_and_load(...)` so most runners
reduce to roughly five lines: select → load → call facet → optional
`--count` short-circuit → `render(...)`. See `cli/src/facet_select.rs`
for signatures.

`FilterError`'s `Display` reproduces Go's stderr wording exactly,
including Oxford commas for three+ flags.

### `TextRow` trait (M19) — collapses 24+ format-match arms

`text_row.rs` defines a `TextRow` trait companion to
`serde::Serialize` plus a `render(&items, fmt, out, err)` dispatcher
that routes every list-shaped subcommand through one call site.
Every record type in `mast_store` and `mast_inspect` implements both
traits; two CLI-private adapters (`JsonSymbol`, `JsonResult`) cover
the cases that need bespoke JSON shapes. See `cli/src/text_row.rs`.

The trait + impls are co-located in `cli/src/text_row.rs` to avoid
forcing producer crates to depend on `mast-cli`. The exception is
`spec.rs`, which retains hand-rolled JSON because `run_spec_read`'s
output is a single bespoke shape (canonical content + section
headers) that does not fit the row-by-row model.

### `WritePipeline<S>` typestate (M14)

`spec.rs` encodes the `mast spec write` protocol order
(read stdin → parse → lint → format → atomic write → optional link
verify) in the type system via phase-marker structs (`Empty`,
`Parsed`, `Linted`, `Formatted`, `Written`). See `cli/src/spec.rs`
for the type definitions and per-phase transitions.

Each `impl WritePipeline<S>` block exposes exactly the transitions
valid from phase `S`, and each transition consumes `self`. Calling
`pipeline.write()` before `pipeline.format()` is a compile error
(method-not-found on `WritePipeline<Linted>`), not a runtime bug.

The pipeline's pre-write `prior_content` snapshot lives inside
`WritePipelineInner` and is unreachable from outside the pipeline.
`WritePipeline<Written>::maybe_link` is the only code path that can
restore it on link-verification failure. **The type IS the rollback
receipt.**

All eight stderr-formatting sites consolidate into the `WriteError`
enum with a `Display` impl that emits the exact byte string the
legacy Go binary writes for each variant. `try_write` runs the
pipeline as a single `?`-chain. `run_spec_write` emits the trailing
path on success or `write!(stderr, "{}", err)` (no `writeln!` —
`Display` already terminates each variant with `\n`) on failure.

### JSON output

There are three JSON-emission paths in `mast-cli`:

1. **`go_json::to_string_pretty`** — the canonical path. Wraps
   `serde_json::Serializer` with a custom `Formatter` that emits
   Go-style HTML-escapes (`<` → `<`, `>` → `>`,
   `&` → `&`) and 2-space indent. Used by
   `query::encode_json_value`, which is in turn called by
   `text_row::render` for any `OutputFormat::Json` branch and by the
   bespoke JSON branches in `query::run_query_extends`,
   `query::run_query_stats`, and `query::run_query_inbound`. Every
   record type is `#[derive(serde::Serialize)]`. R17 byte parity with
   the legacy Go binary depends on this formatter.
2. **Hand-rolled `json_escape` / `json_str_array` / `json_str_map`
   in `spec.rs`** — the `run_spec_read` carve-out. Emits a single
   bespoke wire shape `{spec_id, content, augmentations}` that does
   not fit the `Serialize` derive model. Grandfathered per
   `text_row.rs` module docs.
3. **`serde_json::json!` macro and `serde_json::to_string_pretty`** —
   used only in `init.rs::merge_claude_hooks` for editing the user's
   `.claude/settings.json`. This file is not subject to byte parity
   with any other tool.

Empty collections must render as `[]` in JSON, never `null`. Pre-allocate
slices before encoding (`Vec::with_capacity(...)`).

### `--root` and config-file precedence

`list`, `graph`, `describe`, and `spec` subcommands accept `--root <path>`
(default `.`) which is forwarded to `mast_store::Corpus::load(root)`.
`Corpus::load` walks upward from `root` looking for `mast.toml`; when
found, its `specs_dir` field determines the discovery root. Subcommands
never construct paths on their own — always go through
`load_corpus_for_cli` (in `spec.rs`) so the config walk happens once
per invocation.

### `load_corpus_for_cli` seam

Every command that needs a corpus calls `load_corpus_for_cli` (in
`spec.rs`) followed by `report_load_issues`. `None` means the load
failed fatally (already reported); a returned `Vec<LoadIssue>`
carries per-spec problems that `report_load_issues` writes to stderr
without rewriting their severity. See `cli/src/spec.rs` for the
signature.

### Spec ID validation

`spec.rs::valid_spec_id` defers to `mast_lang_ast::ident::is_valid_spec_id`.
`resolve_spec_path` only constructs a filesystem path after validation,
so a `/` or `..` in a `--spec` argument cannot escape `specs_dir`.

## Embedded assets

None. The embedded-skill mechanism (`cli/assets/`, `include_str!`
skills, the `embedded_*` accessors) was deleted in the plugin
migration (claude-plugin R6); the single canonical skill copy lives
at `plugins/mast/skills/` and ships via the Copybara mirror.

`merge_claude_hooks` parses the existing `.claude/settings.json`,
ensures `PreToolUse` entries exist for `Read` (`mast agent hook read`)
and `Write|Edit|MultiEdit` (`mast agent hook edit`), and rewrites
the file with a 2-space indent only when the entry set actually
changes. `--force` re-writes asset files even when their bytes are
unchanged.

## Testing

Tests live under `cli/tests/` (integration) and inline `#[cfg(test)]
mod tests` blocks alongside the typed adapters and the typestate
pipeline. See `cli/tests/` for the integration test files.

Use `mast_lang_testutil::TempProject::new()` + `write_file(...)` to
seed a temp directory with `mast.toml` plus spec files. Avoid
substring-matching error text — prefer exact match or JSON decode.

The `WritePipeline<S>` typestate cannot be exercised for its
compile-time invariant via a runtime test (workspace has no
`trybuild` dev-dep). The typestate is enforced structurally by the
`impl WritePipeline<S>` blocks themselves; a misordered call site
yields `error[E0599]: no method named …` at compile time.

## Pitfalls

- **Don't import `mast-cli` from `lang/*`, `mast-lint`, `mast-store`,
  `mast-inspect`, or `mast-index`.** `internal/archtest/tests/arch_edges.rs`
  enforces this via `assert_no_import(<crate>, CLI_CRATES)` for each
  leaf crate.
- **Don't write directly to `io::stdout()` / `io::stderr()` from a
  runner.** Always route through the `out` / `err` writers passed to
  `run_*`. Tests inject `Vec<u8>`.
- **Don't re-load the corpus or re-walk `mast.toml` inside a runner.**
  `mast_store::Corpus::load` already does the config walk; call it
  once via `load_corpus_for_cli`.
- **Don't rewrite a `mast_store::LoadIssue` severity.** Emitters set
  severity; `report_load_issues` only filters for display.
- **Don't add facet logic in `mast-cli`.** New read-path composites
  belong in `mast-store` (as a facet method) or `mast-inspect` (as a
  projection). `mast-cli` just wires them to clap flags.
- **Don't bypass `valid_spec_id` in `spec.rs`.** It is the only
  defense against path traversal when the caller-provided ID is
  written onto disk.
- **Don't hand-roll JSON emission in new code.** Implement
  `serde::Serialize` on the record (or build a borrow-only
  `JsonXxx<'a>` adapter), implement `TextRow` for the text shape,
  and call `text_row::render(&items, fmt, out, err)`. The
  `spec.rs` carve-out is grandfathered, not a pattern to copy.
- **Don't reorder pipeline stages in `spec write` by editing
  `try_write`.** The `WritePipeline<S>` types prevent reordering at
  compile time, but moving the rollback bytes out of
  `WritePipelineInner` would defeat the whole point of M14 — see
  `spec.rs` §6.3 T1 module docs.
- **`run_lint_ci` parses each spec twice.** The format-check loop
  parses each discovered file once; the trailing `mast_lint::check`
  call parses again. Mirrors the legacy Go behavior; collapsing it
  would require a pre-parsed `&[ast::SpecFile]` entry point on
  `mast_lint`.
- **`hook block-mspec` must fail open on malformed payload.** A
  parse failure on the JSON payload returns 0, not 1 — otherwise
  any non-`.mspec` Read/Write whose payload happens to be malformed
  would be blocked, defeating Claude Code on unrelated files.

## Dependencies

See `cli/Cargo.toml` for the current dependency list. Adding a new
external dependency requires updating
`internal/archtest/tests/dep_graph.rs` (`assert_imports("mast-cli",
&[…])`) and the root `AGENTS.md`.

## Tooling

- Run all tests for this crate: `cargo test -p mast-cli`
- Invoke a subcommand against the workspace:
  `cargo run -p mast -- <subcmd> [args]`
- Build the release binary: `cargo build -p mast --release`
- Format check (matches the spec-side fmt-check):
  `cargo run -p mast -- lint fmt --check .`
- CI mode (format-check + linker):
  `cargo run -p mast -- lint ci .`

<!-- MAST:BEGIN -->
<!-- MAST:GENERATED -->
<!-- This zone is auto-generated by `mast context render`. Do not edit by
     hand -- re-render replaces between MAST:BEGIN and MAST:END only. -->

## Targets in `cli/` (17 files, 60 target chips)

### `cli/src/ci.rs`

- `cli-ci` $ci_dispatch [active] -- CLI ci gate orchestration and lint ci subcommand: combined...
- `cli-ci` $gates_slice [active] -- CLI ci gate orchestration and lint ci subcommand: combined...

### `cli/src/cite.rs`

- `cites` $cli_cite [active] -- Rule-to-rule citations with content-pinning via mast.lock

### `cli/src/context.rs`

- `agents-import` $context_import [active] -- CLI context import: deterministic AGENTS.md to .mspec via AST...
- `agents-import` $context_parse [active] -- CLI context import: deterministic AGENTS.md to .mspec via AST...
- `agents-import` $context_render [active] -- CLI context import: deterministic AGENTS.md to .mspec via AST...
- `context-onboard` $context_onboard [active] -- CLI context onboard: idempotently insert mast-managed sentinel zone...
- `context-onboard` $initial_zone_body [active] -- CLI context onboard: idempotently insert mast-managed sentinel zone...
- `context-onboard` $placeholder_marker [active] -- CLI context onboard: idempotently insert mast-managed sentinel zone...
- `context-onboard` $sentinel_begin [active] -- CLI context onboard: idempotently insert mast-managed sentinel zone...
- `context-render` $build_zone_content [active] -- CLI context render: deterministic AGENTS.md zone population from corpus...
- `context-render` $context_render [active] -- CLI context render: deterministic AGENTS.md zone population from corpus...
- `context-render` $generated_marker [active] -- CLI context render: deterministic AGENTS.md zone population from corpus...
- `context-render-layout` $footer_template [active] -- AGENTS.md zone layout DSL: root, per-domain, target sections, table...
- `context-render-layout` $render_help_discovery [active] -- AGENTS.md zone layout DSL: root, per-domain, target sections, table...
- `context-render-layout` $row_limit_per_group [active] -- AGENTS.md zone layout DSL: root, per-domain, target sections, table...
- `context-render-layout` $sparse_threshold [active] -- AGENTS.md zone layout DSL: root, per-domain, target sections, table...
- `context-render-layout` $status_group_order [active] -- AGENTS.md zone layout DSL: root, per-domain, target sections, table...
- `context-render-layout` $title_max_len [active] -- AGENTS.md zone layout DSL: root, per-domain, target sections, table...

### `cli/src/doctor.rs`

- `doctor` $detect_phase [active] -- mast doctor -- binary-native onboarding phase diagnosis over the shared...
- `doctor` $run_doctor [active] -- mast doctor -- binary-native onboarding phase diagnosis over the shared...

### `cli/src/doctor_checks.rs`

- `doctor` $DOCTOR_CHECKS [active] -- mast doctor -- binary-native onboarding phase diagnosis over the shared...

### `cli/src/hook.rs`

- `agent-onboarding` $hook_cmd [active] -- Agent onboarding: harness skill installation and PreToolUse hook worker...

### `cli/src/init.rs`

- `agent-onboarding` $ensure_hook [active] -- Agent onboarding: harness skill installation and PreToolUse hook worker...
- `agent-onboarding` $init_cmd [active] -- Agent onboarding: harness skill installation and PreToolUse hook worker...
- `agent-onboarding` $merge_hooks [active] -- Agent onboarding: harness skill installation and PreToolUse hook worker...

### `cli/src/inspect.rs`

- `gov-cli` $describe_constitution [active] -- Governance CLI surface: list constitutions, describe governance,...
- `gov-cli` $describe_governance [active] -- Governance CLI surface: list constitutions, describe governance,...
- `gov-cli` $describe_governance_for [active] -- Governance CLI surface: list constitutions, describe governance,...
- `lang-march` $cli_describe [active] -- L6 architecture layer: .march file format, unified parser entry with...
- `march-typing` $cli_describe [pending] -- Component type system for .march: polymorphic keywords, composes...

### `cli/src/internal.rs`

- `cli-debug` $run_internal_debug [active] -- CLI internal debug subcommand: single-file AST S-expression printer...

### `cli/src/lib.rs`

- `cli-api-contract` $cli [active] -- Top-level CLI surface -- namespaces, global flags, exit codes, and...
- `cli-command-tree` $dispatch_lint [active] -- CLI clap command-tree assembly and exit-code plumbing
- `cli-command-tree` $lint_command [active] -- CLI clap command-tree assembly and exit-code plumbing
- `cli-command-tree` $run [active] -- CLI clap command-tree assembly and exit-code plumbing
- `cli-debug` $internal_debug_cmd [active] -- CLI internal debug subcommand: single-file AST S-expression printer...
- `mast-governance` $cli [active] -- mast-spec project governance constitution
- `presentation-layer` $cli_dispatch [active] -- Presentation layer collapse: unified GraphQL surface for reads and...

### `cli/src/lint.rs`

- `cli-ci` $allow_empty_guard [active] -- CLI ci gate orchestration and lint ci subcommand: combined...
- `cli-ci` $ci_cmd [active] -- CLI ci gate orchestration and lint ci subcommand: combined...
- `cli-ci` $exit_code [active] -- CLI ci gate orchestration and lint ci subcommand: combined...
- `cli-ci` $run_check [active] -- CLI ci gate orchestration and lint ci subcommand: combined...
- `cli-ci` $run_fmt [active] -- CLI ci gate orchestration and lint ci subcommand: combined...
- `cli-debug` $run_lint_debug [active] -- CLI internal debug subcommand: single-file AST S-expression printer...
- `cli-fmt` $exit_code [active] -- CLI lint fmt subcommand: canonical formatting with stdout, write, and...
- `cli-fmt` $fmt_cmd [active] -- CLI lint fmt subcommand: canonical formatting with stdout, write, and...
- `cli-fmt` $run_fmt [active] -- CLI lint fmt subcommand: canonical formatting with stdout, write, and...
- `lint-link` $lint [active] -- CLI rendering of lint results: text formatting plus exit code

### `cli/src/query.rs`

- `gov-cli` $list_constitutions [active] -- Governance CLI surface: list constitutions, describe governance,...
- `lang-march` $cli_graph [active] -- L6 architecture layer: .march file format, unified parser entry with...
- `lang-march` $cli_list [active] -- L6 architecture layer: .march file format, unified parser entry with...
- `march-typing` $cli_list [pending] -- Component type system for .march: polymorphic keywords, composes...

### `cli/src/spec.rs`

- `lang-march` $cli_spec [active] -- L6 architecture layer: .march file format, unified parser entry with...
- `persist-layer` $spec_cmd [active] -- redb-backed persistence layer with content-addressed snapshot storage...
- `spec-access` $spec_cmd [active] -- CLI-mediated spec access: CRUD commands , augmented reads , and the...

### `cli/tests/it/cli_spec.rs`

- `spec-access` $spec_test [active] -- CLI-mediated spec access: CRUD commands , augmented reads , and the...

### `cli/tests/it/dep_topology.rs`

- `build-topology` $dep_topology_checker [active] -- Package dependency topology: who may import whom in the mast toolchain

### `cli/tests/it/doctor.rs`

- `doctor` $doctor_tests [active] -- mast doctor -- binary-native onboarding phase diagnosis over the shared...

### `cli/tests/it/doctor_catalog.rs`

- `doctor` $doctor_catalog_totality [active] -- mast doctor -- binary-native onboarding phase diagnosis over the shared...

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
