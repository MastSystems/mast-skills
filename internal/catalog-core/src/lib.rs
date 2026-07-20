#![forbid(unsafe_code)]

//! Typed read-shape catalog primitive for `mast-spec`.
//!
//! Per `specs/data-plane.mspec` v3 R21, every typed read in the system is a
//! `CatalogEntry` implementation that carries both a Rust-typed face (consumed
//! in-process by `mast-cli`) and a GraphQL-typed face (consumed over HTTP by
//! the web frontend via `mast-schema`). The compiler enforces parity: missing
//! either side fails the build.
//!
//! This crate intentionally holds zero third-party dependencies. The
//! `GqlOutput` associated type carries no GraphQL-specific bound here so the
//! zero-deps posture is preserved; the `async_graphql::OutputType` constraint
//! is enforced at the `mast-schema` consumer site via the `SchemaField`
//! marker derive in `mast-internal-catalog-macros`.
//!
//! The `Corpus` type is left abstract here as an associated type (`type
//! Corpus: ?Sized`) so this crate does not need to import `mast-store` (which
//! would introduce a circular dependency: `mast-store` implements
//! `CatalogEntry` and would itself depend on this crate). Impl sites bind
//! `type Corpus = mast_store::Corpus;` concretely.

/// Typed read-shape primitive.
///
/// Each implementation describes a single typed read over a corpus. The same
/// struct is consumed by two call paths:
///
/// * In-process by `mast-cli`, which constructs `Args` from clap-parsed flags
///   and invokes `<E as CatalogEntry>::read` (or the [`run`] helper for
///   root-level entries) directly.
/// * Over HTTP by `mast-schema`, which derives an `#[async_graphql::Object]`
///   field from the same impl via the `register_catalog_entries!` macro
///   emitted at the schema crate root.
///
/// Catalog entry `read` bodies MUST delegate to one or more named facet
/// methods on `Corpus` (or to a projection function that itself delegates to
/// facet methods) per `invariant.facet_methods_back_catalog_entries` in
/// `data-plane` v3. Touching adjacency tables, prebuilt indexes, or raw
/// collections on `Corpus` directly is forbidden.
pub trait CatalogEntry {
    /// Parent object type. Use `()` for root-level (`Query`-bound) entries;
    /// use `SpecData`, `ComponentData`, etc. for entries bound to a parent
    /// GraphQL object type (e.g., `Spec.attachedComponents`).
    type Parent: 'static;

    /// Single owned argument struct, shared between the CLI and GraphQL
    /// deserialization paths. The CLI builds an instance from clap-parsed
    /// flags; the GraphQL layer builds an instance from the `InputObject`
    /// derive. Both paths produce a `Self::Args` directly — no `RustArgs`
    /// vs `GqlArgs` split per `data-plane` v3 `catalog_args_single_owned`.
    type Args;

    /// Rust-typed read result. Consumed in-process by the CLI without any
    /// serialization round-trip.
    type Output: Into<Self::GqlOutput>;

    /// GraphQL-typed projection of `Output`. In the common case
    /// `Output = GqlOutput` and the conversion is the identity `From<T> for T`
    /// blanket impl. The GraphQL output bound (`async_graphql::OutputType`) is
    /// applied at the `mast-schema` consumer site, not here, to preserve this
    /// crate's zero-third-party-dep posture.
    type GqlOutput;

    /// Corpus type the read runs against. Left abstract here so this crate
    /// does not need to import `mast-store`; impl sites bind it concretely
    /// (e.g., `type Corpus = mast_store::Corpus;`).
    type Corpus: ?Sized;

    /// Pure compute over `&Corpus`. No I/O; no `await`; no panics under
    /// normal inputs. The `parent` parameter is `&()` for root entries and
    /// `&Parent` for object-bound entries (e.g., the `SpecData` of the spec
    /// whose `attachedComponents` field is being resolved).
    fn read(corpus: &Self::Corpus, parent: &Self::Parent, args: &Self::Args) -> Self::Output;
}

/// Marker trait emitted by the `#[derive(SchemaField)]` proc macro in
/// `mast-internal-catalog-macros`. Its sole purpose is the trait bound
/// `Self: CatalogEntry` — implementing `SchemaField` is meaningful only if
/// `CatalogEntry` is also implemented, which makes the derive a
/// compile-time parity check.
///
/// Per `projection-schema` v4 `invariant.parity_compile_enforced`, every
/// schema field on every object type in `mast-schema` is generated from a
/// `CatalogEntry` impl that also carries `SchemaField`. The
/// `register_catalog_entries!` macro at the schema crate root (landing in a
/// later phase) requires every registered entry implement `SchemaField`;
/// missing the derive → compile error.
///
/// Hand-written `impl SchemaField for X {}` is permitted but discouraged —
/// the derive is the canonical entry point so the trait-bound enforcement
/// is uniform.
pub trait SchemaField: CatalogEntry {}

/// Ergonomic in-process invocation of a root-level catalog entry. Equivalent
/// to `<E as CatalogEntry>::read(corpus, &(), args)`; the indirection saves
/// the CLI subcommand body from the fully-qualified syntax and the `&()`
/// boilerplate.
pub fn run<E>(corpus: &E::Corpus, args: &E::Args) -> E::Output
where
    E: CatalogEntry<Parent = ()>,
{
    E::read(corpus, &(), args)
}
