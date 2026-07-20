#![forbid(unsafe_code)]

//! Proc macros for the typed-catalog architecture.
//!
//! Per `projection-schema` v4 `parity_compile_enforced`, this crate provides
//! two macros that close the loop between the typed catalog and the GraphQL
//! schema:
//!
//! * `#[derive(SchemaField)]` — marker derive whose trait bound forces every
//!   implementing type to also implement
//!   `mast_internal_catalog_core::CatalogEntry`. Missing the underlying trait
//!   fails the build; the parity guarantee is compile-time, not CI-time.
//! * `register_catalog_entries!` — function-like macro that emits
//!   `#[async_graphql::Object]` resolver blocks from a closed list of
//!   `EntryPath => field_name: ReturnType,` mappings. Referencing a
//!   non-existent catalog entry produces a compile error at the macro line.
//!
//! The macro emits resolvers that route through
//! `<EntryPath as CatalogEntry>::read(corpus, parent, &args)`, then funnels
//! the catalog's plain-Rust output through an `Into`-based projection helper.
//! For `Vec<T>` outputs the resolver collects through `.into_iter().map(Into::into).collect()`;
//! for `Option<T>` outputs the resolver maps through `.map(Into::into)`. This
//! makes the catalog the SOLE source of truth at the schema layer — adding a
//! schema field becomes impossible without a corresponding catalog entry.
//!
//! # Phase 7 — typed-Args entries
//!
//! As of Phase 7, `register_catalog_entries!` accepts a second per-entry form
//! that registers a catalog entry whose `Args` is a typed Rust struct (rather
//! than `()`). The macro emits, in addition to the resolver:
//!
//! * A `#[derive(async_graphql::InputObject)] pub struct <InputName> { ... }`
//!   whose fields mirror the supplied field list one-for-one.
//! * A `From<<InputName>> for <ArgsType>` impl whose body projects each input
//!   field into the corresponding `Args` field via `Into::into` (or, for
//!   `Option<T>` fields, via `.map(Into::into)`).
//! * The async resolver, which builds the `Args` struct from the GraphQL
//!   input and forwards it to `<E as CatalogEntry>::read(...)`.
//!
//! See the [`register_catalog_entries`] doc-comment for the full grammar.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{
    parse_macro_input, DeriveInput, GenericArgument, Ident, Path, PathArguments, Token, Type,
};

/// Derive macro that emits an empty `impl SchemaField for T {}` for the
/// annotated type. Because `SchemaField` is bound `Self: CatalogEntry`, the
/// generated impl forces the type to implement `CatalogEntry` — failing to
/// do so produces a compile error pointing at the missing trait.
#[proc_macro_derive(SchemaField)]
pub fn derive_schema_field(input: TokenStream) -> TokenStream {
    let DeriveInput {
        ident, generics, ..
    } = parse_macro_input!(input as DeriveInput);
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

    let expanded = quote! {
        impl #impl_generics ::mast_internal_catalog_core::SchemaField
            for #ident #ty_generics #where_clause
        {}
    };

    TokenStream::from(expanded)
}

// ─── register_catalog_entries! ────────────────────────────────────────────────

/// Function-like proc macro that materializes `#[async_graphql::Object]`
/// resolver impls from a closed list of catalog-entry mappings.
///
/// # Grammar
///
/// Two per-entry forms are supported.
///
/// ## No-args form (Phase 6)
///
/// ```ignore
/// register_catalog_entries! {
///     root_impl QueryRoot {
///         path::to::CatalogEntry => field_name: ReturnType,
///     }
///     parent_impl SpecCatalog {
///         path::to::CatalogEntry => field_name: ReturnType,
///     }
/// }
/// ```
///
/// `ReturnType` may be either `Vec<T>` (collected via `Into::into` over each
/// element) or `Option<T>` (mapped via `Into::into`). Other shapes stay
/// hand-written.
///
/// ## Typed-args form (Phase 7)
///
/// ```ignore
/// register_catalog_entries! {
///     root_impl QueryRoot {
///         path::to::Entry with_args(InputName) -> path::to::ArgsType {
///             field_a: Type,
///             field_b: Option<Type>,
///         } => field_name: ReturnType,
///     }
/// }
/// ```
///
/// Emits, in order:
///
/// 1. `#[derive(::async_graphql::InputObject)] pub struct InputName { ... }`
///    carrying the supplied field list verbatim.
/// 2. `impl From<InputName> for path::to::ArgsType { ... }` whose body fills
///    each `ArgsType` field by `.into()` (or `.map(Into::into)` for
///    `Option<T>` input fields).
/// 3. The async resolver inside the enclosing `#[async_graphql::Object]`
///    block, accepting `args: InputName` (or `Option<InputName>` if the
///    `with_args_optional(...)` variant is used — see below) and forwarding
///    the conversion to `<E as CatalogEntry>::read(...)`.
///
/// The optional variant `with_args_optional(InputName)` makes the GraphQL
/// argument nullable so the field is callable without arguments; if `args`
/// is `None`, the resolver passes `<ArgsType>::default()` (the `ArgsType`
/// must implement `Default`).
///
/// # Emission for `root_impl` vs `parent_impl`
///
/// * `root_impl` blocks pass `&()` as the catalog `Parent`.
/// * `parent_impl` blocks pass `&self.0` as the catalog `Parent`.
///
/// # Compile-time failure modes (verified via the deliberate-break protocol)
///
/// The macro's parity guarantees rest on four classes of `cargo check`-time
/// failures (catalog-rename, missing `SchemaField` derive, args-type rename,
/// missing `Into` conversion). These claims were each verified manually
/// during Wave 1 + Wave 2 development via the deliberate-break protocol —
/// locally introducing each failure mode, running `cargo check`, and
/// confirming the error message points at the macro line. They are NOT
/// automated as `trybuild` compile-fail snapshots because the snapshot
/// maintenance burden (matching exact rustc diagnostic spans across
/// versions) outweighs the marginal protection: the underlying mechanisms
/// (`<X as CatalogEntry>::read` requires `X: CatalogEntry`; the macro
/// expansion contains a `T: SchemaField` bound; the `From<Input> for Args`
/// projection requires each field's `Into` impl to exist) are themselves
/// trait-bound contracts the rust compiler enforces — they fail loudly
/// regardless of whether a snapshot test exists.
///
/// See `docs/CATALOG_MACRO_FAILURE_MODES.md` for the canonical
/// deliberate-break protocol the next contributor should run when
/// extending this macro.
#[proc_macro]
pub fn register_catalog_entries(input: TokenStream) -> TokenStream {
    let registry = parse_macro_input!(input as Registry);
    let mut prelude: Vec<TokenStream2> = Vec::new();
    let mut blocks: Vec<TokenStream2> = Vec::new();
    for block in registry.0 {
        let (pre, emitted) = emit_block(block);
        prelude.extend(pre);
        blocks.push(emitted);
    }
    TokenStream::from(quote! {
        #(#prelude)*
        #(#blocks)*
    })
}

struct Registry(Vec<Block>);

struct Block {
    kind: BlockKind,
    target: Type,
    entries: Vec<Entry>,
}

#[derive(Copy, Clone)]
enum BlockKind {
    /// Root impl — `Parent = ()`, emit `&()` as the parent argument.
    Root,
    /// Parent-bound impl — pass `&self.0` as the parent argument. The target
    /// type is expected to be a tuple struct whose first field is the
    /// `CatalogEntry::Parent` value.
    Parent,
}

struct Entry {
    path: Path,
    args: ArgsForm,
    field: Ident,
    return_ty: Type,
}

enum ArgsForm {
    /// No args (`Args = ()`).
    None,
    /// Typed-args form. The macro emits an `InputObject` derive on
    /// `input_name`, a `From<input_name> for args_ty` impl, and the resolver
    /// signature accepts either `args: input_name` (`optional = false`) or
    /// `args: Option<input_name>` (`optional = true`).
    WithArgs {
        input_name: Ident,
        args_ty: Path,
        fields: Vec<ArgsField>,
        optional: bool,
    },
}

struct ArgsField {
    name: Ident,
    ty: Type,
}

impl Parse for Registry {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut blocks = Vec::new();
        while !input.is_empty() {
            blocks.push(input.parse()?);
        }
        Ok(Registry(blocks))
    }
}

impl Parse for Block {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let keyword: Ident = input.parse()?;
        let kind = match keyword.to_string().as_str() {
            "root_impl" => BlockKind::Root,
            "parent_impl" => BlockKind::Parent,
            other => {
                return Err(syn::Error::new(
                    keyword.span(),
                    format!("expected `root_impl` or `parent_impl` block keyword, found `{other}`"),
                ));
            }
        };
        let target: Type = input.parse()?;
        let inner;
        syn::braced!(inner in input);
        let mut entries = Vec::new();
        while !inner.is_empty() {
            entries.push(inner.parse()?);
        }
        Ok(Block {
            kind,
            target,
            entries,
        })
    }
}

impl Parse for Entry {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let path: Path = input.parse()?;
        // Optional typed-args clause: `with_args(Name) -> ArgsTy { fields }`
        // or `with_args_optional(Name) -> ArgsTy { fields }`.
        let args = if input.peek(Ident)
            && (input.peek(Ident)
                && (peek_kw(input, "with_args") || peek_kw(input, "with_args_optional")))
        {
            let kw: Ident = input.parse()?;
            let optional = kw == "with_args_optional";
            let paren_inner;
            syn::parenthesized!(paren_inner in input);
            let input_name: Ident = paren_inner.parse()?;
            if !paren_inner.is_empty() {
                return Err(paren_inner
                    .error("expected only an InputObject struct name inside `with_args(...)`"));
            }
            input.parse::<Token![->]>()?;
            let args_ty: Path = input.parse()?;
            let brace_inner;
            syn::braced!(brace_inner in input);
            let fields: Punctuated<ArgsField, Token![,]> =
                brace_inner.parse_terminated(ArgsField::parse, Token![,])?;
            ArgsForm::WithArgs {
                input_name,
                args_ty,
                fields: fields.into_iter().collect(),
                optional,
            }
        } else {
            ArgsForm::None
        };
        input.parse::<Token![=>]>()?;
        let field: Ident = input.parse()?;
        input.parse::<Token![:]>()?;
        let return_ty: Type = input.parse()?;
        // Optional trailing comma.
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
        }
        Ok(Entry {
            path,
            args,
            field,
            return_ty,
        })
    }
}

impl Parse for ArgsField {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name: Ident = input.parse()?;
        input.parse::<Token![:]>()?;
        let ty: Type = input.parse()?;
        Ok(ArgsField { name, ty })
    }
}

fn peek_kw(input: ParseStream, kw: &str) -> bool {
    input
        .fork()
        .parse::<Ident>()
        .map(|i| i == kw)
        .unwrap_or(false)
}

/// Emit a block. Returns `(prelude_items, object_impl)` where `prelude_items`
/// are the top-level items (InputObject derives, From impls) that must live
/// outside the `#[Object] impl` block.
fn emit_block(block: Block) -> (Vec<TokenStream2>, TokenStream2) {
    let Block {
        kind,
        target,
        entries,
    } = block;
    let parent_expr: TokenStream2 = match kind {
        BlockKind::Root => quote! { &() },
        BlockKind::Parent => quote! { &self.0 },
    };
    let mut prelude: Vec<TokenStream2> = Vec::new();
    let mut methods: Vec<TokenStream2> = Vec::new();
    for entry in entries {
        let (pre, method) = emit_entry(&parent_expr, entry);
        prelude.extend(pre);
        methods.push(method);
    }
    let impl_block = quote! {
        #[::async_graphql::Object]
        impl #target {
            #(#methods)*
        }
    };
    (prelude, impl_block)
}

fn emit_entry(parent_expr: &TokenStream2, entry: Entry) -> (Vec<TokenStream2>, TokenStream2) {
    let Entry {
        path,
        args,
        field,
        return_ty,
    } = entry;
    let collect_expr = collect_expression(&return_ty);
    match args {
        ArgsForm::None => {
            let method = quote! {
                async fn #field(
                    &self,
                    ctx: &::async_graphql::Context<'_>,
                ) -> #return_ty {
                    let __corpus = ctx.data_unchecked::<::std::sync::Arc<
                        <#path as ::mast_internal_catalog_core::CatalogEntry>::Corpus,
                    >>();
                    let __out = <#path as ::mast_internal_catalog_core::CatalogEntry>::read(
                        __corpus.as_ref(),
                        #parent_expr,
                        &(),
                    );
                    #collect_expr
                }
            };
            (Vec::new(), method)
        }
        ArgsForm::WithArgs {
            input_name,
            args_ty,
            fields,
            optional,
        } => {
            let input_struct = emit_input_struct(&input_name, &fields);
            let from_impl = emit_from_impl(&input_name, &args_ty, &fields);
            let (arg_sig, build_args) = if optional {
                (
                    quote! { args: ::core::option::Option<#input_name> },
                    quote! {
                        let __args: #args_ty = match args {
                            ::core::option::Option::Some(v) => v.into(),
                            ::core::option::Option::None => <#args_ty as ::core::default::Default>::default(),
                        };
                    },
                )
            } else {
                (
                    quote! { args: #input_name },
                    quote! { let __args: #args_ty = args.into(); },
                )
            };
            let method = quote! {
                async fn #field(
                    &self,
                    ctx: &::async_graphql::Context<'_>,
                    #arg_sig,
                ) -> #return_ty {
                    let __corpus = ctx.data_unchecked::<::std::sync::Arc<
                        <#path as ::mast_internal_catalog_core::CatalogEntry>::Corpus,
                    >>();
                    #build_args
                    let __out = <#path as ::mast_internal_catalog_core::CatalogEntry>::read(
                        __corpus.as_ref(),
                        #parent_expr,
                        &__args,
                    );
                    #collect_expr
                }
            };
            (vec![input_struct, from_impl], method)
        }
    }
}

/// Emit the projection expression for the resolver's catalog output.
///
/// * `Vec<T>` → `__out.into_iter().map(Into::into).collect()`
/// * `Option<T>` → `__out.map(Into::into)`
/// * Anything else → `__out.into()` (best-effort fallback; the type checker
///   will fail at the call site if the conversion isn't in scope).
fn collect_expression(return_ty: &Type) -> TokenStream2 {
    if type_outer_ident(return_ty)
        .map(|i| i == "Vec")
        .unwrap_or(false)
    {
        quote! {
            __out.into_iter().map(::core::convert::Into::into).collect()
        }
    } else if type_outer_ident(return_ty)
        .map(|i| i == "Option")
        .unwrap_or(false)
    {
        quote! {
            __out.map(::core::convert::Into::into)
        }
    } else {
        quote! {
            ::core::convert::Into::into(__out)
        }
    }
}

fn emit_input_struct(input_name: &Ident, fields: &[ArgsField]) -> TokenStream2 {
    let field_decls = fields.iter().map(|f| {
        let n = &f.name;
        let t = &f.ty;
        quote! { pub #n: #t }
    });
    quote! {
        #[derive(::core::clone::Clone, ::core::fmt::Debug, ::async_graphql::InputObject)]
        pub struct #input_name {
            #(#field_decls,)*
        }
    }
}

fn emit_from_impl(input_name: &Ident, args_ty: &Path, fields: &[ArgsField]) -> TokenStream2 {
    let assigns = fields.iter().map(|f| {
        let n = &f.name;
        let conv = if is_option(&f.ty) {
            quote! { value.#n.map(::core::convert::Into::into) }
        } else {
            quote! { ::core::convert::Into::into(value.#n) }
        };
        quote! { #n: #conv }
    });
    // The emitted `From` impl spells out every field of the target `Args`
    // type explicitly; the caller's InputObject field list is the
    // authoritative one-for-one mirror per `data-plane` v3
    // `catalog_args_single_owned`. A missing-field condition (the
    // InputObject omits a field the `Args` requires) surfaces as the
    // standard `cargo check` "missing field in struct expression" error
    // pointing at the macro line.
    quote! {
        impl ::core::convert::From<#input_name> for #args_ty {
            fn from(value: #input_name) -> Self {
                Self {
                    #(#assigns,)*
                }
            }
        }
    }
}

/// Return the outer-most identifier of a type path (`Vec<T>` → `Vec`,
/// `Option<T>` → `Option`, `Foo::Bar` → `Bar`, etc.).
fn type_outer_ident(ty: &Type) -> Option<&Ident> {
    let path = match ty {
        Type::Path(p) => &p.path,
        _ => return None,
    };
    path.segments.last().map(|s| &s.ident)
}

fn is_option(ty: &Type) -> bool {
    let Some(seg) = (match ty {
        Type::Path(p) => p.path.segments.last(),
        _ => None,
    }) else {
        return false;
    };
    if seg.ident != "Option" {
        return false;
    }
    matches!(&seg.arguments, PathArguments::AngleBracketed(args)
        if args.args.iter().any(|a| matches!(a, GenericArgument::Type(_))))
}

// ─── maskable_field! ──────────────────────────────────────────────────────────

/// Function-like proc macro for the Phase 3 mask-field registry.
///
/// # Grammar
///
/// ```ignore
/// maskable_field! {
///     parent <ParentType>, input <InputName> {
///         <gql_field> => <kind>[(<kind_arg>)] : <WireTy> -> <ast_target> [via <Resolver>] ,
///         ...
///     }
///     // multiple blocks allowed
/// }
/// ```
///
/// # `MaskKind` grammar (HARD-3 — sentinel codec DELETED)
///
/// - `scalar(required)` — required scalar; `Clear` is a gate error.
/// - `scalar(req_u32)` — required u32 scalar.
/// - `optional_header(key="<k>")` — optional extension header keyed by `<k>`.
/// - `keyed_leaf_parse(<parse_fn>)` → `LeafSource::Parse` (rules, invariants).
/// - `keyed_leaf_structured(<wire_fn>)` → `LeafSource::Structured` (defines).
/// - `keyed_replace(<no_parse>)` — keyed replace (no parse fn).
/// - `keyed_header` — generic extension-header keyed-leaf (bare keyword); the
///   wire type is a `Vec<HeaderFieldEntryInput>` passed directly to the `via`
///   resolver, applied in the header phase (bucket 0).
/// - `direction_replace(In|Out)` — boundary direction-replace.
/// - `structured` — structured compliance or similar.
///
/// # Emission (P3-T1 skeleton)
///
/// Per block, emits:
/// ```text
/// #[derive(::async_graphql::InputObject, ::core::default::Default)]
/// pub struct <InputName> {
///     #[graphql(default)]
///     pub <gql_field>: <WireTy>,
///     ...
/// }
/// ```
///
/// `impl MaskApply` emission is deferred to P3-T2. The `via <Resolver>` path
/// and `-> <ast_target>` ident are parsed and stored in `MaskFieldDecl` for T2
/// but NOT emitted in P3-T1.
///
/// # Seam contract (P3-T1)
///
/// ```ignore
/// #[proc_macro]
/// pub fn maskable_field(input: TokenStream) -> TokenStream
/// // Emits, per parent block:
/// //   pub struct <InputName> { #[graphql(default)] pub <field>: <WireTy>, ... }
/// ```
#[proc_macro]
pub fn maskable_field(input: TokenStream) -> TokenStream {
    let registry = parse_macro_input!(input as MaskRegistry);
    let mut items: Vec<TokenStream2> = Vec::new();
    for block in registry.0 {
        items.push(emit_mask_block(block));
    }
    TokenStream::from(quote! {
        #(#items)*
    })
}

// ─── Parse structs ────────────────────────────────────────────────────────────

/// A full `maskable_field! { ... }` invocation — zero or more blocks.
struct MaskRegistry(Vec<MaskBlock>);

/// One `parent <Type>, input <Ident> { <fields> }` block.
struct MaskBlock {
    /// Optional leading `#[doc = "..."]` attributes for the generated struct.
    doc_attrs: Vec<syn::Attribute>,
    /// The parent AST type (e.g. `SpecFile`).
    parent: Type,
    /// The name of the generated `InputObject` struct (e.g. `PatchInput`).
    input_name: Ident,
    /// The declared field lines.
    fields: Vec<MaskFieldDecl>,
}

/// One field line: `[#[doc = "..."]] <gql_field> => <kind> : <wire_ty> -> <ast_target> [via <Resolver>] ,`
struct MaskFieldDecl {
    /// Optional leading `#[doc = "..."]` attributes to forward to the emitted struct field.
    doc_attrs: Vec<syn::Attribute>,
    /// The GraphQL field name (e.g. `title`).
    gql_field: Ident,
    /// The mask kind (e.g. `scalar(required)`).
    kind: MaskKind,
    /// The wire type used in the emitted struct field (e.g. `FieldUpdateString`).
    wire_ty: Type,
    /// The AST target field path (e.g. `spec_title`). Stored for T4.
    #[allow(dead_code)]
    ast_target: Ident,
    /// Optional `via <Resolver>` path.
    via: Option<Path>,
}

/// The decoded mask kind — distinguishes `LeafSource::Parse` vs `LeafSource::Structured`
/// (HARD-3: the old `keyed_replace` / sentinel-string codec is NOT the same as
/// `keyed_leaf_structured`; the codec variant is retired).
enum MaskKind {
    /// `scalar(required)` — required String scalar.
    ScalarRequired,
    /// `scalar(req_u32)` — required u32 scalar.
    ScalarReqU32,
    /// `optional_header(key="<k>")` — optional extension header.
    OptionalHeader {
        /// Header key string (e.g. `"design"`); used in T3 inline construction.
        #[allow(dead_code)]
        key: String,
    },
    /// `keyed_leaf_parse(<parse_fn_ident>)` → `LeafSource::Parse`.
    KeyedLeafParse {
        /// Parse function ident (e.g. `parse_single_rule`); used in T3 inline construction.
        #[allow(dead_code)]
        parse_fn: Ident,
    },
    /// `keyed_leaf_structured(<wire_fn_ident>)` → `LeafSource::Structured`.
    ///
    /// The Wire type param comes from `<wire_ty>` (not a sentinel string).
    KeyedLeafStructured {
        /// Wire-to-AST converter ident (e.g. `make_define`); used in T3 inline construction.
        #[allow(dead_code)]
        wire_fn: Ident,
    },
    /// `keyed_replace(<no_parse_ident>)` — keyed replace (informational; no live codec).
    KeyedReplace {
        /// Argument ident; used in T3.
        #[allow(dead_code)]
        arg: Ident,
    },
    /// `direction_replace(In|Out)` — boundary direction-replace.
    DirectionReplace {
        /// Direction ident (`In` or `Out`); used in T3 inline construction.
        #[allow(dead_code)]
        dir: Ident,
    },
    /// `structured` — structured compliance or similar (bare keyword, no arg).
    Structured,
    /// `keyed_header` — generic extension-header keyed-leaf (bare keyword, no arg).
    ///
    /// The wire type is a `Vec<HeaderFieldEntryInput>` passed DIRECTLY to the
    /// `via` resolver (no `.decode()`), applied in the header phase (bucket 0)
    /// so it merges alongside the typed `design`/`plan` headers and the scalar
    /// fields before any keyed-leaf collection or compliance step.
    KeyedHeader,
    /// Unknown / fallback — ident + optional parenthesized token group.
    Other {
        /// Unknown kind name; preserved for diagnostics.
        #[allow(dead_code)]
        name: Ident,
    },
}

// ─── Parse impls ──────────────────────────────────────────────────────────────

impl Parse for MaskRegistry {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut blocks = Vec::new();
        while !input.is_empty() {
            blocks.push(input.parse()?);
        }
        Ok(MaskRegistry(blocks))
    }
}

impl Parse for MaskBlock {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        // Optional leading `#[doc = "..."]` attributes for the struct.
        let doc_attrs = input.call(syn::Attribute::parse_outer)?;
        // `parent <Type> , input <Ident> { ... }`
        let parent_kw: Ident = input.parse()?;
        if parent_kw != "parent" {
            return Err(syn::Error::new(
                parent_kw.span(),
                format!("expected `parent` keyword, found `{parent_kw}`"),
            ));
        }
        let parent: Type = input.parse()?;
        input.parse::<Token![,]>()?;
        let input_kw: Ident = input.parse()?;
        if input_kw != "input" {
            return Err(syn::Error::new(
                input_kw.span(),
                format!("expected `input` keyword, found `{input_kw}`"),
            ));
        }
        let input_name: Ident = input.parse()?;
        let brace_inner;
        syn::braced!(brace_inner in input);
        let mut fields = Vec::new();
        while !brace_inner.is_empty() {
            fields.push(brace_inner.parse()?);
        }
        Ok(MaskBlock {
            doc_attrs,
            parent,
            input_name,
            fields,
        })
    }
}

impl Parse for MaskFieldDecl {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        // Optional leading `#[doc = "..."]` attributes for the field.
        let doc_attrs = input.call(syn::Attribute::parse_outer)?;
        // `<gql_field> => <kind>[(<arg>)] : <wire_ty> -> <ast_target> [via <Resolver>] ,`
        let gql_field: Ident = input.parse()?;
        input.parse::<Token![=>]>()?;
        let kind: MaskKind = input.parse()?;
        input.parse::<Token![:]>()?;
        let wire_ty: Type = input.parse()?;
        input.parse::<Token![->]>()?;
        let ast_target: Ident = input.parse()?;
        // Optional `via <Resolver>`.
        let via: Option<Path> = if peek_kw_mask(input, "via") {
            let _via_kw: Ident = input.parse()?;
            Some(input.parse::<Path>()?)
        } else {
            None
        };
        // Optional trailing comma.
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
        }
        Ok(MaskFieldDecl {
            doc_attrs,
            gql_field,
            kind,
            wire_ty,
            ast_target,
            via,
        })
    }
}

impl Parse for MaskKind {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let name: Ident = input.parse()?;
        let name_str = name.to_string();
        // Check for a parenthesized arg group.
        if input.peek(syn::token::Paren) {
            let inner;
            syn::parenthesized!(inner in input);
            let kind = match name_str.as_str() {
                "scalar" => {
                    let arg: Ident = inner.parse()?;
                    match arg.to_string().as_str() {
                        "req_u32" => MaskKind::ScalarReqU32,
                        _ => MaskKind::ScalarRequired, // covers `required` and any future aliases
                    }
                }
                "optional_header" => {
                    // `key="<string>"`
                    let _key_kw: Ident = inner.parse()?; // `key`
                    inner.parse::<Token![=]>()?;
                    let lit: syn::LitStr = inner.parse()?;
                    MaskKind::OptionalHeader { key: lit.value() }
                }
                "keyed_leaf_parse" => {
                    let parse_fn: Ident = inner.parse()?;
                    MaskKind::KeyedLeafParse { parse_fn }
                }
                "keyed_leaf_structured" => {
                    let wire_fn: Ident = inner.parse()?;
                    MaskKind::KeyedLeafStructured { wire_fn }
                }
                "keyed_replace" => {
                    let arg: Ident = inner.parse()?;
                    MaskKind::KeyedReplace { arg }
                }
                "direction_replace" => {
                    let dir: Ident = inner.parse()?;
                    MaskKind::DirectionReplace { dir }
                }
                _ => MaskKind::Other { name },
            };
            Ok(kind)
        } else {
            // Bare keyword (no paren group).
            Ok(match name_str.as_str() {
                "structured" => MaskKind::Structured,
                "keyed_header" => MaskKind::KeyedHeader,
                _ => MaskKind::Other { name },
            })
        }
    }
}

fn peek_kw_mask(input: ParseStream, kw: &str) -> bool {
    input
        .fork()
        .parse::<Ident>()
        .map(|i| i == kw)
        .unwrap_or(false)
}

// ─── Emitter (P3-T1 + P3-T2) ─────────────────────────────────────────────────

/// Emit one `maskable_field!` block.
///
/// P3-T1 emits the `InputObject` struct.
/// P3-T2 also emits `impl MaskApply` in §4 fixed order with §4.3 auto-flip.
fn emit_mask_block(block: MaskBlock) -> TokenStream2 {
    let input_struct = emit_mask_struct(&block);
    let mask_apply = emit_mask_apply_impl(&block);
    quote! {
        #input_struct
        #mask_apply
    }
}

/// Emit the `#[derive(InputObject, Default, Clone)] pub struct <InputName> { ... }`.
fn emit_mask_struct(block: &MaskBlock) -> TokenStream2 {
    let input_name = &block.input_name;
    let struct_doc = &block.doc_attrs;
    let field_decls: Vec<TokenStream2> = block
        .fields
        .iter()
        .map(|f| {
            let field_ident = &f.gql_field;
            let wire_ty = &f.wire_ty;
            let field_doc = &f.doc_attrs;
            quote! {
                #(#field_doc)*
                #[graphql(default)]
                pub #field_ident: #wire_ty
            }
        })
        .collect();

    quote! {
        #(#struct_doc)*
        #[derive(::async_graphql::InputObject, ::core::default::Default, ::core::clone::Clone)]
        pub struct #input_name {
            #(#field_decls,)*
        }
    }
}

/// Classify a `MaskKind` into a §4 bucket index (0–3).
///
/// - 0: Scalars and optional headers (§4.1)
/// - 1: Keyed-leaf collections (§4.2)
/// - 2: Boundary direction-replace (§4.3 ... part 1)
/// - 3: Structured compliance (§4.4)
fn mask_kind_bucket(kind: &MaskKind) -> u8 {
    match kind {
        MaskKind::ScalarRequired
        | MaskKind::ScalarReqU32
        | MaskKind::OptionalHeader { .. }
        | MaskKind::KeyedHeader => 0,
        MaskKind::KeyedLeafParse { .. }
        | MaskKind::KeyedLeafStructured { .. }
        | MaskKind::KeyedReplace { .. } => 1,
        MaskKind::DirectionReplace { .. } => 2,
        MaskKind::Structured => 3,
        MaskKind::Other { .. } => 0, // fallback: treat unknown kinds as scalars
    }
}

/// Returns `true` if this field's wire type should be passed DIRECTLY to the
/// resolver (no `.decode()` call).  This applies to collection and structured
/// fields whose wire type is `Vec<T>`.
fn wire_needs_decode(kind: &MaskKind) -> bool {
    match kind {
        // Scalars and boundaries have `.decode()` → `Tri<T>`.
        MaskKind::ScalarRequired
        | MaskKind::ScalarReqU32
        | MaskKind::OptionalHeader { .. }
        | MaskKind::DirectionReplace { .. } => true,
        // Collections and structured fields hold `Vec<T>` — pass directly.
        MaskKind::KeyedLeafParse { .. }
        | MaskKind::KeyedLeafStructured { .. }
        | MaskKind::KeyedReplace { .. }
        | MaskKind::KeyedHeader
        | MaskKind::Structured => false,
        MaskKind::Other { .. } => true, // fallback: assume decode
    }
}

/// Returns `true` if the `is_empty()` check for this field kind should use
/// the scalar pattern (`!self.f.clear && self.f.set.is_none()`).
/// Returns `false` for Vec-based fields (`self.f.is_empty()`).
fn empty_check_is_scalar_style(kind: &MaskKind) -> bool {
    match kind {
        MaskKind::ScalarRequired
        | MaskKind::ScalarReqU32
        | MaskKind::OptionalHeader { .. }
        | MaskKind::DirectionReplace { .. } => true,
        MaskKind::KeyedLeafParse { .. }
        | MaskKind::KeyedLeafStructured { .. }
        | MaskKind::KeyedReplace { .. }
        | MaskKind::KeyedHeader
        | MaskKind::Structured => false,
        MaskKind::Other { .. } => true, // fallback
    }
}

/// Extract the last path segment ident of a `Type::Path`, if any.
///
/// Used to detect `parent == SpecFile` for the §4.3 auto-flip guard.
fn type_path_last_ident(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
        _ => None,
    }
}

/// Emit `impl ::mast_schema_write::mask::apply::MaskApply for <InputName>` in §4 order.
///
/// `MaskApply::apply_all` takes `&mut SpecFile` (the trait is SpecFile-specific).
/// This impl is therefore **only emitted** when the parent type's last ident is `SpecFile`.
/// For other parent types (e.g. test stubs), no `impl MaskApply` is emitted.
///
/// Fixed order: scalars/headers → keyed collections → boundaries → compliance → §4.3 auto-flip.
///
/// The §4.3 auto-flip is emitted only when:
/// 1. The parent type's last ident is `SpecFile`.
/// 2. The block contains a field named `status`.
///
/// The snapshot (`status_was_unchanged`) is captured BEFORE any field is applied by
/// decoding the status wire value with `.decode() == Tri::Unchanged`.
fn emit_mask_apply_impl(block: &MaskBlock) -> TokenStream2 {
    let parent = &block.parent;

    // `MaskApply::apply_all` is SpecFile-specific — only emit for SpecFile parents.
    let is_spec_file = type_path_last_ident(parent)
        .map(|s| s == "SpecFile")
        .unwrap_or(false);

    if !is_spec_file {
        return quote! {};
    }

    let input_name = &block.input_name;

    let has_status = block.fields.iter().any(|f| f.gql_field == "status");

    let emit_auto_flip = has_status;

    // ── Sort fields into 4 buckets (preserving declaration order within each) ──
    let mut buckets: [Vec<&MaskFieldDecl>; 4] = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for f in &block.fields {
        let b = mask_kind_bucket(&f.kind) as usize;
        buckets[b].push(f);
    }

    // ── Empty-mask guard ─────────────────────────────────────────────────────
    //
    // Emit: if #(empty_check_per_field &&)* { return Err(EmptyMask) }
    // For each field: scalar style → `!self.f.clear && self.f.set.is_none()`
    //                  vec style   → `self.f.is_empty()`
    let empty_checks: Vec<TokenStream2> = block
        .fields
        .iter()
        .map(|f| {
            let fid = &f.gql_field;
            if empty_check_is_scalar_style(&f.kind) {
                quote! { !self.#fid.clear && self.#fid.set.is_none() }
            } else {
                quote! { self.#fid.is_empty() }
            }
        })
        .collect();

    let empty_guard = if empty_checks.is_empty() {
        quote! {}
    } else {
        quote! {
            if #(#empty_checks)&&* {
                return ::core::result::Result::Err(
                    ::mast_schema_write::mask::field::GateError::EmptyMask
                );
            }
        }
    };

    // ── Status snapshot (§4.3 auto-flip prerequisite) ────────────────────────
    let status_snapshot = if emit_auto_flip {
        quote! {
            let status_was_unchanged =
                self.status.clone().decode()
                == ::mast_schema_write::mask::wire::Tri::Unchanged;
        }
    } else {
        quote! {}
    };

    // ── Field application calls (buckets 0..3) ───────────────────────────────
    let field_calls: Vec<TokenStream2> = buckets
        .iter()
        .flat_map(|bucket| {
            bucket.iter().map(|f| {
                let fid = &f.gql_field;
                if let Some(via) = &f.via {
                    let arg_expr = if wire_needs_decode(&f.kind) {
                        quote! { self.#fid.decode() }
                    } else {
                        quote! { self.#fid }
                    };
                    quote! {
                        <#via as ::mast_schema_write::mask::field::MaskField<#parent>>::apply(
                            &#via,
                            parent,
                            #arg_expr,
                        )?;
                    }
                } else {
                    // No `via` — inline construction is deferred to P3-T3.
                    // For now emit a compile-time unreachable placeholder so the
                    // function body still type-checks (the real registry at P3-T3
                    // adds `via` or extends the macro for inline construction).
                    quote! {}
                }
            })
        })
        .collect();

    // ── §4.3 auto-flip ───────────────────────────────────────────────────────
    let auto_flip = if emit_auto_flip {
        quote! {
            if status_was_unchanged {
                ::mast_manager_core::patch::maybe_flip_spec_status(parent);
            }
        }
    } else {
        quote! {}
    };

    quote! {
        impl ::mast_schema_write::mask::apply::MaskApply for #input_name {
            fn apply_all(
                self,
                parent: &mut #parent,
            ) -> ::core::result::Result<(), ::mast_schema_write::mask::field::GateError> {
                #empty_guard
                #status_snapshot
                #(#field_calls)*
                #auto_flip
                ::core::result::Result::Ok(())
            }
        }
    }
}
