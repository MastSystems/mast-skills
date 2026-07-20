# store/ — AGENTS.md

## Purpose

The `mast-store` crate is the **data plane** for the mast-spec corpus. It consumes a pre-linked `mast_lint_export::SpecGraph`, promotes it into corpus entity kinds with pre-built indices, and exposes them through named facet methods on a read-only `Corpus<Indexed>` handle. It must not depend on `mast-lint` validation logic. Zero third-party dependencies (`data-plane` `invariant.zero_deps`).

All cross-spec analytics, projections, and aggregate queries above the lint layer must read from `Corpus` — never from AST nodes, `SpecGraph`, or `mast_lint::Result` directly. This is a core architectural invariant (`specs/core.mspec`, `data-plane` invariant).

## Public API

### Construction

The constructor in `store/src/lib.rs` is `Corpus::from_specs`, the pure constructor over an in-memory `mast_lint_export::SpecGraph`. IO loading lives above store: callers run `mast_lint::load_corpus_inputs` and pass the graph/root/specs_dir into `from_specs`.

### Typestate (M24, `synthesis-notes.md` §6.3 T4)

`Corpus<S>` carries a phase parameter `S` defaulting to `Indexed`, so the bare name `mast_store::Corpus` reads as `Corpus<Indexed>`:

| Phase | Marker | What's populated | What's callable |
|-------|--------|------------------|-----------------|
| `Empty` | `pub struct Empty;` | nothing | `root()`, `specs_dir()` only |
| `Loaded` | `pub struct Loaded;` | records ingested, indices unsorted | internal — not exposed as a constructor target |
| `Indexed` | `pub struct Indexed;` | sorted slices, sorted file/symbol arrays, precomputed `corpus_stats` | every facet method below |

`impl Default for Corpus<Empty>` is the only `Default` impl. `Corpus::default()` (which would resolve to `Corpus<Indexed>::default()` via the `S = Indexed` default) does **not** compile. Callers that genuinely need a zero-state corpus must spell it `Corpus::<Empty>::default()` or `Corpus::<Empty>::new()`. This structurally eliminates the pre-M24 misuse pattern where a default-constructed `Corpus` exposed the full facet surface over an empty store.

Phase transitions inside `from_specs` walk `Empty → Loaded → Indexed` via the internal `cast_phase` helper (zero-cost; only the `PhantomData<S>` marker changes).

### Record types

Seven entity structs (all `pub struct` with `#[derive(Debug, Clone, Serialize)]`) live in `store/src/lib.rs`: `SpecRecord`, `RuleRecord`, `RefRecord`, `TargetRecord`, `DepRecord`, `DefRecord`, `InvRecord`. See the file for field lists and sort keys.

`SpecRecord.extends_id`, `dep_count`, `def_count`, `inv_count`, and `custom_fields` are domain-internal — they are `#[serde(skip)]` so producer-side `serde_json::to_string(&records)` byte-matches Go's `jsonSpec` wire shape exactly. `RefRecord.method` and `TargetRecord.method` are `#[serde(skip_serializing_if = "String::is_empty")]` to mirror Go's `json:"method,omitempty"`.

`LoadIssue` is a re-export of `mast_lint_export::Result` (also re-exported by `mast_lint`). The four observable accessors `severity`, `message`, `file`, `spec_id` line up across both types.

`CorpusStats` carries spec/rule/ref/target/dep/def/inv counts plus per-status histograms. The `specs_by_status` and `rules_by_status` fields use a custom serializer (`serialize_lifecycle_map`) that sorts `HashMap` keys by their `Lifecycle::as_str()` string before emission, matching Go's `encoding/json.Marshal` deterministic key order.

### Facet methods on `Corpus<Indexed>`

The facet surface is a finite, named catalog covering generic dispatchers (one `specs/rules/refs/targets/deps/defines/invariants` method per entity kind, each taking a `&FacetSel`), browse-all accessors, per-spec lookups, file/symbol/lifecycle/custom-field indices, transitive and bounded BFS graph traversal, case-insensitive search, and `stats()`. Run `grep "pub fn" store/src/lib.rs` for the full list, or read the file.

`FacetSel` variants are `All`, `BySpec`, `ByStatus`, `ByFile`, `ByFilePrefix`, `ByName`, `Search`. Not every variant is meaningful for every kind — unsupported variants hit `unreachable_or_empty` (debug panic, release returns empty). Bounded BFS helpers treat depth `<= 0` as an empty result. `root()` and `specs_dir()` are phase-agnostic.

### CLI surface

`mast query <subcommand>` exposes every facet method. 12 subcommands: `specs`, `rules`, `refs`, `targets`, `deps`, `defines`, `invariants`, `extends`, `symbols`, `cited-by`, `stats`, `inbound`. All accept `--format text|json` and `--root`. `deps` and `extends` accept `--depth N` for bounded traversal (unspecified = unbounded, 0 = empty result). `inbound <spec-id>` composes `direct_importers`, `descendants_within(1)`, `specs_targeting_file`, and `specs_by_file` into a single inbound-relationship report (`data-plane` R18) — this is what `mast spec read` appends as its default `--- Inbound ---` section. Filter flags on each subcommand are mutually exclusive; `FilterError::MutuallyExclusive` byte-matches Go's stderr wording.

## Conventions

- **Named methods only.** No generic filter, predicate builder, or query DSL beyond `FacetSel`. The catalog is finite and auditable.
- **Fresh `Vec`s.** Every method returning a `Vec` returns a newly allocated copy via `Vec::clone` or `clone_or_empty`. Callers cannot mutate internals.
- **Empty non-empty `Vec` on miss.** Every per-spec or lookup method returns `Vec::new()` (length 0, but allocated) for unknown IDs per `invariant.unknown_id_safe`.
- **Deterministic order.** All record slices and index values are sorted once in `sort_records` at construction time by documented natural keys. Methods never re-sort.
- **Iterative BFS.** Graph traversal uses an index-into-`Vec` queue + `HashSet` visited set. No recursion.
- **Partial success.** A per-spec parse failure does not abort corpus construction. The returned `Vec<LoadIssue>` describes what went wrong.
- **Lex-sort, not topological.** `from_specs` iterates `graph.specs.keys().sorted()` rather than `graph.order` (the topological order from `mast_lint::link_pure`). This matches Go's `store/load.go:60-65` behavior; substituting topological iteration would break byte-parity on every index built downstream.

## Testing

All tests use real `mast_lint::load_corpus_inputs` on a `mast_lang_testutil::TempProject::new()` populated via `mast_lang_testutil::write_file(dir, name, content)`, then build the corpus through `Corpus::from_specs`. No mocks. See `store/tests/` for the integration coverage.

## Pitfalls

- **Don't import `mast-cli`.** This crate is a library consumed by both `mast-cli` and `mast-inspect`.
- **Don't add third-party deps.** Workspace-internal crates are fine; `serde` is the only external `dependencies` entry, and it's the workspace's pinned single source. The layer invariant (lang/lint/cli MAY NOT depend on store) is enforced by bazel `visibility` package_groups in the root `BUILD.bazel`.
- **Don't expose internal maps or slices.** Every return must be a copy.
- **Don't add mutation methods.** The Corpus is read-only by design (`invariant.no_writeback`).
- **Don't depend on or call `mast_lint` from store source.** Parsing and linking happen in callers above store; store only consumes `mast_lint_export::SpecGraph` through `Corpus::from_specs`.
- **Don't add `Default` for `Corpus<Indexed>` (or any non-`Empty` phase).** The whole point of the M24 typestate is that `Corpus::default()` should not compile.
- **Don't replace lex-sort with topological iteration in `from_specs`.** It will break byte-parity on every index. There is an inline comment at the call site flagging this for future audits.
- **`extends_id`, `dep_count`, `def_count`, `inv_count`, `custom_fields` are `#[serde(skip)]`.** Adding new domain-internal fields to a record type also requires `#[serde(skip)]` if they shouldn't appear in the CLI wire shape — the Go-side `cli/query.go` `jsonSpec` shape is the byte-parity oracle.

## Dependencies

See `store/Cargo.toml` for the imports list. Architectural notes:

`mast-lint-export` carries the shared linker graph data shapes consumed by store without depending on `mast-lint`. `mast-lint-schema` remains pinned by the dep graph contract, so `mast-lint-schema` is `cargo-machete`-ignored if unused directly.

**Must NOT import:** `mast-lint`, `mast-cli`, `mast-index`, `mast-inspect`, `mast-lang-parser`, `mast-lang-lexer`, `mast-lang-debug`, or any external crate beyond `serde`. `mast-store` is consumed by `mast-cli` and `mast-inspect` — it must stay a library. Forbidden edges are enforced by bazel `visibility` package_groups in the root `BUILD.bazel`: `store_consumers` and `lint_consumers` list the legitimate consumers explicitly, so any forbidden dep fails at `bazel build` analysis time.

<!-- MAST:BEGIN -->
<!-- MAST:GENERATED -->
<!-- This zone is auto-generated by `mast context render`. Do not edit by
     hand -- re-render replaces between MAST:BEGIN and MAST:END only. -->

## Targets in `store/` (1 files, 10 target chips)

### `store/src/lib.rs`

- `cites` $store_def [active] -- Rule-to-rule citations with content-pinning via mast.lock
- `corpus-graph-unification` $store_unify [active] -- Corpus graph unification: typed-graph ADT for the data plane with...
- `custom-headers` $loader [active] -- Unified header fields with core and extension schemas
- `custom-headers` $store_def [active] -- Unified header fields with core and extension schemas
- `data-plane` $store [active] -- Queryable data plane: zero-dependency in-memory store with named facet...
- `data-plane` $store_load [active] -- Queryable data plane: zero-dependency in-memory store with named facet...
- `gov-domain-enforcement` $domain_for_path [active] -- Domain enforcement: roots, enforces headers, governance binding through...
- `lang-march` $store [active] -- L6 architecture layer: .march file format, unified parser entry with...
- `march-typing` $store_ext [pending] -- Component type system for .march: polymorphic keywords, composes...
- `mast-governance` $store [active] -- mast-spec project governance constitution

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
