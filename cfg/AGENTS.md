# cfg/ — AGENTS.md

## Note on directory naming

The crate name is **`mast-config`** but the workspace member lives at **`cfg/`**, not `config/`. The rename works around a bug in `rules_rust`'s crate_universe splicer (`crate.from_cargo`): its `setup_cargo_config` function (`crate_universe/src/splicing/splicer.rs:296-380`) unconditionally removes any symlink at `<workspace>/config`, treating it as a stale cargo-config file. A workspace member directory named `config/` is collateral damage and trips the splicer with `failed to load manifest for workspace member ... config`. The crate name (`mast-config`, `use mast_config::...`) is untouched — only the directory moved. If `rules_rust` upstream patches the bug (suggested fix: skip when the entry is a directory containing `Cargo.toml`), we can rename back. See `MODULE.bazel`'s header comment for the full rationale.

## Purpose

The `mast-config` crate is the `mast.toml` loader. It performs the ancestor-walk that locates the project root, parses the TOML file, validates relative-path constraints, resolves paths against the root, and stat-checks the targets. The result is a `Config` struct of canonicalized absolute paths.

The crate is **boundary-only**: it is the single source of truth for "where is the project root" and "where do specs live", and every IO entrypoint above it (`mast_lint::load`, `mast_store::Corpus::load`, every CLI subcommand that needs a root) calls `mast_config::load` first. It does not parse `.mspec` files, does not walk the specs directory, does not own per-tool configuration sections, and does not cache results — callers re-invoke `load` per command.

## Public API

Three items: `load(start_dir)`, `Config` (path/root/specs_dir/schema_file), and `Config::lockfile_path()` (pure join, no filesystem check) — see `config/src/lib.rs` for signatures.

### `ConfigError`

`#[derive(Debug, thiserror::Error)]` + `#[non_exhaustive]`. Variants and triggers:

| Variant | Trigger |
|---------|---------|
| `NoConfigFound` | ancestor walk hits filesystem root without finding `mast.toml` |
| `ResolveStart` | `canonicalize(start_dir)` failed |
| `Read` | `read_to_string` on the located `mast.toml` failed |
| `Parse` | `toml::Table` parse failed |
| `UnknownKeys` | top-level key outside the allowlist |
| `InvalidSpecsDir` | `specs_dir` missing, empty, or absolute |
| `InvalidSchemaFile` | `schema_file` is absolute |
| `PathEscapesRoot` | resolved+normalized path falls outside `root` |
| `StatFailed` | resolved path missing, wrong kind, or `metadata` errored |
| `Other(String)` | §8.1 escape hatch — pre-M29 string errors not yet migrated |

Display strings are wire-stable: tests in `config/tests/load.rs` substring-match on them. Grep `config/src/lib.rs` for exact shapes before changing one.

## The `mast.toml` schema

Allowlisted top-level keys: `specs_dir`, `schema_file`, `loop` (`config/src/lib.rs:5`).

| Key | Required | Type | Default | Constraints |
|-----|----------|------|---------|-------------|
| `specs_dir` | yes | string | — | non-empty relative path; must resolve to an existing directory inside `root` |
| `schema_file` | no | string | `""` → `None` | relative path; must resolve to an existing file (not a directory) inside `root` |
| `loop` | no | TOML table | — | accepted by the unknown-keys filter; the section's contents are not validated by `mast-config` but ARE consumed by `mast-loop` (see `loop/src/config.rs::LoopConfig::load`, called from `cli/src/loop_cmd.rs:1157`). Loop runtime state lives separately under `.mast/loop/`. |

Any other top-level key fails `UnknownKeys`. The minimal valid file is:

```toml
specs_dir = "specs"
```

This is exactly what the repo root's `mast.toml` contains.

`schema_file` has empty-string-to-`None` sentinel collapse at the boundary (`config/src/lib.rs:130-138`): both an absent key and `schema_file = ""` produce `Config.schema_file == None`. This was the M20 cleanup pinned by `config_schema_file_absent_is_none` and `config_schema_file_empty_string_is_none` in `config/tests/load.rs`.

## The ancestor-walk algorithm

`discover` (`config/src/lib.rs:219-241`):

1. Start at `current = canonicalize(start_dir)`.
2. Check `current/mast.toml`. If `metadata` succeeds and the entry is not a directory, return it.
3. Otherwise walk to `current.parent()`. If parent is `None` or equals `current` (filesystem root), return `ConfigError::NoConfigFound`.
4. Repeat.

Nearest-ancestor wins: if both `outer/mast.toml` and `outer/inner/mast.toml` exist and `load` is called with `outer/inner` (or any subdirectory of it), the inner file is returned and `root = outer/inner`. This is the contract pinned by `nearest_ancestor_wins` in `config/tests/load.rs`.

Failure modes during discovery and resolution:

- start dir does not canonicalize → `ResolveStart`
- walk reaches filesystem root without a hit → `NoConfigFound`
- `mast.toml` is a directory at some level → that level is skipped (the `m.is_dir()` guard on line 224); the walk continues upward
- resolved `specs_dir`/`schema_file` escapes root via `..` → `PathEscapesRoot` (lexical normalization is via `mast_internal_utils::path::normalize_lexical` + `within_root`, no filesystem touch for the containment check)

## Conventions

- **Boundary canonicalization.** Both `start_dir` and the resolved `specs_dir`/`schema_file` are run through `std::fs::canonicalize` (for the start) or `normalize_lexical` + `metadata` (for resolved paths). Downstream code can `==`-compare `Config` paths without further normalization.
- **Empty-string sentinels collapse at the boundary.** `schema_file = ""` and an absent key both yield `Option::None`. Downstream code never sees the sentinel.
- **All file/dir kind checks are explicit.** `resolve_and_verify_dir` rejects files; `resolve_and_verify_file` rejects directories. Both surface a `StatFailed` whose message tells the user what went wrong and what the path resolved to.
- **Allowlist, not denylist.** New top-level keys must be added to `ALLOWED_KEYS` (`config/src/lib.rs:5`) before they will parse. Unknown-key errors list both the offenders and the full allowlist.
- **`thiserror` enum with `#[non_exhaustive]`.** Matches the workspace-wide M29 convention; the `Other(String)` variant is the escape hatch for string-stuffed legacy errors.

## Testing

See `config/tests/load.rs` — single-file test surface, stages temp directories via a local `temp_dir()`/`mkdir`/`write_file` trio (no `mast_lang_testutil`). Error tests substring-match against `Display` output; changing a `ConfigError` Display string is a contract break.

## Pitfalls

- **Don't promote `Other(String)` callers to new variants without adding a test.** The enum is `#[non_exhaustive]` and the escape hatch is intentional; new structured variants need a substring-stable Display string.
- **Don't drop empty-string-to-`None` collapse on `schema_file`.** `config_schema_file_empty_string_is_none` pins this. Pre-M20 callers relied on `is_empty()` on a `String`; that drift surface is gone and must stay gone.
- **Don't add filesystem checks to `lockfile_path`.** It is a pure join; the lockfile may legitimately not exist yet. Callers in `lint/src/cite.rs` and `cli/src/cite.rs` rely on this.
- **Don't change ancestor-walk to prefer the outermost `mast.toml`.** Nearest wins (`nearest_ancestor_wins`). This is the contract every other crate has been written against.
- **Don't validate the `loop` key here.** It is on the allowlist so `mast-config` lets the section through without inspecting it. The contents are validated by `mast-loop` (`loop/src/config.rs::LoopConfig::load`), not here. The loop subsystem owns its own state directory (`.mast/loop/`, see `cli/src/loop_cmd.rs`).
- **Don't introduce a global cache.** `load` is called multiple times per CLI invocation (e.g. `mast_lint::load`, `mast_store::Corpus::load`, and each `cli/` subcommand). Each call is a fresh `canonicalize` + `read_to_string` + `toml::Table::parse` — cheap enough to not warrant caching, and caching would invalidate test isolation.

<!-- MAST:BEGIN -->
<!-- MAST:GENERATED -->
<!-- This zone is auto-generated by `mast context render`. Do not edit by
     hand -- re-render replaces between MAST:BEGIN and MAST:END only. -->

## Targets in `cfg/` (1 files, 5 target chips)

### `cfg/src/lib.rs`

- `cites` $config_pkg [active] -- Rule-to-rule citations with content-pinning via mast.lock
- `design-lifecycle` $config [active] -- Design-doc-as-anchor lifecycle: AnchorKind ADT, naming convention,...
- `mast-config` $config_pkg [active] -- Project config file at repo root declaring specs directory and...
- `mast-governance` $config [active] -- mast-spec project governance constitution
- `prose-width` $default_line_width [active] -- Prose line-width policy: configurable budget, width-aware pipe reflow,...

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
