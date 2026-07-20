# Why Learn Type Systems (Even If You'll Never Ship Scala)

> *"The one technical book I would recommend to everyone that has had the greatest impact on me as an engineer is Functional Programming in Scala. You're probably never going to use Scala day-to-day, but the way it teaches you to think about [code]..."*
> — Boris Cherny, creator of Claude Code, author of *Programming TypeScript*

Boris Cherny — the engineer behind Claude Code and the author of *Programming TypeScript* — keeps pointing people at the Chiusano/Bjarnason "Red Book," *Functional Programming in Scala*. The twist is that he doesn't recommend it so you can write Scala. He recommends it because the type-system-shaped way of thinking it drills into you survives the jump to every other language you will ever be paid to write.

This document is the curated output of five parallel research passes, each digging into a distinct dimension of why that claim holds. The dimensions are:

1. **Algebraic Data Types** — making illegal states unrepresentable
2. **Parametric Polymorphism** — signatures that almost write themselves
3. **Purity and Referential Transparency** — the foundation of local reasoning
4. **Functors, Monads, and Effects** — the shape of effectful code
5. **Type-Driven Design** — the compiler as collaborator

---

## 1. Algebraic Data Types: Making Illegal States Unrepresentable

The Red Book's Chapter 3, "Functional data structures," is where most readers first meet an algebraic data type as something other than a curiosity. Chiusano and Bjarnason build `List` from scratch as a `sealed trait` with two case classes — `Nil` and `Cons(head, tail)` — and then implement every familiar operation (`foldRight`, `map`, `filter`, `flatMap`) by pattern matching on those two shapes. The exercises are relentless: you write `tail`, `setHead`, `drop`, `dropWhile`, `init`, each one a three-line match that the compiler checks for exhaustiveness. By the end of the chapter you've done the same for `Tree`. You stop thinking of a list as "a thing with a `.length` and a pointer" and start thinking of it as a *sum of shapes*, each shape a *product of fields*. That is the entire content of "algebraic" here: sums (this **or** that) times products (this **and** that).

Chapter 4, "Handling errors without exceptions," takes the same hammer to the `null`/throw problem. `Option[A]` is `Some(a) | None`; `Either[E, A]` is `Left(e) | Right(a)`. The chapter walks you through writing `map`, `flatMap`, `orElse`, `getOrElse`, `sequence`, and `traverse` — and the exercises force you to notice that a function returning `Option[Int]` is *structurally* incapable of pretending a missing value is present. There is no sentinel. There is no `-1`. The type is the proof.

This is the part that transfers. Once you've internalized "a value is one of a closed set of shapes, and the compiler will yell if I forget a shape," you see it everywhere: Rust's `enum` with variants, Swift's `enum` with associated values, Kotlin's `sealed interface`, Haskell and OCaml's tagged unions, and — most relevantly for a working TypeScript engineer — discriminated unions built from `type` aliases and a literal `kind` field. Boris Cherny's *Programming TypeScript* spends real estate on exactly this: the chapter on advanced types walks through discriminated unions, exhaustiveness checking via `never`, and the pattern of modelling state as a union rather than a bag of optional fields. The Red Book is where the *instinct* comes from; TypeScript is where you cash it in.

The daily payoff is Yaron Minsky's slogan from the Jane Street "Effective ML" talks and the "Designing with types" series: **make illegal states unrepresentable**. The canonical example is a remote request. The "three nullable fields" version looks like this:

```ts
// Before: 2^3 = 8 possible states, only 3 are legal
type UserCard = {
  isLoading: boolean;
  data?: User;
  error?: Error;
};

function render(c: UserCard) {
  if (c.isLoading) return <Spinner />;
  if (c.error)    return <Err msg={c.error.message} />;
  if (c.data)     return <Profile user={c.data} />;
  return <Empty />; // what even is this branch?
}
```

What does `{ isLoading: true, data: someUser, error: someError }` mean? The type says it's fine. The product has eight inhabitants; only three are sensible. Every consumer writes defensive `if (x != null && y != null)` chains to paper over the other five.

The ADT version collapses the space to exactly the legal states:

```ts
type UserCard =
  | { kind: "loading" }
  | { kind: "success"; user: User }
  | { kind: "error"; error: Error };

function render(c: UserCard) {
  switch (c.kind) {
    case "loading": return <Spinner />;
    case "success": return <Profile user={c.user} />;
    case "error":   return <Err msg={c.error.message} />;
    default: { const _: never = c; return _; } // exhaustiveness
  }
}
```

`c.user` is only reachable when `c.kind === "success"`, and TypeScript's narrowing enforces it. Add a fourth case — `"stale"` — and every `switch` in the codebase fails to compile until it's handled. Whole bug classes (showing a spinner over stale data, rendering a profile while an error toast is up) simply cannot be written.

The final mental shift is Alexis King's "Parse, don't validate." Validation checks a predicate and throws the evidence away: you re-check `user != null` at every call site. Parsing checks once and returns a *refined* type — `NonEmptyList<User>`, `Email`, `PositiveInt` — that structurally cannot be the bad case. The Red Book trains this reflex without ever naming it: every `Option` you return is a parse result, every `Either[ParseError, Config]` pushes the proof to the boundary and lets the rest of the program assume success.

**Takeaways**

- Chapters 3 and 4 of the Red Book teach ADTs and pattern matching by making you rebuild `List`, `Option`, and `Either` from `sealed trait` + case classes — the muscle memory survives the language.
- The same shape reappears as TS discriminated unions, Rust/Swift enums, Kotlin sealed interfaces; one mental model, five syntaxes.
- Replace "a struct with optional fields and a boolean flag" with "a union of the states that actually exist" — illegal states become unrepresentable, and exhaustiveness checks turn missed cases into compile errors.
- Follow Alexis King: parse at the boundary into a refined type, then carry that type — don't re-validate in every function.
- The daily win in non-Scala code is deletions: nullable chains, defensive branches, and "this shouldn't happen" comments disappear because the type system has already ruled them out.

---

## 2. Parametric Polymorphism: Signatures That Almost Write Themselves

Open the Red Book to Chapter 3 and the first thing Chiusano and Bjarnason make you do is rebuild `List` from scratch as `sealed trait List[+A]`, then fill in `tail`, `setHead`, `drop`, `dropWhile`, `init`, `foldRight`, `foldLeft`, `map`, `filter`, `flatMap`, and `zipWith`. None of these functions are allowed to know what `A` is. The exercises are deceptively small, but the discipline is enormous: you cannot pattern-match on the element, you cannot compare it, you cannot print it, you cannot default-construct it. The only things available are the values the caller hands you and the list structure itself. By the end of the chapter, the shape of the type has done most of the work of writing the function.

Chapter 5 sharpens this further with lazy `Stream[A]` and the observation that `map`, `filter`, and `take` on a stream are all just rearrangements of values that were already there. Chapter 7's `Par[A]` and Chapter 9's `Parser[A]` then take the same idea up a level: you build `map`, `map2`, `product`, and `flatMap` for a completely abstract `A`, and discover that entire libraries — parallelism, parsing, later effects — are the *same* eight combinators over different carriers. The punchline is the exercises where the signature is the whole problem. Write `identity[A]: A => A`. Write `compose[A, B, C]: (B => C) => (A => B) => (A => C)`. Write `flip[A, B, C]: (A => B => C) => (B => A => C)`. There is exactly one total implementation of each, and once you see it you cannot un-see it: the type *was* the program.

This is **parametricity**, and Philip Wadler's 1989 paper "Theorems for Free!" is the reason it is not folklore. Wadler's result, building on Reynolds' abstraction theorem, says that a function with a sufficiently polymorphic type satisfies a theorem derivable mechanically from the type alone. The canonical example is `forall A. List[A] => List[A]`: any such total function must commute with `map`, i.e. `f(xs.map(g)) == f(xs).map(g)` for every `g`. The consequence is that such an `f` can only permute, drop, or duplicate positions — `reverse`, `tail`, `take(3)`, `identity`. It cannot look at the elements, because it has no operation that takes an `A` and returns anything but another `A` it already had. The space of possible implementations collapses from "anything" to "a permutation on indices." A signature in this style is not documentation of the function; it is a near-specification *of* the function.

The transfer to everyday languages is where the Red Book quietly pays rent for the rest of your career. Java's `<T>`, Kotlin's `<T>`, C#'s `<T>`, TypeScript's `<T>`, Rust's `<T>` with trait bounds, Go 1.18+'s `[T any]`, Python's `TypeVar("T")` — all of them support the same reasoning. If `T` appears in the signature but not in any concrete operation, the function cannot fabricate, inspect, compare, or serialize a `T`. Boris Cherny's *Programming TypeScript* hammers this in its generics chapter: prefer `unknown` over `any`, let inference flow through `<T>` instead of collapsing it to `object`, and read a signature by asking "what *couldn't* this do?" Runar Bjarnason's talk "Constraints Liberate, Liberties Constrain" is the same sermon from the Scala side: the fewer capabilities a type parameter has, the more the compiler — and the reader — knows for certain.

Consider a trivial TypeScript sketch:

```ts
// Stringly-typed: nothing stops the body from inventing data.
function firstOrDefault(xs: any[], fallback: any): any {
  return xs.length > 0 ? xs[0] : fallback;
}

// Parametric: the signature forbids fabrication.
function firstOrDefault<T>(xs: readonly T[], fallback: T): T {
  return xs.length > 0 ? xs[0] : fallback;
}
```

The generic version cannot return `"oops"`, `null`, or a `User` constructed from thin air. The only `T` values in scope are `xs[0]` and `fallback`. A reviewer doesn't need to read the body — the type already ruled out the bug. That is the Red Book's quiet gift: you start trusting signatures the way you used to trust tests.

**Takeaways**

- Parametricity turns a polymorphic signature into a near-specification: fewer capabilities on `T` means fewer possible implementations, often exactly one.
- Wadler's "Theorems for Free!" formalizes this — `forall A. List[A] => List[A]` provably commutes with `map`, so it can only rearrange positions.
- The reasoning is language-agnostic: Java, Kotlin, C#, TypeScript, Rust, Go, and Python generics all obey the same negative-space discipline.
- Design payoff: write one small generic helper instead of five concrete ones, prefer `unknown` to `any`, and read signatures by asking what they *cannot* do.
- Variance (covariance/contravariance) falls out of the same lens, which is why parametricity-trained engineers design safer collection and callback APIs without thinking about it.

---

## 3. Purity and Referential Transparency: The Foundation of Local Reasoning

Chapter 1 of *Functional Programming in Scala* opens not with syntax, monoids, or monads, but with a single definition that quietly reorganizes how you think about every program you will ever write. A function is *pure*, they say, if it has no observable effect other than returning a value, and an expression `e` is *referentially transparent* if replacing every occurrence of `e` with its evaluated result leaves the program's meaning unchanged. From that one idea falls the **substitution model**: you can understand a program by mechanically substituting arguments into bodies, the way you evaluated algebraic expressions in grade school. You do not need a mental picture of a running machine, a heap, a stack, or a database connection. You need only the expression in front of you.

The book then spends thirteen chapters making this discipline real. By the time you reach Chapter 13, "External effects and I/O," you learn that I/O is not an exception to the rule — it is a *value* (an `IO[A]` program description) that an outer interpreter later runs. Chapter 14, "Local effects and mutable state," goes further: even mutation can be encapsulated in the `ST` monad so that, *from the outside*, a function using an in-place array sort is still referentially transparent. The lesson is not that mutation is forbidden; it is that **effects must appear in the type**, or the substitution model breaks.

This is where purity fuses with type-driven design. A signature like `Int => Int` is a contract only if the function actually honors it. A function claiming `Int => Int` that secretly writes to a database, reads the system clock, throws, or returns `null` has lied, and no type system — however fancy — can protect its caller. The Red Book's relentless insistence on honest signatures (`Option[A]` instead of nullable returns, `Either[E, A]` instead of thrown exceptions, `IO[A]` instead of hidden I/O, `State[S, A]` instead of ambient mutation) is what makes types load-bearing rather than decorative. Scott Wlaschin's *Domain Modeling Made Functional* repackages the same lesson for F# working programmers.

Crucially, none of this is Scala-specific. John Hughes' 1989 "Why Functional Programming Matters" already argued that purity's real dividend is **compositionality**: pure pieces glue together predictably, impure ones don't. Once you internalize that, you start seeing the Red Book's discipline everywhere. React's rules of hooks and its insistence that render be a pure function of props and state. Redux reducers: `(State, Action) => State`, no I/O allowed. Elm's `update` function, which literally cannot perform a side effect — it returns a `Cmd` description instead. Rust's `&mut` discipline, which is referential transparency enforced by the borrow checker. Gary Bernhardt's "Functional Core, Imperative Shell" (the *Boundaries* talk) is the same architecture pattern named for working programmers: push decisions into a pure core that is trivial to test, and keep a thin imperative shell for I/O. CQRS and command/query separation are the database-shaped version of the same split.

In Python or Go, where no compiler is pushing you, the import is conscious but identical: write pure helpers, isolate effects at the edges. Here is the canonical refactor the Red Book trains into your fingers:

```python
# Before: one function, four hidden effects, untestable without mocks.
def charge_overdue_users(db, email, now):
    for user in db.query("SELECT * FROM users"):
        if user.balance < 0 and (now - user.last_charged).days > 30:
            db.execute("UPDATE users SET balance=0 WHERE id=?", user.id)
            email.send(user.addr, "You were charged.")
```

```python
# After: pure core, imperative shell. The types are now honest.
def overdue(users: list[User], now: datetime) -> list[Charge]:
    return [Charge(u.id, u.addr) for u in users
            if u.balance < 0 and (now - u.last_charged).days > 30]

def apply_charges(db, email, charges: list[Charge]) -> None:
    for c in charges:
        db.execute("UPDATE users SET balance=0 WHERE id=?", c.id)
        email.send(c.addr, "You were charged.")
```

`overdue` is a total function from data to data. You can test it with a table of examples or a property-based generator — no mocks, no fixtures, no clock. You can cache it, parallelize it across shards, call it from a dry-run endpoint, replay it against last week's snapshot. Most importantly, you can *read* it and know what it does, without tracing the call graph. That is local reasoning, and it is what Cherny means when he says the Red Book rewires how you think.

**Takeaways**

- Referential transparency isn't a Scala feature; it's a reasoning discipline. If `f(x)` can be replaced by its result without changing meaning, you can understand `f` in isolation.
- Honest type signatures are the enforcement mechanism. `Option`, `Either`, `IO`, `Result` exist so that effects appear in the type instead of ambushing the caller.
- The pattern travels: React render, Redux reducers, Elm `update`, Rust `&mut`, Bernhardt's "Functional Core, Imperative Shell," and CQRS are all the same idea in different clothing.
- The payoff is practical — trivial testability without mocks, safe caching and parallelism, and above all the ability to read a function and know what it does.
- Hughes' "Why Functional Programming Matters" is the historical root; the Red Book is the hands-on gym where the reflex gets built.

---

## 4. Functors, Monads, and the Shape of Effectful Code

Part 3 of the Red Book — "Common structures in functional design" — is the part that tends to permanently alter how engineers read code. Chapter 10 derives `Monoid` (anything with an associative `combine` and an identity: strings, lists, sums, products, merged maps). Chapter 11 derives `Monad`. Chapter 12 derives `Applicative` and `Traversable`. What makes the presentation so unusually effective is that Chiusano and Bjarnason refuse to open with the category-theory definition. Instead, each chapter starts with a pile of concrete types the reader has already built in earlier parts of the book — `List`, `Option`, `Either`, `Par` (their parallelism library from Ch. 7), `Gen` (the property-based testing library from Ch. 8), and the parser combinators from Ch. 9 — and asks: *what's the same about all of these?* The abstraction is discovered by factoring out duplication, not imposed from above. By the time the word "monad" appears, you have essentially already written one four times; the name is just bookkeeping.

The single most transferable idea from this tour is embarrassingly small: **a monad is a type that supports `flatMap` — "do this effectful thing, and then do something that depends on the result."** That's it. Once the shape is in your head, you start seeing it everywhere, and previously unrelated language features collapse into a single pattern:

- JavaScript `Promise.prototype.then` is `flatMap` for the async/Future monad.
- `async`/`await` in JS, Rust, Python, C#, Swift is do-notation for that same monad — syntactic sugar over chained `flatMap`s.
- Rust's `?` operator and `Result::and_then` / `Option::and_then` are `flatMap` for the error and nullable monads.
- Swift's `Optional.flatMap`, Kotlin's `?.let`, and C#'s null-conditional `?.` are all the Maybe monad's bind.
- C# LINQ's `SelectMany` (and the `from x in … from y in …` query syntax) is literally Haskell's `>>=` with a different paint job — the LINQ designers, Erik Meijer among them, said so explicitly.
- Haskell's `IO`, Scala's `cats.effect.IO`, and `ZIO` are the same pattern applied to side effects.

Wadler's *Monads for functional programming* (1992) is the paper that first made this concrete for working programmers, building on Moggi's categorical semantics; Beckman's "Don't fear the monad" talk is the thirty-minute version; Scott Wlaschin's "Railway Oriented Programming" is the same idea re-skinned for F# and C# shops.

The Red Book is also unusual in hammering on the distinction between **Applicative** and **Monad**, which has direct design consequences. A monad sequences *dependent* steps: step `n+1`'s type depends on step `n`'s *value*, so on the first failure you must short-circuit. An applicative combines *independent* effects: all the sub-computations are known up front, so failures can be *accumulated*. This is exactly the difference between `Either` and `Validated`, and it shows up every time you write a form validator (you want all the bad fields highlighted, not just the first one), a parallel API fan-out (`Promise.all` is applicative; a chain of `await`s is monadic), or a parser that reports every syntax error instead of bailing on the first one.

Here is the archetypal example. Imperatively, with nullable intermediates:

```js
// Nested, defensive, hard to refactor
function totalForUser(id, cb) {
  getUser(id, (err, user) => {
    if (err) return cb(err);
    if (!user) return cb(null, 0);
    getOrders(user.id, (err, orders) => {
      if (err) return cb(err);
      if (!orders) return cb(null, 0);
      sumTotals(orders, (err, total) => {
        if (err) return cb(err);
        cb(null, total);
      });
    });
  });
}
```

The same pipeline, once you see the monadic shape, is three lines in any language with `flatMap`/`?`/`await`:

```rust
// Rust: ? is flatMap for Result
fn total_for_user(id: UserId) -> Result<Money, Error> {
    let user   = get_user(id)?;
    let orders = get_orders(user.id)?;
    sum_totals(&orders)
}
```

```ts
// TS: await is do-notation for Promise
async function totalForUser(id: string): Promise<Money> {
  const user   = await getUser(id);
  const orders = await getOrders(user.id);
  return sumTotals(orders);
}
```

Same three steps, same dependency structure, same monad — just different syntax for the same bind. The error-propagation scaffolding evaporates because the abstraction absorbed it.

This is why the Red Book is transferable even in aggressively "unfunctional" codebases. You rarely need to *write* a `Monad[F]` instance in day-to-day TypeScript or Go. What you need is the pattern-recognition: when you see a ladder of `.then(...).then(...)`, a pyramid of `if (x != null) { if (y != null) { ... } }`, or the forty-seventh `if err != nil { return nil, err }`, you recognize the shape and reach for the right combinator.

**Takeaways**

- Monads aren't exotic: they're the `flatMap` / `andThen` / "do X, then something depending on X's result" pattern, and you've been using them under the names `.then`, `?`, `await`, `SelectMany`, and `?.let` for years.
- Applicative ≠ Monad in practice: use applicatives when effects are independent and you want to *accumulate* failures (form validation, `Promise.all`); use monads when each step depends on the previous one and short-circuiting is correct.
- The Red Book teaches the abstractions by *deriving* them from `List`/`Option`/`Either`/`Par`/`Parser`, so you meet them as refactorings of code you already wrote — not as category-theory edicts.
- Pattern-recognition is the portable skill: nested null checks, callback pyramids, and repetitive `if err != nil` are all the same shape, and naming that shape unlocks the right combinator in whatever language you're paid to write.
- Further reading: Wadler's *Monads for functional programming*, Moggi's *Notions of computation and monads*, Beckman's "Don't fear the monad", Wlaschin's "Railway Oriented Programming."

---

## 5. Type-Driven Design: The Compiler as Collaborator

Open the Red Book to any chapter and notice what comes first. Not a problem statement, not a use case, not an example — a **type signature**. Chapter 2 hands you `def isSorted[A](as: Array[A], ordered: (A, A) => Boolean): Boolean` and asks you to write the body. Chapter 3 builds `List[A]` as an algebraic data type and then defines every operation (`foldRight`, `map`, `flatMap`) as a transformation between shapes you can read off the signature. By Chapter 7 (parallelism) and Chapter 9 (parser combinators), the pedagogy is fully inverted from how most engineers work: Chiusano and Bjarnason spend the bulk of each chapter *designing the API types* — what is a `Par[A]`? what is a `Parser[A]`? — and only once those types feel right do they implement the runtime. The implementation is almost a footnote. The interesting engineering happened in the signatures.

This is the transferable skill, and it survives the jump out of Scala intact. Before writing any body, interrogate the signature: what goes in, what comes out, what effects are permitted, what invariants travel with each value? Once the signature is precise, the space of lawful implementations collapses dramatically. Parametricity — the subject of Wadler's "Theorems for Free!" — is the formal statement of this intuition. Yaron Minsky's "Effective ML" talks hammer the same point from the OCaml side under the slogan "make illegal states unrepresentable."

The deeper idea sitting underneath this pedagogy is the **Curry–Howard correspondence**: types are propositions, programs are proofs. `A -> B` is the proposition "given an A, I can produce a B"; a total function of that type is a constructive proof. You don't need Idris or Agda to cash in on this. Even a mainstream type system lets you encode enough structure that *the program compiles* becomes a weak-but-real proof that the contract holds. Brady's *Type-Driven Development with Idris* is the canonical treatment — "type, define, refine" — but the habit is the thing, and the habit starts in Scala.

Where this pays rent in day jobs:

- **TypeScript.** Boris Cherny's *Programming TypeScript* is explicit about pushing invariants into the type system: branded/nominal types for identifiers, `as const` to preserve literal structure, template literal types, and exhaustively-checked discriminated unions. "Does it compile?" becomes a load-bearing question, not a ceremony.
- **Rust.** The typestate pattern encodes protocol state in the type of the value itself (`Connection<Open>` vs. `Connection<Closed>`) so misuse is a type error. Newtype wrappers prevent mixing up a `Meters` with a `Feet`. Lifetimes are compile-time proofs about aliasing.
- **Refactoring.** In an honest type system, rename/move/extract is a conversation with the compiler. "Fix the red squiggles" is a legitimate, safe refactoring strategy — the types are a fence around the diff.
- **AI-assisted coding.** This one is close to home given Boris built Claude Code: a precise type signature is the highest-leverage prompt you can hand a code-generation model. A tighter signature narrows the space of "plausible-looking nonsense" the model can emit and closes the iterate-compile-fix loop faster. Types are the prompt that keeps working after the conversation ends.

A small TypeScript sketch makes the shift concrete. The untyped version compiles and ships a bug:

```ts
function getOrder(userId: string, orderId: string) { /* ... */ }

// Somewhere far away:
getOrder(order.id, user.id); // swapped — runtime 404, if you're lucky
```

Brand the identifiers and the same mistake becomes a compile error:

```ts
type Brand<T, B> = T & { readonly __brand: B };
type UserId  = Brand<string, "UserId">;
type OrderId = Brand<string, "OrderId">;

const asUserId  = (s: string): UserId  => s as UserId;
const asOrderId = (s: string): OrderId => s as OrderId;

function getOrder(userId: UserId, orderId: OrderId) { /* ... */ }

getOrder(order.id, user.id);
// ^ Argument of type 'OrderId' is not assignable to parameter of type 'UserId'.
```

The same instinct in Rust is a `struct UserId(String);` newtype, or a phantom-typed `Handle<Authenticated>` vs. `Handle<Anonymous>` that makes "call this endpoint before logging in" literally unutterable. In every case the move is the Red Book's move: stop asking "what should this function do?" and start asking "what is the sharpest type I can give it?" The body tends to write itself, and the compiler becomes a collaborator instead of a customs officer.

**Takeaways**

- Design at the signature first; the Red Book's chapter-by-chapter method (types, then laws, then implementation) is a general engineering discipline, not a Scala tic.
- Parametricity and Curry–Howard make "it type-checks" a real — if partial — proof of correctness; lean on it.
- Branded types, discriminated unions, newtypes, typestate, and phantom types are the everyday on-ramps in TypeScript and Rust.
- Tighter types are better prompts: they constrain both human teammates and LLMs, and they make refactors a compiler-guided conversation.
- Reach for Brady's *Type-Driven Development with Idris* when you want to see the idea in its purest form, but practice it in whatever typed language you already ship.

---

## Synthesis: What Actually Transfers

Five dimensions, one reflex. Across all of them the Red Book is teaching the same move dressed in different clothes:

> **Push structure into the type, so you and the compiler can both reason about less.**

- **ADTs** shrink the state space to just the legal states.
- **Parametricity** shrinks the implementation space to just the lawful functions.
- **Purity** shrinks the reasoning space to just the expression in front of you.
- **Monads** shrink the glue-code space to a single combinator per effect.
- **Type-driven design** shrinks the design space to what a signature will admit.

Every one of these is a *subtraction*. The book trains you to delete possibilities — in your data model, in your function bodies, in your call graph, in your error handling, in your designs — until what's left is correct by construction. That is the skill Boris Cherny is pointing at. It's why he'd recommend the book to a TypeScript engineer, a Python backend dev, or a Rust systems programmer with equal force. The Scala is incidental. The subtraction is the whole point.

And the Claude Code twist is worth making explicit: the same subtraction that helps a human reason about code also helps an LLM write it. A sharp signature is a narrow prompt. A discriminated union is a closed choice. A pure core is a testable target. The Red Book's disciplines happen to be exactly the ones that make an AI coding partner most effective — which is, perhaps, not a coincidence when the person most famously building that partner keeps recommending the book.

---

## Sources

**Primary:**
- [Boris Cherny interview — Pragmatic Engineer: Building Claude Code](https://newsletter.pragmaticengineer.com/p/building-claude-code-with-boris-cherny)
- [Boris Cherny — Developing.dev career interview](https://www.developing.dev/p/boris-cherny-creator-of-claude-code)
- [Boris Cherny — Lenny's Newsletter: Head of Claude Code](https://www.lennysnewsletter.com/p/head-of-claude-code-what-happens)
- [Ryan Peterman on X — the quote about Functional Programming in Scala](https://x.com/ryanlpeterman/status/2044408902763114650)
- [Chiusano & Bjarnason — *Functional Programming in Scala* (Manning)](https://www.manning.com/books/functional-programming-in-scala)

**Supporting references cited in the essay:**
- Philip Wadler, *Theorems for Free!* (1989)
- Philip Wadler, *Monads for functional programming* (1992)
- Eugenio Moggi, *Notions of computation and monads* (1991)
- John Hughes, *Why Functional Programming Matters* (1989)
- Alexis King, *Parse, Don't Validate* (2019)
- Yaron Minsky, *Effective ML* / *Designing with Types* (Jane Street)
- Edwin Brady, *Type-Driven Development with Idris* (Manning)
- Scott Wlaschin, *Domain Modeling Made Functional*; *Railway Oriented Programming*
- Gary Bernhardt, *Boundaries* — Functional Core, Imperative Shell
- Runar Bjarnason, *Constraints Liberate, Liberties Constrain*
- Brian Beckman, *Don't Fear the Monad*
- Boris Cherny, *Programming TypeScript* (O'Reilly)
