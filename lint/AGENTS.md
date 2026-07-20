# lint/ — AGENTS.md

## Purpose

The `lint/` workspace member validates `.mspec` files at two levels: per-file correctness (`lint`) and cross-spec consistency (`link`). The unified entry point `check` combines both, and `load` is the single-parse backbone that now underpins `check` and `link` so each spec file is parsed exactly once per invocation (`lint-load`). This crate owns all validation logic — the parser defers semantic checks here, and the CLI delegates to `check`.

The Rust port collapses the Go file split (`lint.go`, `linker.go`, `graph.go`, `check.go`, `load.go`) into a single `lint/src/lib.rs`. The `lint/schema/` sub-crate (`mast-lint-schema`) owns the immutable 6-field core schema and parses project-level `mspec.schema` extension fields.

**Crate name:** `mast-lint` (main crate) and `mast-lint-schema` (sub-crate at `lint/schema/`).

## Public API

Module purpose: validation entry points and data shapes. See `lint/src/lib.rs` for signatures.

### Types

- `Severity` — re-exported from `mast-lint-schema`; serializes as bare lowercase strings.
- `Result` — per-finding record; `file` and `spec_id` are mutually exclusive (per-file vs linker). Typed projection `Result::scope()` returns `Option<FindingScope>` for structural matching.
- `LinkError` — linker-side finding with `spec_id`, `severity`, `code`, `message`; `line = 0` means graph-level.
- `SpecGraph` — re-exported from `mast-lint-export`; per-kind registries: `specs: HashMap<SpecId, Spec<Linked>>` (L7), `archs: HashMap<SpecId, Arch<Linked>>` (L6), `vocabs: HashMap<SpecId, Vocab<Linked>>` (L5), topological `order` over L7 deps, and `errors`.

### Per-kind typestate (Wave B1.6)

The three file kinds are top-level types from `mast-lint-export`: `Spec<S>` for L7 (`.mspec`), `Arch<A>` for L6 (`.march`), `Vocab<V>` for L5 (`.mtypes`). Each carries the per-kind AST as a direct field (`Spec.sf: SpecFile`, `Arch.mf: MarchFile`, `Vocab.mf: MtypesFile`) — no projection panic, no outer-enum dispatch. Phase parameters (`Parsed`, `Linked`) gate access: `Spec<Linked>::resolved()` exists only on the linked phase, so verifiers needing the placeholder → symbol map are forced by the type system to take `&Spec<Linked>`. `link_pure` consumes `Vec<Spec<Parsed>>` (L7-only) and produces a `SpecGraph`; `link_pure_all` accepts the L6/L5 inputs alongside. The L7-only verifiers iterate `graph.specs.values()` — no `let-else` filter on kind because the registry is already homogeneous.

### FindingCode (M10)

Closed enum replacing the old `code: String` shape. Dep-aware suppression of `target-conflict` / `ref/target-overlap` is a structural `match` on `FindingCode::TargetConflict` / `FindingCode::RefTargetOverlap`, not a substring scan. Variants cover schema codes (forwarded via `FindingCode::Schema(SchemaCode)`), every per-file validator, every linker verifier, plus a `FileIo` catch-all. The §8.1 escape hatch `FindingCode::Unknown(String)` exists only for `FromStr` round-trips on wire input; in-crate producers always emit a typed variant. `FindingCode::is_dependency_suppressible()` returns `true` exactly for the two dep-aware variants.

### Functions

`lint` / `link` / `load` / `check` plus `_with_schema` variants, the M8 pure/IO split (`link_pure`, `verify_file_refs_io`, `load_io`, `load_io_with_schema`), and `verify_graph`. See `lint/src/lib.rs` for signatures.

`load` is the single-parse entry point: walks the root via `mast_index::discover`, parses each `.mspec` exactly once, runs per-file `lint`, and feeds the shared `Vec<Spec<Parsed>>` into the linker. `check` resolves the schema via `mast_config::load` + `schema::load_extension` and filters per-file results by the caller's `paths`; `link` discards the `Vec<Result>`. No-schema variants delegate to `_with_schema` using `schema::core_schema()`.

`link_pure` / `load_io` split the pipeline into a pure analytical core and an IO shell (`mast.toml` resolution, `.mspec` reads, `@file=` existence checks). The pure half is total over `(specs, dir, schema)`; the IO half returns `Err(std::io::Error)` only when configuration resolution fails. `mast_store::Corpus<S>::load` (M24 typestate) is the one consumer reaching directly into `lint::load_io`.

## Conventions

### lint — per-file checks

Runs validators in registration order via the `CORE_VALIDATORS` registry (M11). Each implements the `Validator` trait (`run` + `name`). For the full validator catalog, see `lint/src/lib.rs` `CORE_VALIDATORS`.

Order is load-bearing — wire output ordering depends on it. Adding a validator: define a unit struct, `impl Validator for it`, append to `CORE_VALIDATORS`. The compiler ensures dispatch wires up; the pre-M11 hazard of "validator added but `results.extend(...)` line forgotten" is structurally impossible.

`lint` returns `Vec<Result>` with both `file` and `spec_id` empty; the caller (`check`) fills `file`.

### Severity rules

Most findings are `Error`. The `Warning`-tier set: open markers, rationale-style constraint keys, `status: new` specs with rules but no open markers, shadowing, target conflict, ref/target overlap, and `@file=` exists-but-symbol-missing. See `CORE_VALIDATORS` / `LINK_VERIFIERS` in `lint/src/lib.rs` for the per-emitter severity wiring.

Weasel words are matched case-insensitively at word boundaries and skipped for Define values beginning with `@file=`. The list lives in `check_weasel_words` in `lint/src/lib.rs`.

### link — three-phase cross-spec linker

Always returns a `SpecGraph` (no `Option` / `Result` wrapper). Check `graph.errors.is_empty()` for success. See ADR-001 for the design rationale.

**Phase 1: Collect** — For each `.mspec` discovered via `mast_index::discover(dir)`: parse, extract exports (Define entries), extract imports from `Depends on`. Duplicate Define names within a spec are rejected as `LintError::DuplicateDefineEntry`; duplicate spec IDs across files as `FindingCode::DuplicateSpecId`.

**Phase 2: Resolve in topological order** — `build_dep_graph` + Kahn's algorithm with byte-lexicographic tie-breaking (`topo_sort`); cycle detection short-circuits the rest of the linker. For each spec, resolve placeholders against the effective scope and call `Spec::<Parsed>::into_linked`.

Lookup order for placeholders (`resolve_spec`):
1. Own Define entries (local scope).
2. Inherited entries from the `extends` chain (parent exports merged into scope; child shadows parent on name collision; inherited terms propagate into `u.exports` so grandchild specs see the full chain).
3. Imported spec exports (from `Depends on`), searched in declaration order (first match wins).

The `is_exported` helper controls visibility: if a dependency has no Exports block, all Define entries are visible (backward compatibility); otherwise only listed names. Applies to both dotted references and unqualified imports. A dotted placeholder `{prefix.term}` is matched by prefix against each import's `spec_id` (no alias — the prefix IS the imported spec ID).

**Phase 3: Verify** — `verify_graph` runs the `LINK_VERIFIERS` registry (M12) via the `LinkVerifier` trait, threading a shared `VerifyCtx` (graph, schema, root, prebuilt `targets_idx` / `references_idx`) through each pass. For the full verifier catalog, see `lint/src/lib.rs` `LINK_VERIFIERS`.

The first `PURE_VERIFIER_COUNT` (== 7) entries are pure; the trailing `VerifyFileRefPaths` is the lone IO-touching pass. `link_pure` slices `[..PURE_VERIFIER_COUNT]` to skip it; `verify_graph` runs all of them. `build_file_index` builds the indices once at either entry point and threads them through `VerifyCtx`, so verifiers cannot accidentally rebuild them per pass.

### LinkError attribution

Every `LinkError` carries `spec_id`, `severity`, `code`, and `message`:

| Error type | Attributed to |
|-----------|---------------|
| Missing imported/extended spec | Importing/extending spec |
| Unresolved reference | Spec with the unresolved placeholder |
| Target conflict | First spec in the sorted ID list |
| Ref/target overlap | First target spec in the sorted ID list |
| Version mismatch | Importing spec |
| Shadowing | Spec defining the shadow |
| `@file=` path missing or symbol missing | Spec declaring the reference |
| Cycle detected | Empty `SpecId` (graph-level) |
| Duplicate spec ID | Both files (reported per collision) |
| Parse failure | `SpecId` empty; `Result.file` carries the source path |
| Collect failure with no spec ID | `SpecId` empty; `Result.file` carries the source path |

### check — unified entry point

```rust
pub fn check(root: &str, paths: Option<&[String]>) -> Vec<Result>
```

- `paths == None`: discovers all specs via `mast_index::discover(root)` and lints every one.
- `paths == Some(slice)`: discovers all specs under `root` for the linker, but runs per-file `lint` only on files in `paths`.
- **The linker always runs on the full root** regardless of `paths` (cross-spec checks are repo-wide).
- Per-file results get `file` set to the path; linker results get `spec_id` set.
- `check` copies each `LinkError.severity` into the resulting `Result.severity` as-is — it does **not** rewrite severities based on message content.
- `check` hard-fails with a single Error result when `mast.toml` cannot be located (per `mast-config` R2).

### Target conflict / ref-target overlap dedup

**Target conflicts**: same file targeted by multiple specs. The comparison uses `mast_lang_ast::file_ref_path` which strips both `#Symbol` and `:Symbol` fragments, so `@file=cli/lint.rs#run_lint_check` and `@file=cli/lint.rs#run_lint_fmt` both resolve to `cli/lint.rs`. A single spec targeting the same file with different fragments is OK (dedup is by spec ID set).

**Ref/target overlap**: file referenced by one spec and targeted by another. Same spec holding both is excluded.

Both checks are suppressed (not downgraded) when a `Depends on` relationship exists between the involved specs — see the Phase 3 section above. M10's typed `FindingCode` enum makes this suppression a structural `match` instead of a substring scan of the message.

### Dependency graph

Reverse adjacency list: `edges[importee] = [importers]` for Kahn's algorithm. `topo_sort` returns spec IDs in dependency-first order with byte-lexicographic tie-breaking. If the queue empties before processing all nodes, a cycle is detected (`FindingCode::CycleDetected`, attributed to an empty `SpecId` at the graph level).

### LintError

`collect_from_ast` returns `Result<Spec<Parsed>, Vec<LintError>>`. Pre-M29 this was `Vec<Box<dyn std::error::Error>>`; M29 replaced it with a typed `thiserror`-derived enum. Today the only structured variant is `LintError::DuplicateDefineEntry { name }`; `LintError::Other(String)` is the §8.1 escape hatch for unstructured Go-parity error strings.

## Testing

All integration tests use real file I/O and parsing — no mocks. Temp directories via `mast_lang_testutil::TempProject::new()`; spec files via `mast_lang_testutil::write_file`. Per-file `lint_test.rs` constructs `SpecFile` values via `mast_lang_parser::parse` and calls `lint` directly. Tests partition severities inline with `iter().filter(|r| r.severity == Severity::Error)` (no `filter_errors` helper).

See `lint/tests/` for the test suite. Run with `cargo test -p mast-lint` (or `-p mast-lint-schema` for the sub-crate).

## Pitfalls

- **`link` always discovers from the root.** Don't pass individual file paths to `link` — it routes through `load_with_schema` which uses `mast_index::discover` internally.
- **`check` linker runs on the full root even when `paths` is `Some`.** Intentional: cross-spec checks require the full graph. `paths` only filters the per-file `Result` subset in the return slice.
- **Don't reintroduce duplicate parsing.** `check` and `link` both route through `load_from_config` so each `.mspec` is parsed exactly once per call (`invariant.single_parse_across_stack`). A future entry point that calls `mast_lang_parser::parse` directly would violate that invariant.
- **Dependency-aware suppression.** `verify_target_conflicts` and `verify_ref_target_overlap` are fully suppressed — not downgraded — when a `Depends on` edge connects the involved specs. If you're debugging a missing warning, check the graph. The decision is structural via `FindingCode::is_dependency_suppressible`; do not reintroduce substring matching on `message`.
- **`check` does not rewrite severities.** Each validator and verifier sets its own `Severity`. Do not add message-sniffing downgrades; fix the emitter instead.
- **Don't duplicate discovery.** `mast_index::discover` is the single path for finding `.mspec` files. Don't walk the filesystem yourself.
- **`Result.file` vs `Result.spec_id`** — never set both on the same result. Per-file checks set `file`, linker checks set `spec_id`. Use `Result::scope()` for the typed projection.
- **Empty blocks are a lint error, not a parse error.** The parser accepts empty blocks; `CheckNonEmptyBlocks` rejects them at lint time.
- **Weasel word matching uses word boundaries.** The word `some` must be surrounded by non-word characters — `something` does not match.
- **`CheckPlaceholders` is per-file only.** It validates that every placeholder resolves against the spec's own `Define` entries. Genuine cross-spec references (including dotted `{specID.term}` forms) are expected to be unresolved at the per-file layer and are handled by the linker's `resolve_spec` / `VerifyUnresolvedRefs`. When running `lint` in isolation on a spec with legitimate cross-spec references, those will appear as per-file errors — run `check` for the accurate picture.
- **Placeholder collection scans Given, Then, When, and Invariant segments.** All three rule clause types and all invariant entries contribute to the placeholder set. The collector deduplicates by placeholder name.
- **`Depends on`, not `Import`.** The code and AST use the `Depends on` block name throughout; earlier design notes (including parts of ADR-001) may still say "Import" aspirationally. Match the code.
- **`VerifyFileRefPaths` reads file contents.** When `Method` is set, the verifier loads the file and checks for the method name as a substring. This is a cheap heuristic — not a parse — so it can false-positive on comments or strings that happen to contain the symbol name.
- **Validator / verifier order is load-bearing.** `CORE_VALIDATORS` and `LINK_VERIFIERS` preserve the legacy dispatch order; wire output sort downstream depends on it. Append new entries unless a reorder is explicit.
- **`Spec<Parsed>` cannot read `resolved`.** The `resolved()` accessor exists only on `Spec<Linked>`. If your verifier needs the resolution map, take `&Spec<Linked>` and the compiler will refuse parsed-only inputs at the call site (M23 §6.3 T3 invariant).
- **`mast_store::Corpus` is the typestate consumer.** `Corpus<Empty>` / `Corpus<Loaded>` / `Corpus<Indexed>` (M24, default `Indexed`) is built on top of `lint::load_io`. Don't expose construction-state Corpora out of `lint/`; that lives in `store/`.

## Dependencies

See `lint/Cargo.toml` and `lint/schema/Cargo.toml` for the dependency lists. Key boundary constraints:

- The `mast-internal-utils` edge is preserved as a Go-parity dep-graph contract; the typed-key sort helpers reach `mast_lint` only via `mast_store` re-exports today, so `[package.metadata.cargo-machete] ignored = ["mast-internal-utils"]` is set.
- **Must NOT import:** `mast-cli`, `mast-cmd`, `mast-store`, `mast-inspect`, `mast-lang-format`, `mast-lang-lexer`, `mast-lang-token`, `mast-lang-debug`. The lint crate is a library that the data plane and CLI both consume.
- `mast-lint-schema` is strictly leaf — no workspace crates beyond `mast-lang-ast`.

<!-- MAST:BEGIN -->
<!-- MAST:GENERATED -->
<!-- This zone is auto-generated by `mast context render`. Do not edit by
     hand -- re-render replaces between MAST:BEGIN and MAST:END only. -->

## Targets in `lint/` (6 files, 90 target chips)

### `lint/schema/src/lib.rs`

- `custom-headers` $schema [active] -- Unified header fields with core and extension schemas
- `gov-constitution` $schema [active] -- Constitution spec kind: Tiers block, tier total order, and kind-indexed...
- `lint-kind-dispatch` $schema_conditional [active] -- Kind-indexed per-file lint dispatch: SpecKind enum, exhaustive...

### `lint/src/cite.rs`

- `cites` $cite_module [active] -- Rule-to-rule citations with content-pinning via mast.lock

### `lint/src/gov_verify.rs`

- `gov-compliance` $compliance_check [active] -- Compliance certification: certify/pending/waive states, ratchet...
- `gov-compliance` $compliance_severity [active] -- Compliance certification: certify/pending/waive states, ratchet...
- `gov-domain-enforcement` $compliance_check [active] -- Domain enforcement: roots, enforces headers, governance binding through...
- `gov-domain-enforcement` $enforces_target_valid [active] -- Domain enforcement: roots, enforces headers, governance binding through...
- `gov-domain-enforcement` $roots_overlap [active] -- Domain enforcement: roots, enforces headers, governance binding through...
- `gov-linker-verify` $compliance_check [active] -- Governance linker verify: GovernanceIndex, roots overlap, compliance...
- `gov-linker-verify` $compliance_severity [active] -- Governance linker verify: GovernanceIndex, roots overlap, compliance...
- `gov-linker-verify` $coverage_check [active] -- Governance linker verify: GovernanceIndex, roots overlap, compliance...
- `gov-linker-verify` $enforces_target_valid [active] -- Governance linker verify: GovernanceIndex, roots overlap, compliance...
- `gov-linker-verify` $governance_index [active] -- Governance linker verify: GovernanceIndex, roots overlap, compliance...
- `gov-linker-verify` $normalize_file_ref [active] -- Governance linker verify: GovernanceIndex, roots overlap, compliance...
- `gov-linker-verify` $roots_overlap [active] -- Governance linker verify: GovernanceIndex, roots overlap, compliance...
- `gov-linker-verify` $structural_constraint [active] -- Governance linker verify: GovernanceIndex, roots overlap, compliance...
- `gov-linker-verify` $verify_governance [active] -- Governance linker verify: GovernanceIndex, roots overlap, compliance...

### `lint/src/lib.rs`

- `cites` $linker [active] -- Rule-to-rule citations with content-pinning via mast.lock
- `cites` $linter [active] -- Rule-to-rule citations with content-pinning via mast.lock
- `custom-headers` $linker [active] -- Unified header fields with core and extension schemas
- `custom-headers` $linter [active] -- Unified header fields with core and extension schemas
- `design-lifecycle` $lint_validators [active] -- Design-doc-as-anchor lifecycle: AnchorKind ADT, naming convention,...
- `gov-compliance` $collect_compliance [active] -- Compliance certification: certify/pending/waive states, ratchet...
- `gov-compliance` $linker [active] -- Compliance certification: certify/pending/waive states, ratchet...
- `gov-compliance` $linter [active] -- Compliance certification: certify/pending/waive states, ratchet...
- `gov-constitution` $linter [active] -- Constitution spec kind: Tiers block, tier total order, and kind-indexed...
- `gov-domain-enforcement` $enforces_validators [active] -- Domain enforcement: roots, enforces headers, governance binding through...
- `gov-domain-enforcement` $linker [active] -- Domain enforcement: roots, enforces headers, governance binding through...
- `gov-domain-enforcement` $linter [active] -- Domain enforcement: roots, enforces headers, governance binding through...
- `gov-domain-enforcement` $roots_validators [active] -- Domain enforcement: roots, enforces headers, governance binding through...
- `gov-linker-verify` $governance_mod [active] -- Governance linker verify: GovernanceIndex, roots overlap, compliance...
- `gov-linker-verify` $verify_graph [active] -- Governance linker verify: GovernanceIndex, roots overlap, compliance...
- `lang-march` $resolver [active] -- L6 architecture layer: .march file format, unified parser entry with...
- `lint-check` $check_entry [active] -- Unified Check library API: per-file lint plus cross-spec linker with...
- `lint-check` $result_type [active] -- Unified Check library API: per-file lint plus cross-spec linker with...
- `lint-kind-dispatch` $kind_slices [active] -- Kind-indexed per-file lint dispatch: SpecKind enum, exhaustive...
- `lint-kind-dispatch` $lint_entry [active] -- Kind-indexed per-file lint dispatch: SpecKind enum, exhaustive...
- `lint-kind-dispatch` $lint_with_schema [active] -- Kind-indexed per-file lint dispatch: SpecKind enum, exhaustive...
- `lint-kind-dispatch` $validators_for_kind [active] -- Kind-indexed per-file lint dispatch: SpecKind enum, exhaustive...
- `lint-linker-graph` $build_dep_graph [active] -- Dependency graph construction and cycle detection for the cross-spec...
- `lint-linker-graph` $dep_graph_type [active] -- Dependency graph construction and cycle detection for the cross-spec...
- `lint-linker-graph` $topo_sort [active] -- Dependency graph construction and cycle detection for the cross-spec...
- `lint-linker-phases` $collect_from_ast [active] -- Three-phase linker contract: collect, resolve, verify
- `lint-linker-phases` $link_entry [active] -- Three-phase linker contract: collect, resolve, verify
- `lint-linker-phases` $link_from_unlinked [active] -- Three-phase linker contract: collect, resolve, verify
- `lint-linker-phases` $resolve_spec [active] -- Three-phase linker contract: collect, resolve, verify
- `lint-linker-phases` $spec_graph [active] -- Three-phase linker contract: collect, resolve, verify
- `lint-linker-verify` $any_depends_on [active] -- Verify-phase sub-check catalog: missing deps, unresolved refs, target...
- `lint-linker-verify` $any_depends_on_from [active] -- Verify-phase sub-check catalog: missing deps, unresolved refs, target...
- `lint-linker-verify` $file_ref_path [active] -- Verify-phase sub-check catalog: missing deps, unresolved refs, target...
- `lint-linker-verify` $verify_file_ref_paths [active] -- Verify-phase sub-check catalog: missing deps, unresolved refs, target...
- `lint-linker-verify` $verify_graph [active] -- Verify-phase sub-check catalog: missing deps, unresolved refs, target...
- `lint-linker-verify` $verify_missing_deps [active] -- Verify-phase sub-check catalog: missing deps, unresolved refs, target...
- `lint-linker-verify` $verify_ref_target_overlap [active] -- Verify-phase sub-check catalog: missing deps, unresolved refs, target...
- `lint-linker-verify` $verify_shadowing [active] -- Verify-phase sub-check catalog: missing deps, unresolved refs, target...
- `lint-linker-verify` $verify_spec_constraint_resolution [active] -- Verify-phase sub-check catalog: missing deps, unresolved refs, target...
- `lint-linker-verify` $verify_spec_ref_resolution [active] -- Verify-phase sub-check catalog: missing deps, unresolved refs, target...
- `lint-linker-verify` $verify_target_conflicts [active] -- Verify-phase sub-check catalog: missing deps, unresolved refs, target...
- `lint-linker-verify` $verify_unresolved_refs [active] -- Verify-phase sub-check catalog: missing deps, unresolved refs, target...
- `lint-load` $load_entry [active] -- Unified single-parse load entry point: load returns both the spec graph...
- `lint-per-file` $blocks_check [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $boundary_check [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $completeness_check [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $define_no_file_ref_check [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $dup_defines [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $header_fields [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $invariant_placeholders [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $lint_entry [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $new_open_check [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $open_markers_check [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $placeholders_check [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $rationale_check [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $result_type [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $severity_type [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $symbol_table [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $weasel_check [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file` $weasel_table [active] -- Per-file validator catalog: Lint contract, Result shape, severity...
- `lint-per-file-chips` $chip_check [active] -- Per-file rule status chip validation
- `lint-per-file-chips` $chip_valid_set [active] -- Per-file rule status chip validation
- `lint-per-file-extends` $exports_check [active] -- Per-file mast/2 extends and exports validators
- `lint-per-file-extends` $extends_check [active] -- Per-file mast/2 extends and exports validators
- `lint-per-file-rule-ids` $id_check [active] -- Per-file lint validator: rule ID well-formedness
- `lint-reserved-prefixes` $reserved_check [active] -- Per-file lint validator: reserved dotted constraint prefixes...
- `march-typing` $lint_ext [pending] -- Component type system for .march: polymorphic keywords, composes...
- `mast-governance` $lint [active] -- mast-spec project governance constitution
- `prose-width` $check_prose_width [active] -- Prose line-width policy: configurable budget, width-aware pipe reflow,...

### `lint/tests/it/link_test.rs`

- `lint-testing` $link_tests [active] -- Lint test harness discipline: in-memory per-file fixtures, TempProject...

### `lint/tests/it/lint_test.rs`

- `lang-testutil` $lint_helpers [active] -- Fixture conventions and test embedding
- `lint-testing` $parse_spec [active] -- Lint test harness discipline: in-memory per-file fixtures, TempProject...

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
