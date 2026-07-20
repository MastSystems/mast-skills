# Code Style & Architecture Principles

How we build **mast-spec**: the reasoning that governs the Rust toolchain
(`lang/` → `lint/` → `store/` → `cli/`) and the `web/` React SPA. Distilled from
[`AGENTS.md`](AGENTS.md) and [`docs/TYPE_SYSTEMS_REFLEXES.md`](docs/TYPE_SYSTEMS_REFLEXES.md),
and grounded in the crates and specs that actually enforce it. The reflexes are
language-independent — examples are given in Rust (the toolchain) and TS/React
(the SPA), and each is anchored to the mast crate, spec, or CI gate that makes it
real here rather than aspirational.

> **The one reflex underneath everything:** *Push structure into the type, so
> you and the compiler can both reason about less.* Every principle below is a
> form of **subtraction** — deleting possibilities from your data model, your
> function bodies, your call graph, your error handling, and your designs until
> what's left is correct by construction.

---

## 0. The North Stars

1. **One source of truth.** Every fact lives in exactly one place. Everything
   else derives from it. Duplication of *fact* (not just code) is the root of
   most drift bugs.
2. **Layer separation.** Data fetching, data modeling, and view are three
   different jobs with three different failure modes. Keep them in three
   different places.
3. **Make illegal states unrepresentable.** If a combination of values should
   never exist, the type system should refuse to let you write it.
4. **Parse, don't validate.** Check once at the boundary, return a refined type,
   then trust it everywhere downstream.
5. **Honest signatures.** A function's type must tell the whole truth about what
   it needs and what it does — including effects and failure.
6. **Local reasoning.** You should be able to understand a function by reading
   it and its signature, without tracing the whole call graph.

If a change makes one of these *more* true, it's probably right. If it makes one
*less* true, stop and reconsider.

---

## 1. Layered Architecture (dependencies point one way)

The single most important structural rule: **each layer only knows about the
layer beneath it, and the dependency arrows point one way.** mast-spec has two
instances of this rule — the Rust toolchain and the web SPA — and both are
enforced mechanically, not by convention alone.

### The Rust toolchain (the backbone)

```
cmd/mast    ← binary entrypoint; thin wiring (std::process::exit(mast_cli::run(...)))
cli/        ← clap subcommand bodies (lint, inspect, query, spec, init, hook)
inspect/    ← read-only projections over mast_store::Corpus (pure, no filesystem)
lint/       ← per-file lint() + cross-spec link(), unified by check()
store/      ← zero-dependency in-memory data plane: Corpus with named facet methods
lang/       ← .mspec frontend: token → lexer → ast → parser → format
index/, cfg/ ← discovery + mast.toml loading
```

- **Lower layers never import higher ones.** `lang/`, `lint/`, `inspect/`,
  `store/`, `index/` are libraries; they must not import `cli/` or `cmd/`. This
  is enforced at `bazel build` analysis time by `visibility` package_groups in
  the root `BUILD.bazel` (`cli_consumers`, `store_consumers`, …) — a forbidden
  edge fails the build. Governing spec: `build-topology`.
- **`store/` is a zero-dependency data plane.** No third-party deps (only
  `serde` is allowed); all cross-spec analytics flow through `Corpus` facet
  methods. Governing specs: `data-plane`, `core`.
- **Discovery has one path.** All `.mspec` discovery goes through
  `index::discover()`; nothing walks the filesystem itself.

### The web SPA (the same rule, in TS)

```
src/views/        ← React components. Consume DOMAIN ENTITIES only.
src/components/    ← Reusable chrome / UI primitives. No business logic.
src/services/      ← The I/O layer. TanStack Query hooks + fetch functions.
src/domain/        ← Entity classes with private ctors + static fromGraphQL factories.
src/generated/    ← graphql-codegen output (gitignored). The proto-equivalent.
```

### The rules that make it work (web layer)

- **Boundary discipline.** Only `src/domain/` may import from `src/generated`.
  The GraphQL SDL types stay *inside* the domain layer; views and services see
  domain entities only. When the schema renames a field, exactly one factory
  breaks at compile time — the change never reaches view code. (Governing spec:
  `web-frontend`; see [`web/AGENTS.md`](web/AGENTS.md).)
- **Entities are wrappers with one creation path.** Each domain entity has a
  private constructor and a single static `fromGraphQL(proto)` factory. The
  factory is the *only* way to make one. There is no hand-written converter
  scattered around to drift out of sync. (This is "parse, don't validate"
  wearing an OOP hat.)
- **The service layer hides data dispatch.** Each view gets a service module
  exposing a `use<View>X()` hook (for components) and a `fetch<View>X()`
  function (for tests/SSR). **Views never call the query client directly.**
- **Typed routes, no stringly-typed paths.** Route params flow through
  `@tanstack/react-router` `createRoute` + `useParams`, not raw string soup.

### Why this layering specifically

Each boundary isolates a *kind of change* so it can't ripple:

| Change | Breaks only… |
|--------|--------------|
| `.mspec` grammar / parser change | `lang/` (then `lint/`), never `store/` or `cli/` |
| GraphQL schema field renamed / reshaped | the domain factory in `src/domain/` |
| Caching / retry / endpoint change | the service layer |
| Visual redesign | the view layer |

This is **Functional Core, Imperative Shell** (Gary Bernhardt): `store/` +
`inspect/` + `src/domain/` are the pure data-shaping core; `cli/`, `serve`, and
`src/services/` are the thin imperative shell that does I/O. Push decisions into
the pure core that's trivial to test; keep a thin effectful edge.

### Anti-patterns (refuse these in review)

- A lower crate importing `cli/` or `cmd/`; a view calling the GraphQL client or
  importing a generated type directly.
- A "converter" function that maps wire shape → app shape, living anywhere other
  than the entity factory. (There must be exactly one mapping, and it's the
  factory.)
- Business logic (filtering, deriving totals, status computation) living in a
  component's render body instead of on the domain entity or a pure helper.
- Cross-spec analytics that traverse the AST directly instead of going through
  `mast_store::Corpus`.

---

## 2. Algebraic Data Types: Model the States That Exist

Stop modeling state as "a struct with optional fields and a boolean flag."
Model it as "a union of the states that actually exist."

```ts
// ✗ Before: 2^3 = 8 representable states, only 3 are legal.
type UserCard = {
  isLoading: boolean;
  data?: User;
  error?: Error;
};
// What is { isLoading: true, data: someUser, error: someError }? The type says fine.
// Every consumer writes defensive `if (x != null && y != null)` to paper over the gap.
```

```ts
// ✓ After: the type has exactly the legal states. Illegal ones can't be written.
type UserCard =
  | { kind: "loading" }
  | { kind: "success"; user: User }
  | { kind: "error"; error: Error };

function render(c: UserCard) {
  switch (c.kind) {
    case "loading": return <Spinner />;
    case "success": return <Profile user={c.user} />;   // c.user only exists here
    case "error":   return <Err msg={c.error.message} />;
    default: { const _: never = c; return _; }           // exhaustiveness check
  }
}
```

- `c.user` is reachable **only** when `c.kind === "success"`. Narrowing enforces it.
- Add a fourth state (`"stale"`) and **every** `switch` fails to compile until
  it's handled. Missed cases become compile errors, not production incidents.
- The same shape is Rust/Swift `enum`, Kotlin `sealed interface`, OCaml/Haskell
  tagged unions. One mental model, many syntaxes.

**The daily win is deletions:** nullable chains, defensive branches, and "this
shouldn't happen" comments disappear because the type already ruled them out.

**In mast:** `SpecKind`, `Lifecycle`, `Severity`, and `Barrier` are exactly these
unions; `lint-kind-dispatch` mandates *exhaustive* per-kind lint dispatch, so
adding a spec kind forces every match to handle it.

---

## 3. Parse, Don't Validate

Validation checks a predicate and throws the evidence away — so you re-check the
same condition at every call site. Parsing checks once and returns a *refined
type* that structurally cannot be the bad case.

```ts
// ✗ Validate: the proof is discarded; everyone re-checks.
function sendEmail(addr: string) {
  if (!addr.includes("@")) throw new Error("bad email"); // again. and again.
  // ...
}

// ✓ Parse: check once at the boundary, carry the refined type forever after.
type Email = string & { readonly __brand: "Email" };
function parseEmail(s: string): Email | null {
  return s.includes("@") ? (s as Email) : null;
}
function sendEmail(addr: Email) { /* addr is *known* valid; no re-check */ }
```

- Every API response is parsed **once**, at the domain-factory boundary, into
  entities the rest of the app can trust.
- Push the proof to the edge (`parseConfig(): Result<Config, Error>`,
  `fromWire(): Entity`) and let the interior assume success.
- A function returning `Email | null` (or `Option`/`Result`) is *structurally*
  incapable of pretending a bad value is good. There is no sentinel, no `-1`,
  no magic string. The type is the proof.

**In mast:** the parser accepts "semantically suspect" input and always yields a
partial AST; `lint/` is the single place that rejects invalid semantics. `load()`
parses once and every projection reads that one pass. `AsciiBuffer`
(`corpus-encoding`) parses the ASCII-only contract at the boundary so the
interior never re-checks encoding.

---

## 4. Parametricity: Let Signatures Constrain the Body

The fewer capabilities a type parameter has, the fewer ways the function can be
written — often exactly one. A signature in this style is a near-specification.

```ts
// ✗ Stringly-typed: the body can invent data, return null, fabricate a User.
function firstOrDefault(xs: any[], fallback: any): any {
  return xs.length > 0 ? xs[0] : fallback;
}

// ✓ Parametric: the only `T` values in scope are xs[0] and fallback.
// It cannot return "oops", null, or a User from thin air. The reviewer doesn't
// need to read the body — the type already ruled out the bug.
function firstOrDefault<T>(xs: readonly T[], fallback: T): T {
  return xs.length > 0 ? xs[0] : fallback;
}
```

- Read a signature by asking **"what can this *not* do?"** A `<T>` that appears
  in the signature but in no concrete operation cannot be inspected, compared,
  serialized, or fabricated.
- Prefer `unknown` over `any`. `any` deletes the type system locally; `unknown`
  forces you to narrow before use.
- Write one small generic helper instead of five concrete near-duplicates.
- "Constraints liberate": the more you forbid the parameter to do, the more both
  the compiler and the reader know for certain.

**In mast:** `graph-core`'s typed-graph ADT and the generic `Corpus` facet
methods are parametric over node/edge kinds, so one traversal serves `deps`,
`extends`, `cites`, and `connects` instead of four hand-rolled walkers.

---

## 5. Purity & Referential Transparency: Local Reasoning

An expression is *referentially transparent* if replacing it with its result
doesn't change the program's meaning. Pure functions are the only ones you can
read in isolation. **Effects must appear in the type** or this breaks.

```ts
// ✗ Hidden effects: untestable without mocks, unreadable without tracing.
function chargeOverdue(db, mailer, now) {
  for (const u of db.queryUsers()) {
    if (u.balance < 0 && daysSince(u.lastCharged, now) > 30) {
      db.zeroBalance(u.id);
      mailer.send(u.addr, "You were charged.");
    }
  }
}

// ✓ Pure core: data in, data out. Test with a table of examples — no mocks, no clock.
function overdue(users: readonly User[], now: Date): Charge[] {
  return users
    .filter(u => u.balance < 0 && daysSince(u.lastCharged, now) > 30)
    .map(u => ({ id: u.id, addr: u.addr }));
}

// ✓ Thin imperative shell: the only place effects live.
function applyCharges(db, mailer, charges: readonly Charge[]): void {
  for (const c of charges) { db.zeroBalance(c.id); mailer.send(c.addr, "You were charged."); }
}
```

- The pure core is trivially testable, cacheable, parallelizable, replayable
  against last week's snapshot, and callable from a dry-run path.
- In React this is everywhere: render must be a pure function of props+state;
  reducers are `(state, action) => state` with no I/O; effects (data, timers,
  subscriptions) live in `useEffect`/services, never in render.
- The reflex: **write pure helpers, isolate effects at the edges.**

**In mast:** `inspect/` is pure projections over `mast_store::Corpus` with **no
filesystem access**; `store/` returns fresh vecs and never mutates. The
imperative shell (file discovery, atomic rename on `spec write`) lives in `cli/`
and `index/`, never in the analytics core.

---

## 6. Monads in Disguise: One Combinator per Effect

A monad is just "do an effectful thing, then do something that depends on the
result" — `flatMap`/`andThen`. You've used it for years under other names:

| Name in the wild | The pattern |
|------------------|-------------|
| `Promise.then` / `await` | `flatMap` for async |
| `?.` / `??` optional chaining | bind for nullable |
| `Array.prototype.flatMap` | bind for lists |
| `arr.map(...).filter(...)` pipelines | functor/monoid composition |

**Pattern-recognition is the portable skill.** When you see a ladder of
`.then().then()`, a pyramid of `if (x != null) { if (y != null) { ... } }`, or
the forty-seventh repeated error-propagation block, recognize the shape and
reach for the right combinator:

```ts
// ✗ Callback / null-check pyramid.
function totalForUser(id, cb) {
  getUser(id, (e, user) => {
    if (e) return cb(e);
    if (!user) return cb(null, 0);
    getOrders(user.id, (e, orders) => {
      if (e) return cb(e);
      sumTotals(orders, cb);
    });
  });
}

// ✓ Same dependency structure, error scaffolding absorbed by the abstraction.
async function totalForUser(id: string): Promise<Money> {
  const user   = await getUser(id);
  const orders = await getOrders(user.id);
  return sumTotals(orders);
}
```

**Applicative ≠ Monad — a real design decision:**
- Use a **monad** (sequential `await`, `?`) when each step *depends* on the
  previous and short-circuiting on first failure is correct.
- Use an **applicative** (`Promise.all`, validation that accumulates errors)
  when the effects are *independent* and you want them all — e.g. a form
  validator that highlights every bad field, not just the first; a parallel API
  fan-out. `Promise.all` is applicative; a chain of `await`s is monadic.

**In mast:** Rust's `?` is `flatMap` for `Result` — every crate-public error is a
`thiserror` enum (M29), so `?` propagates typed errors up the stack instead of
repeated `if err != nil`. The linker is the applicative case: it *accumulates*
`Finding`s across a spec rather than bailing on the first, so one run reports
every violation.

---

## 7. Type-Driven Design: The Compiler as Collaborator

Design at the **signature first**. Once the type is precise, the space of lawful
implementations collapses and the body tends to write itself.

- **Branded / nominal types** for identifiers so they can't be swapped:

  ```ts
  type UserId  = string & { readonly __brand: "UserId" };
  type OrderId = string & { readonly __brand: "OrderId" };
  function getOrder(userId: UserId, orderId: OrderId) { /* ... */ }
  getOrder(order.id, user.id);
  // ^ Argument of type 'OrderId' is not assignable to parameter of type 'UserId'. ✓ caught at compile time
  ```

- **Typestate**: encode protocol state in the type (`Connection<Open>` vs
  `Connection<Closed>`, `Handle<Authenticated>` vs `Handle<Anonymous>`) so
  misuse is *unutterable*.
- **`as const`** to preserve literal structure; template-literal types for
  structured strings.
- **Refactoring is a conversation with the compiler.** In an honest type system,
  "fix the red squiggles" is a legitimate, safe refactor strategy — the types
  are a fence around the diff.
- **Tighter types are better prompts** — for human teammates *and* for AI coding
  assistants. A sharp signature narrows the space of plausible-looking nonsense
  anyone (or any model) can emit.

**In mast:** typed IDs (`SpecId`, rule numbers, component/domain IDs) are newtypes
rather than bare strings, so a spec ID can't be passed where a component ID is
expected. The `type-reflexes` spec makes "typed-id" and "single-home" load-bearing
invariants, and `docs/TYPE_SYSTEMS_REFLEXES.md` is the long-form rationale.

---

## 8. Code Smells → Reflexes

A quick-reference table for review. When you see the smell, reach for the reflex.

| Smell | Reflex |
|-------|--------|
| Struct with optional fields + a boolean flag | Discriminated union of real states (§2) |
| `if (x != null && y != null)` repeated across files | Parse once into a refined type at the boundary (§3) |
| `any` in a signature | `unknown` + narrow, or a real generic `<T>` (§4) |
| Sentinel values (`-1`, `""`, magic strings) for "missing" | `Option`/`null`-union/`Result` (§3) |
| Function does I/O but its type says `(x) => y` | Make the effect honest in the type; split pure core from shell (§5) |
| Hand-written converter mapping API → app shape | Single factory on the entity; delete the rest (§1) |
| View imports the HTTP client or a generated type | Route through the service + domain layers (§1) |
| `switch` with no exhaustiveness guard | `default: const _: never = x` (§2) |
| Callback pyramid / `.then().then()` ladder | `await` / the right combinator (§6) |
| Form bails on first invalid field | Applicative validation that accumulates (§6) |
| Two IDs of type `string` that could be swapped | Branded/newtype IDs (§7) |
| Same fact stored in two places | Derive one from the other; one source of truth (§0) |
| Business logic in a component render body | Move to a pure helper or domain method (§1, §5) |
| Defensive "this shouldn't happen" comment | The type should make it impossible; fix the type (§2) |

---

## 9. Conventions & Best Practices

The conventions that are actually enforced in this repo (see [`AGENTS.md`](AGENTS.md)):

- **Shared helpers over ad-hoc reimplementation.** Use `mast-internal-utils::sort`
  (`sorted_keys`, `sorted_keys_by`) and `Vec::sort` rather than ad-hoc orderings.
  Don't reinvent a sort inline in five files.
- **Rich, typed errors.** Every crate-public error is a `thiserror`-derived enum
  (named variants, `#[from]` source) — never bare-string errors. The error type
  is part of the contract (M29).
- **One JSON path.** Every `--format json` branch uses
  `serde_json::json!(...) + serde_json::to_string`; never hand-roll escaping.
- **Single discovery path.** All `.mspec` discovery goes through
  `index::discover()` (honours `.mastignore`). Don't walk the filesystem yourself.
- **No god dependencies.** The workspace shares only `clap`, `toml`, `proptest`,
  `serde`, `serde_json`, `thiserror`. `store/` is zero-dependency **on purpose**
  (`data-plane`). Adding a dep is a decision, not a reflex.
- **No `unsafe`.** Every crate root declares `#![forbid(unsafe_code)]`, and the
  toolchain passes `-Funsafe_code` workspace-wide so a missing attribute still
  fails to compile.
- **Enforce boundaries mechanically.** Convention is a start; the bazel
  `visibility` package_groups fail `bazel build` on a forbidden import edge, and
  `internal/archtest` enforces dependency direction.
- **Tests use real logic with fakes only at external boundaries.** No mocked
  business logic, no seeded internal state. Stage fixtures via
  `mast_lang_testutil::write_file` / `TempProject::new()` — don't hand-roll file
  writes per test. Prefer exact matching over substring matching in assertions.
- **Don't rewrite a finding's `Severity`/`Barrier` downstream of its emitter.**
  `check()` copies severities from `lint()` and the linker without inspection.

---

## 10. Commits & Reviews

- **Conventional Commits.** `feat|fix|docs|style|refactor|perf|test|build|ci|chore|revert`,
  optional `(scope)`, `!` or a `BREAKING CHANGE:` footer for majors. Only `feat`
  and `fix` should cut releases.
- **Squash-only merges** so the PR title is the unit of history and changelog.
- **Atomic commits**, especially for CI/build fixes — minimize fix cycles.
- **Review against the smell table (§8) and the North Stars (§0).** The best
  review comment is "this makes an illegal state representable — can the type
  forbid it?"

---

## Synthesis

Five reflexes, one move:

- **ADTs** shrink the *state* space to the legal states.
- **Parametricity** shrinks the *implementation* space to the lawful functions.
- **Purity** shrinks the *reasoning* space to the expression in front of you.
- **Monads** shrink the *glue-code* space to one combinator per effect.
- **Type-driven design** shrinks the *design* space to what a signature admits.
- **Layer separation** shrinks the *blast radius* of every change to one layer.

Every one is a subtraction. Train yourself to delete possibilities until what's
left is correct by construction. That's the whole point.
