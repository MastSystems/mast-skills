# inspect/ — AGENTS.md

## Purpose

The `mast-inspect` crate provides read-only projections over `mast_store::Corpus` for consumers that evaluate a repository at a moment in time: PR reviewers, compliance bots, graduation tooling. Projections are **pure functions** — they never mutate the corpus, never emit diagnostics, and **never read the filesystem**. The corpus has already absorbed every byte they need.

Per ADR-006, this is the first non-linker projection layer. New "what does this corpus look like right now?" queries belong here (or as new `Corpus` facet methods when they are reusable across inspection paths) rather than bloating `Corpus` or `mast_lint`'s graph types with one-off composites. Per `data-plane` R12, the migration off direct `LinkGraph` walking is complete: `scope`, `pending`, and `status` all read through `Corpus` facet methods; only `graduate` still takes a `&Spec<Linked>` as an explicit argument for canonical-text emission via `mast_lang_format`.

## Public API

Four projections — `scope`, `pending`, `status`, `graduate` — plus the supporting types `ScopeEntry`/`Reason`, `PendingRule`, `SpecStatus`, `GraduationResult`, and `GraduateError`. See `inspect/src/lib.rs` for signatures.

Key behavioral notes that aren't visible from signatures:

- **`scope`** reads `Corpus::all_specs` (spec-touched) and `Corpus::specs_targeting_file` (target-touched). Reference-only file changes do not trigger scope. The `root` is canonicalized via `std::fs::canonicalize` to match corpus paths; comparisons use `mast_internal_utils::path::{rel_slash, clean_slash}`. Empty `changed_files` returns an empty `Vec`.
- **`pending`** and **`status`** call `Corpus::rules_by_spec` to inspect rule chips. `status` derives `fully_implemented` and `graduation_eligible` without touching the AST. Unknown spec IDs yield `SpecStatus::default()` populated with the requested `spec_id`.
- **`graduate`** takes a `&Spec<Linked>` (from `mast_lint::link(&root).specs.get(spec_id)`) for canonical text emission via `mast_lang_format::format`. No partial-result mode — any anchor failure aborts the whole call. `MissingAnchors::ids` renders as space-separated `R1 R2` for byte parity with the legacy Go CLI.

## Conventions

- **Pure functions over `Corpus`.** No filesystem access, no network, no global state. `scope`, `pending`, and `status` read from `Corpus` facet methods only. `scope`'s single `std::fs::canonicalize` call is path normalization, not file I/O — it never opens the file.
- **Sorted, deterministic output.** `scope` is sorted by `SpecId`; `pending` (per spec) is sorted by `RuleId` ascending; `SpecStatus::pending_rule_ids` is sorted ascending.
- **Spec-touched wins over target-touched.** A spec that matches both is reported with the stronger signal (the spec-touched insertion happens first; target-touched skips entries already in the map).
- **Slash paths.** Changed files are normalized via `mast_internal_utils::path::clean_slash` before comparison; comparisons are exact (no glob, no relative-path resolution).
- **Sum-of-products typestate (M26).** `ScopeEntry` is an enum so that `target_path` exists only on the variant that has one. The custom `Serialize` impl preserves Go's flat 3-key wire shape (`{spec_id, path, reason}`) for byte-parity with the legacy CLI; `target_path` is internal-only and never reaches JSON.
- **JSON shape parity (M5).** Field renames match Go: `spec_id`, `rule_id`, `pending_rule_ids`, `fully_implemented`, `graduation_eligible`. `Reason` uses `#[serde(rename_all = "kebab-case")]` so variants render as `"spec-touched"` / `"target-touched"`. `Vec<u32>` always serializes as `[]` (never `null`), matching Go's `[]int{}` initialization.

## Pitfalls

- **Don't import `cli/` or `cmd/`.** This is a leaf consumer.
- **Don't traverse the linker's graph or AST directly for scope/pending/status.** Use `Corpus` facet methods. Direct AST/graph analytics violate the data plane invariant in `specs/core.mspec`.
- **Don't re-lint or re-load.** Call `Corpus::load(root)` (which goes through `mast_lint::link` internally) at the callsite and pass the corpus in. `mast-inspect` presumes a successful or partial load.
- **Don't read files.** The single `std::fs::canonicalize` call inside `scope` is the only filesystem touch this crate is allowed; it normalizes the root path, not file contents. Do not add `std::fs::read*` or path-walking here.
- **Don't rewrite the `ScopeEntry` JSON wire shape.** Downstream consumers depend on the flat 3-key form. If you need to expose `target_path`, add a new accessor on `ScopeEntry` and a new CLI subcommand — do not break parity.

## Testing

Tests use real `Corpus::load` over `mast_lang_testutil::TempProject` — no mocks. Run with `cargo test -p mast-inspect`; see `inspect/tests/` for the suite. The `cli/` crate exercises the same projections end-to-end through `mast inspect scope|pending|status|graduate`; trust the integration boundary, do not reach across it from inspect's own tests.

## Dependencies

`mast-inspect` is a leaf consumer of the data plane. **Must NOT import** `cli/`, `cmd/`, `mast-lang-lexer`, `mast-index`, or new external crates. See `inspect/Cargo.toml` for the current allowlist.

**`mast-lang-parser` carve-out (Card 1.1b).** Inspect imports `mast-lang-parser` solely for the stateless `format_text(text, kind, width)` helper — the topology-safe home for the GraphQL `Query.formatText` resolver (schema-read may reach the lang layer only through inspect per `build-topology` `allowed_schema_read_imports`). The helper parses raw text passed in as an argument and re-formats it; it does **not** read the filesystem, so inspect's "never read the filesystem" invariant is intact. No other inspect path may use the parser — `scope` / `pending` / `status` / `graduate` stay pure `Corpus` projections.

<!-- MAST:BEGIN -->
<!-- MAST:GENERATED -->
<!-- This zone is auto-generated by `mast context render`. Do not edit by
     hand -- re-render replaces between MAST:BEGIN and MAST:END only. -->

## Targets in `inspect/` (3 files, 4 target chips)

### `inspect/export/src/lib.rs`

- `design-lifecycle` $inspect_export [active] -- Design-doc-as-anchor lifecycle: AnchorKind ADT, naming convention,...

### `inspect/src/lib.rs`

- `design-lifecycle` $graduate [active] -- Design-doc-as-anchor lifecycle: AnchorKind ADT, naming convention,...
- `spec-graduate` $graduate_fn [active] -- Graduation workflow: batched typed update-rule-status patches under the...

### `inspect/src/patterns.rs`

- `blueprint-patterns` $detect_all [active] -- Blueprint mode: canonical pattern detection in the inspect crate and...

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
