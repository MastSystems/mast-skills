# index/ — AGENTS.md

## Purpose

The `mast-index` crate is the **filesystem discovery walker** for the mast toolchain. It is the single entry point through which every other crate locates spec files on disk: given a root directory, it returns a deterministic, alphabetically-sorted list of paths that survive a fixed pruning policy (hidden dirs, `testdata/`, `.mastignore`) and an **extension check** against the closed set `{.mspec, .march, .mtypes}`.

`specs/index-discovery.mspec` is the normative spec.

**Wave 7.0 (mast/3 corpus migration):** recognition is by EXTENSION alone. The retired first-line `lang: <name>/N` signature check (formerly pinned by `specs/sig.mspec`) was dropped here because PR6c made the `lang:` header optional — a migrated, lang-less spec keeps its recognized extension but carries no `lang:` line, and gating discovery on the signature would silently drop the entire migrated corpus from `mast list`/`check`/`fmt`. The kind is carried by the extension; any `lang:`/`kind:` validation is the linter's job, not discovery's.

The workspace rule "Don't bypass `index::discover()` to walk the filesystem yourself" (`AGENTS.md`, top level) holds: spec-file discovery flows through `discover` (called by `mast_lint::load_from_config` at `lint/src/lib.rs:1358` and `mast_cli::lint::discover_specs_in_project` at `cli/src/lint.rs:46`); AGENTS.md discovery flows through `discover_with_filter` (called by `mast_cli::context` at `cli/src/context.rs:287`). Ad-hoc `std::fs::read_dir` calls elsewhere in the workspace are single-directory listings (e.g. `loop/src/onboard.rs`), not recursive walkers.

## Public API

Four functions and four data types, all in `index/src/lib.rs` — see that file for signatures.

- `discover` — flattened, sorted `Vec<String>` of spec paths (with `Issue` flattened in, `Skipped` dropped).
- `discover_entries` — typed `Vec<DiscoverEntry>` with `Spec` / `Skipped(SkipReason)` / `Issue(LoadIssue)` verdicts, in walk order.
- `discover_with_filter` — sorted paths whose basename satisfies a caller predicate; applies the same `.mastignore` / hidden-dir / `testdata/` / regular-file exclusions as `discover` but skips the recognized-extension check. Used by `mast context import` and `mast context onboard`; reimplementing a parallel walker is disallowed.
- `is_spec_file` — bool: does the file's name end with a recognized extension (`.mspec` / `.march` / `.mtypes`)? Wave 7.0: this is a pure suffix check — the file contents are never read.

Result types: `DiscoverError` (thiserror enum, `#[non_exhaustive]`, M29 introduced), `DiscoverEntry` (Spec/Skipped/Issue tri-state), `SkipReason` (1-1 with a file-system situation, keeping `classify_entry`'s match exhaustive), `LoadIssue` / `LoadIssueKind` (shape matches `lint::Result` so callers can lift into a finding without translation).

## The extension-recognition rule (Wave 7.0)

`is_spec_file` and the walker's `classify_entry` recognize a file as a spec iff its base filename ends with one of the closed set `RECOGNIZED_EXTENSIONS = {.mspec, .march, .mtypes}` (`has_recognized_extension`, `index/src/lib.rs`). Nothing else is consulted:

- The file contents are never read for recognition. `is_spec_file` is a pure suffix check, so it returns `true` for a recognized-extension path even if that path does not exist on disk.
- The retired first-line `lang: <name>/N` signature check (and its legacy `lang mast/N` space form) is gone. PR6c made the `lang:` header optional; a migrated lang-less spec has no `lang:` line but MUST stay discoverable.
- The kind is carried by the extension. Cross-signature validation (a `.march` whose body says `lang: mast/2`, a malformed `lang:` value, etc.) is the linter's responsibility, not discovery's.

The walker's regular-file branch (`classify_regular_file`) still performs one `File::open` — solely to detect the M4 "exists but cannot be read" (`chmod 000`) case, which it surfaces as `DiscoverEntry::Issue`. A successful open yields `Spec`; a `PermissionDenied` yields `Issue`; any other open error is treated as `Skipped`.

## `.mastignore` semantics

The walker loads `<root>/.mastignore` once at the top of `discover_entries` / `discover_with_filter` via `load_ignore_file` (`index/src/lib.rs:421`). Loading rules:

- Read line by line. Each line is trimmed.
- Lines that are empty after trimming, or whose first non-whitespace character is `#`, are dropped (`index-discovery` R5).
- Absent `.mastignore` → empty pattern list, no error (`index-discovery` R5 `file_absent`).

Matching is done by `matches_ignore` (`index/src/lib.rs:435`) against the path **relative to the walk root** (forward-slash form via `to_string_lossy`):

| Pattern shape | Semantics | Source |
|---------------|-----------|--------|
| ends with `/` | directory pattern: matches the relative path equal to `pat` minus the slash, or anything starting with `pat`. Prunes the subtree. | `index-discovery` R6 `directory_pattern` |
| no trailing slash | glob pattern matched against the relative path via the in-crate `glob_match` (`index/src/lib.rs:454`). | `index-discovery` R6 `file_pattern` |

The glob dialect is a minimal subset of Go's `filepath.Match`, implemented without external dependencies:

- `*` matches zero or more characters that are **not** `/` (single path-component greedy match).
- `?` matches exactly one character that is not `/`.
- All other characters match literally.

This is intentionally narrower than `gitignore`: there is no `**`, no leading-`!` negation, no anchor handling, no character classes. The pattern set is matched against every directory **and** every regular file during the walk (directory patterns prune subtrees, glob patterns drop individual files).

## Walk order and determinism

`visit_dir` (`index/src/lib.rs:239`) reads each directory via `std::fs::read_dir`, collects the children into a `Vec<PathBuf>`, and **sorts that vector** before iterating. Because each level is locally sorted by path, the final flattened output of `discover` is byte-stable across runs. `discover` itself does a final `paths.sort()` after collection (`index/src/lib.rs:136`) which is redundant given the per-level sort but cheap insurance and explicit at the boundary.

The pruning order during the directory recursion is:

1. `symlink_metadata` — never follows symlinks, so a bare symlink is classified by its own `FileType` before any stat dereferences (potentially blocking on) its target.
2. **Directories:** hidden (`name.starts_with('.')`, except the root itself), `testdata`, and `.mastignore`-matched directories are pruned before descent.
3. **Non-directories:** classified by `classify_entry` (`index/src/lib.rs:301`), which applies extension filter → ignore patterns → file-type discrimination (regular / symlink / FIFO / socket / device).

Symlinks are resolved one level: a symlink whose target is a regular file is treated as a regular file (and the resolved metadata is used); any other symlink target lands in `SkipReason::SymlinkToNonRegular`. The walker does NOT recurse through symlinked directories, matching Go's `filepath.Walk` default.

## Conventions

- **Single discovery surface.** All recursive `.mspec` discovery in the workspace MUST flow through `discover` / `discover_entries` / `discover_with_filter`. Single-directory `std::fs::read_dir` calls for non-discovery purposes (counting children, listing top-level entries) are acceptable.
- **Exhaustive classification.** Every path the walker inspects produces exactly one of `Spec`, `Skipped(reason)`, or `Issue(load_issue)`. New file-system cases land as new `SkipReason` variants — never as an untyped early `continue` inside `visit_dir`.
- **Don't surface skips.** The `Skipped` arm of `DiscoverEntry` is for diagnostics inside discovery only. Per `sig` R3 `no_match` and `index-discovery` R9 `no_warning_surface`, `discover` returns a plain `Vec<String>` and never raises a warning for a silently skipped file.
- **Do surface unreadable regular files.** A regular `.mspec` whose `open()` returns `PermissionDenied` is surfaced as `DiscoverEntry::Issue` and flattened into the `Vec<String>` returned by `discover`, so downstream readers produce a visible IO error instead of silently dropping the spec (M4). `is_unreadable` (`index/src/lib.rs:373`) discriminates the canonical `chmod 000` case.
- **Sort, don't rely on filesystem order.** `read_dir` order is filesystem-specific. Every directory listing is `Vec::sort`-ed before iteration.
- **Hand-rolled glob.** `glob_match` is a 17-line in-crate matcher; the crate stays free of `glob`/`globset`/`regex` dependencies to keep `mast-index`'s dep surface minimal.

## Testing

See `index/tests/` — a single integration file exercises every behavior described above (no shared fixtures; `temp_dir` + canonicalize + atomic-counter namespacing only). FIFO and `chmod 000` cases use `mkfifo(1)` and `std::os::unix::fs::PermissionsExt` — no `libc`, no `nix`, no `unsafe`.

## Pitfalls

- **Don't open before classifying file type.** Pre-H4 the walker called a content check on every recognized-extension path, which blocked indefinitely on FIFOs waiting for a writer. `classify_entry` MUST consult `symlink_metadata().file_type()` before any `File::open`.
- **Don't reintroduce a content/signature gate in discovery.** Wave 7.0 recognition is by extension alone; the single `File::open` in `classify_regular_file` exists only for the M4 unreadable-file (`chmod 000`) probe, not to inspect the body. Validating `lang:`/`kind:` is the linter's job — adding a content gate here would re-drop the lang-less migrated corpus.
- **Don't silently drop unreadable specs.** A regular recognized-extension file that fails to open with `PermissionDenied` MUST land in `DiscoverEntry::Issue`, not `Skipped`. The M4 contract is that CI surfaces a visible IO error rather than masking missing content.
- **Don't follow symlinks recursively.** Symlinks to directories are skipped (the matching `SymlinkToNonRegular` path falls through since `file_type().is_file()` is false). Symlink loops are not the walker's problem because it never descends through one.
- **Don't add a `**` glob.** The in-crate `glob_match` is intentionally narrow (`*` and `?` only, no path-spanning wildcard). Spec authors who need to ignore a subtree use the trailing-slash directory form.
- **Don't introduce a `Warnings` channel.** `sig` R5 `no_warnings_field` and `index-discovery` R9 `no_warning_surface` pin the contract: skipped files are silent. Adding a warning surface is a spec amendment, not a refactor.
- **Don't widen the dependency footprint.** The crate has exactly one external dep (`thiserror`) and that's all `index/Cargo.toml` should ever declare.

## Architectural invariants

`mast-index` sits at the bottom of the dependency graph: imported by `mast-lint`, `mast-cli`, and `mast-store` (transitively); imports nothing from the workspace. Single external dep is `thiserror` — see `index/Cargo.toml`. `#![forbid(unsafe_code)]` at the crate root, enforced by `internal/archtest/tests/forbid_unsafe.rs`.


<!-- MAST:BEGIN -->
<!-- MAST:GENERATED -->
<!-- This zone is auto-generated by `mast context render`. Do not edit by
     hand -- re-render replaces between MAST:BEGIN and MAST:END only. -->

## Targets in `index/` (1 files, 5 target chips)

### `index/src/lib.rs`

- `index-discovery` $discover [active] -- Spec discovery walker: .mspec/.march/.mtypes file finder with ignore...
- `index-discovery` $load_ignore [active] -- Spec discovery walker: .mspec/.march/.mtypes file finder with ignore...
- `index-discovery` $matches_ignore [active] -- Spec discovery walker: .mspec/.march/.mtypes file finder with ignore...
- `mast-governance` $index [active] -- mast-spec project governance constitution
- `sig` $is_spec_file [active] -- Spec file recognition: extension-based identification of...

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
