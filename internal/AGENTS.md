# internal/ — AGENTS.md

## Purpose

The `internal/` directory holds workspace-private crates that the rest of the workspace depends on but that are not part of the public surface (`utils`, `catalog-core`/`catalog-macros`, `convert`, `entity-core`, `graph-core`, `op-core`, `onboarding-core` — see the root `AGENTS.md` layout table). The one documented in depth here:

- **`mast-internal-utils`** — workspace-private shared helpers. Four small modules (`fs`, `path`, `serde_ext`, `sort`) consolidate primitives that were previously duplicated across `cli/`, `lint/`, `store/`, `config/`, and `inspect/`. The crate is the canonical home for atomic writes, lexical path normalization, root containment, deterministic-key sort, and Go-parity HashMap serializers.

None of these crates is intended for external consumption. Their public functions are stable only relative to internal call sites; treat them as workspace plumbing, not as a published API.

## Architecture enforcement (the former `mast-internal-archtest`)

The `mast-internal-archtest` crate was deleted; the structural invariants it used to encode as `#[test]`s now live at enforcement points that fail at build or test time:

- **Dependency-topology allowlists** — `cli/tests/it/dep_topology.rs` is the live checker for the `build-topology` spec: it ratchets `mast-cli`'s dependency surface against R5's closed allowlist and, for each governed crate, scans every workspace member's `[dependencies]` and asserts the actual importer set is a subset of the spec's `allowed_*_importers` Define. A new disallowed edge turns the test red.
- **Layering edges** — bazel `visibility` package_groups in the root `BUILD.bazel` (`cli_consumers`, `lint_consumers`, `store_consumers`, `lang_*_consumers`, ...) reject forbidden dep edges at `bazel build` analysis time.
- **No `unsafe`** — the toolchain passes `-Funsafe_code` workspace-wide (`MODULE.bazel` `rust.toolchain.extra_rustc_flags`), so a new crate that forgets `#![forbid(unsafe_code)]` on its root still fails to compile.
- **CI gate shape** — the gate set lives in `mast_cli::ci::GATES` as the single source of truth (cli-api-contract R22, ci-gates R8); CI and lefthook both delegate to `mast ci <gate>`.

A failing topology test is a structural violation, not a flake — fix the offending Cargo.toml / source, or update the governing spec (`specs/build-topology.mspec`, `specs/core.mspec`, or `specs/ci-gates.mspec`) and the matching test in lock-step.

## `mast-internal-utils`

### Purpose

Workspace-private shared helpers consumed by `config/`, `lint/`, `store/`, `inspect/`, and `cli/`. Strict zero-third-party-deps except `serde`, gated behind a `serde` feature (enabled by `store/` and `cli/`; the rest take the default-feature build).

### Modules

Four small modules under `internal/utils/src/`; see the source for signatures.

- **`fs` — atomic file replacement.** `atomic_write` resolves leading symlinks, writes via `O_CREAT|O_EXCL` tempfile + `fsync` + `rename(2)`, and cleans up on error. **Every writer in the workspace must call this** rather than `std::fs::write` (M30 migrated the lockfile and spec writers off weaker hand-rolled variants).
- **`path` — lexical path helpers, no IO.** Slash-form converters (`to_slash`, `rel_slash`) for Go-parity wire output; `normalize_lexical` is the `filepath.Clean` analogue (`Path::components()` does not resolve `..`); `ensure_within_root` is the **containment gate** every writer must call before `fs::atomic_write` on caller-supplied paths. Check is lexical only — symlink resolution is the caller's responsibility.
- **`sort` — deterministic HashMap key iteration.** `sorted_keys` / `sorted_keys_by` are the canonical replacement for inline `map.keys().sorted()`; the `_by` variant handles cases where the natural `Ord` disagrees with byte-parity output order (e.g. `Lifecycle`). Exists because Rust `HashMap` iteration is randomized and the workspace requires byte-identical output across runs (R17 byte parity).
- **`serde_ext` — feature-gated, deterministic-key map serializers.** `serialize_map_sorted_by_str` replaces hand-rolled HashMap serializers that enforced Go `encoding/json` deterministic key order. The `Fn(&K) -> &str` projection drives both `HashMap<String, V>` and `HashMap<Lifecycle, V>` from one helper.

## Conventions

- **Workspace-private.** These crates are not in the public surface. Treat them as plumbing — bump versions freely along with the workspace, no semver discipline beyond keeping internal call sites compiling.
- **No third-party deps.** `mast-internal-utils` has exactly one dependency: `serde`, optional, gated behind a `serde` feature. New deps need a strong justification; prefer extending an existing module to pulling in a new crate.
- **`#![forbid(unsafe_code)]` on every crate root.** `internal/utils/src/lib.rs:1` starts with the attribute; the toolchain's workspace-wide `-Funsafe_code` flag (`MODULE.bazel`) backstops any crate that forgets it.
- **`thiserror` is not used here.** `OutsideRootError` in `path.rs` is a hand-rolled `Debug + Clone + PartialEq + Eq` struct with a manual `Display` + `From<OutsideRootError> for io::Error` lift. The crate sits below `thiserror` in the dep stack on purpose.

## Testing

- **`mast-internal-utils`** — unit tests live alongside each module under `#[cfg(test)] mod tests` (see `fs.rs:91-178`, `path.rs:178-260`, `sort.rs:38-79`). The `fs` tests cover symlink resolution and Unix-mode bits under `#[cfg(unix)]`; the `path` tests cover the dot-dot escape rejection that protects the writer gate.

## Pitfalls

- **Don't add deps.** The `utils` crate gets `serde` only because the workspace needs deterministic-key HashMap serialization and the workspace already pins one `serde` version; do not add a second optional dep without checking with the wider workspace.
- **Don't bypass the topology tests by ignoring failures.** A `cli/tests/it/dep_topology.rs` failure is a structural violation, not a flake. If a refactor genuinely changes the architecture (e.g. dropping `mast-lint-schema` from `mast-store`'s dep list), update the offending allowlist entry in the same commit as the Cargo.toml edit, and update the matching `build-topology` rule.
- **Don't shadow `mast-internal-utils::sort` with inline `keys().sorted()`.** Top-level `AGENTS.md` calls out `sorted_keys` / `sorted_keys_by` as the canonical sort style. Inline sorts pass review but multiply the surface that breaks under future ordering changes.
- **Don't `std::fs::write` in new writers.** Reach for `mast_internal_utils::fs::atomic_write` and pair it with `ensure_within_root` if the path is caller-supplied. Hand-rolled write+rename loses the symlink resolution and `EEXIST`-retry semantics that `atomic_write` provides.

## Dependency pointers

- **`mast-internal-utils`** — consumed by `config/`, `lint/`, `inspect/`, `store/`, `cli/`. **Must NOT be imported by** the lower-layer crates (`mast-grammar`, `mast-lang-*`, `mast-index`, `mast-lint-schema`); their minimal dep footprints are pinned by the `build-topology` spec and the bazel `visibility` package_groups in the root `BUILD.bazel`. Run `cargo tree -p <crate>` to inspect actual edges.
<!-- MAST:BEGIN -->
<!-- MAST:GENERATED -->
<!-- This zone is auto-generated by `mast context render`. Do not edit by
     hand -- re-render replaces between MAST:BEGIN and MAST:END only. -->

## Targets in `internal/` (6 files, 9 target chips)

### `internal/entity-core/src/lib.rs`

- `persist-layer` $entity_core [active] -- redb-backed persistence layer with content-addressed snapshot storage...

### `internal/graph-core/src/lib.rs`

- `corpus-graph-unification` $graph_core_lib [active] -- Corpus graph unification: typed-graph ADT for the data plane with...
- `lang-march` $graph_core [active] -- L6 architecture layer: .march file format, unified parser entry with...
- `march-typing` $graph_core_ext [pending] -- Component type system for .march: polymorphic keywords, composes...

### `internal/onboarding-core/src/lib.rs`

- `doctor` $guidance [active] -- mast doctor -- binary-native onboarding phase diagnosis over the shared...
- `doctor` $phase_ladder [active] -- mast doctor -- binary-native onboarding phase diagnosis over the shared...

### `internal/op-core/src/lib.rs`

- `op-core` $op_core_crate [pending] -- Operation core: infrastructure vocabulary for the operation lifecycle,...

### `internal/utils/src/fs.rs`

- `manager-transact` $write_lock [active] -- Transactional atomicity: transact method, validation-inside-lock,...

### `internal/utils/src/lib.rs`

- `manager-transact` $content_fingerprint [active] -- Transactional atomicity: transact method, validation-inside-lock,...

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
