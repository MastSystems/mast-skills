# ADR-001: Three-Phase Linker for Cross-Spec Resolution

## Status

Accepted

## Context

Specs reference each other through `Depends on` blocks and support cross-spec
term references via `{placeholder}` and dotted `{specID.term}` syntax inside
rule text. The lint tooling needs to:

- Discover all `.mspec` files in a repository
- Resolve dependencies to concrete specs with minimum-version checking
- Resolve `{placeholder}` references to `Define` entries, both local and cross-spec
- Detect cycles, missing specs, version mismatches, and unresolved references
- Detect file-level conflicts between `Targets` and `References` blocks across specs
- Verify that `@file=` paths exist on disk and contain the declared method/symbol

The key design question was whether to use eager resolution (populate empty
slots and hope they fill in), forward-reference backpatching, or a structured
multi-pass approach.

### Approaches considered

**Fill-and-hope (eager empty slots):** Create empty symbol entries on first
encounter, populate when the defining spec is parsed. Problem: no clear
termination condition. When do you know a slot will never be filled? Requires
fixpoint iteration or arbitrary retry limits. Fragile when parse order changes.

**Forward-reference backpatching:** Parse files in any order, collect unresolved
references, then backpatch once all files are parsed. Problem: order-dependent
bugs. If spec A's resolution depends on B's resolution which depends on C, you
need multiple backpatch passes or careful ordering — which is just a worse
version of topological sort.

**Topological sort + single-pass resolution:** Build the dependency graph from
`Depends on` declarations, topologically sort it, then resolve in dependency
order. When you process spec X, every spec X depends on is already fully
resolved. One pass, no fixpoints, no backpatching.

## Decision

Use a **three-phase linker** modeled on standard compiler/linker design.

### Entry points: Link vs Check

There are two entry points into the linker, with slightly different Phase 1
behavior:

- **Link(dir)** — discovers every `.mspec` file under `dir`, parses each one,
  then runs Phase 2 and Phase 3. Intended for pure cross-spec link checking.
- **Check(root, paths)** — discovers every spec under `root`, parses each file
  once, runs per-file lint checks on the requested subset (`paths`; nil means
  "all"), and also feeds the parsed ASTs into the linker. This is the unified
  entry point used by the CLI.

Both entry points always discover and parse every spec under the root; `paths`
in `Check` only restricts which files receive per-file lint results, not what
the linker sees.

### Phase 1: Collect

Parse every `.mspec` file and extract declarations. Parsing has no shared
state, so the phase is parallelizable in principle, but that optimization has
not been made.

For each file, the collect step produces an **UnlinkedSpec** with:

- spec ID
- path
- parse tree
- exports map: name → `Define` entry
- imports list: each entry carries a target spec ID and a minimum version

Phase 1 also detects two classes of error immediately, before the graph is
built:

- **Duplicate `Define` names within a spec** — rejected during collect.
- **Duplicate spec IDs across files** — a second file claiming an
  already-registered spec ID is rejected.

If any Phase 1 errors occur, the linker short-circuits and returns them
without attempting Phase 2 or 3.

### Phase 2: Link

1. **Build the dependency graph** — a reverse adjacency list
   (importee → list of specs depending on it). Edges pointing at specs missing
   from the set are dropped here and reported later in Phase 3.
2. **Topologically sort** — Kahn's algorithm; specs returned in
   dependency-first order. A cycle produces a single error:
   `cycle detected: resolved N of M specs`. This message does **not**
   name the specs involved in the cycle — see "Known limitations" below.
3. **Resolve in order** — for each spec in topological order, walk every
   placeholder collected from the spec's rules and resolve it:
   - **Dotted `{specID.term}`** — look up `specID` in the spec's own imports,
     find the matching dependency in the already-linked set, and resolve
     `term` against that dependency's exports.
   - **Bare `{name}`** — first check the spec's own exports; if not found,
     walk imports in declaration order and return the first dependency whose
     exports contain `name`.
4. **Version check** — for every import, compare the dependency's version
   against the request's minimum version. If the dependency is missing from
   the linked set, the version check is skipped (the missing-spec error is
   emitted in Phase 3).

The critical invariant: **when resolving spec X, every spec that X depends on
is already in the resolved set.** This eliminates forward references and
backpatching.

### Phase 3: Verify

Phase 3 runs a fixed pipeline of checks over the fully linked graph:

- **Missing-deps check** — every import's target spec ID must appear in the
  graph. Emits `imports unknown spec "..."` as an Error.
- **Unresolved-refs check** — every placeholder in rule text must appear in
  the resolved set. Emits `unresolved reference {...}` as an Error. There is
  no suggestion machinery (no Levenshtein, no "did you mean"); the message
  names only the unresolved placeholder.
- **Target-conflicts check** — a file listed in multiple specs' `Targets`
  blocks is reported as a target conflict. Suppressed entirely when any
  pairwise `Depends on` relationship exists among the conflicting specs;
  otherwise emits a Warning.
- **Ref/target overlap check** — when spec A targets a file and spec B merely
  references it, emits a Warning. Suppressed when B depends on A. The same
  spec targeting and referencing a file is always allowed.
- **Shadowing check** — warns when a local `Define` name collides with an
  imported spec ID.
- **File-path verification** — for every `@file=` reference in `References`
  or `Targets`:
  1. Skip the spec entirely if `status: new` (files may not exist yet).
  2. Stat the path (joined with the linker's root). If missing, emit an
     Error: `@file= path does not exist: ...`.
  3. If the `Method` field is non-empty, read the file and check that the
     method/symbol string is a substring of its contents. If missing, emit a
     Warning: `method "..." not found in ...`. Read failures are surfaced as
     Errors.

Every reference in the final graph is either resolved to a concrete symbol
or reported as an error. There is no "partially linked" state.

### Suppression rules

Several Phase 3 checks intentionally suppress findings when a `Depends on`
relationship exists between the specs involved. This is non-obvious behavior
worth knowing about:

- **Target conflicts** — if any spec in the conflicting set imports any
  other spec in the same set, the conflict is dropped. The rationale is that
  two specs in a dependency relationship sharing a target file is expected
  (for example, a revision spec targeting the same file as the spec it
  refines).
- **Ref/target overlap** — the referencing spec must directly depend on one
  of the targeting specs to suppress the warning. This is asymmetric on
  purpose — only the "referencer depends on owner" direction is a legitimate
  read-through.

Neither check currently walks the dependency graph transitively; both look
only at direct `Depends on` edges.

### Data model

The linker's value shapes:

- **UnlinkedSpec** — spec ID, path, parse tree, exports map, imports list.
- **ResolvedSymbol** — origin spec ID, define entry.
- **LinkedSpec** — UnlinkedSpec plus a resolved map keyed by placeholder
  string, valued by ResolvedSymbol.
- **SpecGraph** — specs by ID, topological order, errors list.
- **LinkError** — spec ID, message, severity.

There is no separate `Scope` type and no chained scope object. Resolution is
performed inline against export maps keyed by name, and the results are
flattened into the linked spec's resolved map.

## Consequences

### Positive

- **Guaranteed termination.** Topological sort is O(V+E). Resolution is a
  single pass over the sorted order. No fixpoints, no retry loops.
- **Cycle detection is free.** Kahn's algorithm fails on cyclic graphs — cycles
  are detected as a natural byproduct, not a special case.
- **Clear error attribution.** Every link error carries the spec ID it
  originated from (with the exception of cycle errors, noted below).
- **No partial states.** The output is either a fully resolved graph
  (with no errors) or a list of errors. Consumers never handle "maybe
  resolved" references.
- **Target conflict detection is natural.** Once all specs are collected,
  comparing `Targets` entries across specs is a simple set intersection on
  extracted file paths.
- **Check parses each spec exactly once.** Per-file lint and the linker share
  the parsed ASTs; there is no double discovery or double parse.

### Negative

- **Must parse every spec before resolving any.** Both entry points discover
  and parse every spec under the root even when the caller only asks about a
  single file. There is no incremental mode and no AST cache.
- **Topological sort forbids circular dependencies.** Two specs cannot mutually
  depend on each other. This is intentional — circular dependencies between
  specs are a design smell — but may feel restrictive.
- **Phase 3 performs real file I/O.** File-path verification stats every
  referenced path and reads file contents when a method/symbol is named. On
  large repositories the linker's wall-clock time is dominated by this I/O,
  not by graph traversal.

### Known limitations

- **Cycle errors do not name the specs involved.** The topo-sort error emits
  `cycle detected: resolved N of M specs` with no spec IDs. Diagnosing a
  cycle currently requires manual inspection of the `Depends on` blocks of
  specs that did not appear in the topological order.
- **Phase 1 is sequential.** Parsing is independent per file but is currently
  run in a plain loop.
- **Suppression is one-hop only.** Both suppression rules inspect only direct
  `Depends on` edges; a transitively related spec pair will still produce a
  warning.

### Complexity

- Phase 1 (Collect): O(N) parse time, sequential.
- Phase 2 (Link): O(V+E) for topo sort plus O(N·R) for reference resolution,
  where R is the average number of placeholders per spec.
- Phase 3 (Verify): dominated by file-path verification, which performs one
  stat per `@file=` reference plus one file read per reference with a
  non-empty `Method`. In-memory checks are each O(N·R) or O(total files
  referenced).

In-memory phase costs are negligible on realistic repositories; wall-clock
time is effectively the sum of parse time and the file-system calls performed
by file-path verification.

## Future work

The following items are aspirational — they are **not** implemented today and
should not be assumed to exist when reading code.

- **`Import` declarations with aliases.** A richer import form — for example
  `Import rate as rate` — would let authors pick short local names for
  dependencies instead of using bare spec IDs in dotted references.
- **Scope chains.** A first-class `Scope` type with a defined precedence order
  (local Define → aliases → global) would make resolution rules easier to
  extend and document.
- **Suggestions for unresolved references.** Levenshtein or prefix-based
  "did you mean" hints on unresolved placeholders, using the union of local
  and imported Define names as the candidate pool.
- **Parallel Phase 1.** Parse files concurrently and merge into the unlinked
  map under a lock or via a channel.
- **AST cache / incremental mode.** Cache parsed specs so that re-running the
  linker on a single changed file does not require re-parsing every spec
  under the root.
- **Named cycle errors.** Replace the current `resolved N of M specs` message
  with the list of specs participating in the cycle.
- **Transitive suppression.** Extend the suppression rules to walk the
  dependency graph rather than looking only at direct edges.
