//! projection-schema v4 R11 / `invariant.catalog_registry_totality`:
//!
//! Every `pub struct` declared in `mast-store::catalog` or
//! `mast-inspect::catalog` that implements `CatalogEntry` MUST be consumed
//! at least once across the schema or CLI sources via either (a) a
//! `register_catalog_entries!` invocation naming the entry's
//! fully-qualified path, OR (b) an explicit
//! `<entry_path as CatalogEntry>::read` reference inside a hand-written
//! resolver block or CLI subcommand body.
//!
//! Why two acceptance forms exist: at Wave 2 Stage 2 the schema is in
//! transition — `QueryRootSpecs` already uses `register_catalog_entries!`
//! while `QueryRootCore` still hand-writes resolvers that route through
//! the explicit `<X as CatalogEntry>::read` syntax. Both shapes preserve
//! the catalog-as-single-source-of-truth posture per `projection-schema`
//! v4 `invariant.schema_is_derived_shell`. Wave 3 and beyond may further
//! collapse the hand-written carve-out into additional macro-emitted
//! sub-objects; the test must not regress on either form until then.
//!
//! Why CLI sources are scanned alongside schema sources: `data-plane`
//! v3 R22 `cli_consumes_catalog_entry` requires every catalog entry to
//! have at least one in-process consumer. Some entries (`Pending` today)
//! exist primarily for the CLI text-rendering path and are not yet
//! projected at the schema layer; the bijection
//! `invariant.catalog_registry_totality` enforces is "no orphan catalog
//! entries", not "schema-only consumers". An entry referenced ONLY from
//! `mast-cli` is still a valid consumer relationship per R22, so the
//! test accepts that path until Wave 3 retires the raw `Pending` entry
//! in favor of the schema-resident `PendingHydrated`.
//!
//! Companion to the **compile-time** parity check (every entry derives
//! `SchemaField`, which forces `impl CatalogEntry for X`; every
//! `register_catalog_entries!` entry references a `SchemaField` type, so
//! a missing impl fails the build). This test catches the OTHER direction
//! of the bijection — an impl in the catalog module that is never named
//! at the schema layer — which the compiler cannot see.
//!
//! Implementation strategy: parse the catalog module files and the schema
//! crate's `src/*.rs` with `syn::parse_file`, then walk the syntax trees.
//! The walk is purely textual at the macro-call boundary — `syn` does not
//! expand `register_catalog_entries!`, so we descend into the macro's
//! token stream and match the documented grammar.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use proc_macro2::{TokenStream, TokenTree};
use syn::{File, Item, ItemImpl, ItemStruct};

use mast_lang_testutil::workspace_root;

/// One catalog entry as it appears in the source — a fully-qualified Rust
/// path plus the file/line where the impl was declared, for diagnostics.
#[derive(Debug, Clone)]
struct CatalogEntryDecl {
    /// Fully-qualified path, e.g. `mast_store::catalog::Specs` or
    /// `mast_inspect::catalog::Pending`. We use underscore form (matching
    /// the actual Rust path resolved at the schema crate root) to make
    /// equality comparisons robust against hyphen/underscore drift.
    fqn: String,
    /// File path relative to workspace root, for diagnostics.
    source_file: String,
}

fn parse_file(path: &Path) -> File {
    let src = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
    syn::parse_file(&src).unwrap_or_else(|e| panic!("cannot parse {}: {}", path.display(), e))
}

/// Collect catalog entries from a `catalog.rs` source file.
///
/// An entry is any top-level `pub struct X;` (or `pub struct X { ... }`)
/// that has a matching `impl CatalogEntry for X { ... }` block elsewhere
/// in the same file. The `impl CatalogEntry for X` signal is the
/// authoritative discriminator — `Args`-shaped structs (e.g. `SpecsArgs`,
/// `RuleArgs`) live in the same module but do NOT carry a `CatalogEntry`
/// impl, so they correctly fall out of the set.
fn collect_catalog_entries(file_path: &Path, module_prefix: &str) -> Vec<CatalogEntryDecl> {
    let ws_root = workspace_root();
    let rel = file_path
        .strip_prefix(&ws_root)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| file_path.display().to_string());
    let parsed = parse_file(file_path);

    // First pass: collect the set of struct names that have an
    // `impl CatalogEntry for X` in this file.
    let mut catalog_impl_targets: BTreeSet<String> = BTreeSet::new();
    for item in &parsed.items {
        if let Item::Impl(item_impl) = item {
            if let Some(name) = impl_is_for_catalog_entry(item_impl) {
                catalog_impl_targets.insert(name);
            }
        }
    }

    // Second pass: keep public structs whose name appears in the
    // catalog-impl set. Synthesize the fully-qualified path by prefixing
    // with the module's underscore-form prefix.
    let mut out: Vec<CatalogEntryDecl> = Vec::new();
    for item in &parsed.items {
        if let Item::Struct(ItemStruct { ident, vis, .. }) = item {
            if !matches!(vis, syn::Visibility::Public(_)) {
                continue;
            }
            let name = ident.to_string();
            if catalog_impl_targets.contains(&name) {
                out.push(CatalogEntryDecl {
                    fqn: format!("{}::{}", module_prefix, name),
                    source_file: rel.clone(),
                });
            }
        }
    }
    out
}

/// Returns the implementing-type's identifier name if the impl block is a
/// `impl CatalogEntry for X` (or `impl mast_internal_catalog_core::CatalogEntry for X`,
/// or `impl ::mast_internal_catalog_core::CatalogEntry for X`).
fn impl_is_for_catalog_entry(item: &ItemImpl) -> Option<String> {
    let trait_path = item.trait_.as_ref()?.1.clone();
    let last = trait_path.segments.last()?.ident.to_string();
    if last != "CatalogEntry" {
        return None;
    }
    // The self-type must be a plain path like `Specs` — not `Vec<Specs>` etc.
    let self_path = match item.self_ty.as_ref() {
        syn::Type::Path(p) => &p.path,
        _ => return None,
    };
    let name = self_path.segments.last()?.ident.to_string();
    Some(name)
}

/// Collect schema- and CLI-side references to catalog entries — either
/// macro-registered or explicit `<X as CatalogEntry>::read` references
/// inside hand-written resolvers and CLI subcommand bodies.
///
/// Both crates are scanned because the parity bijection enforced by
/// `invariant.catalog_registry_totality` is "no orphan catalog entries",
/// and `data-plane` v3 R22 `cli_consumes_catalog_entry` is an equally
/// valid consumer relationship to R22 `graphql_consumes_catalog_entry`.
fn collect_consumer_references(roots: &[&Path]) -> BTreeSet<String> {
    let mut refs: BTreeSet<String> = BTreeSet::new();
    for root in roots {
        walk_rust_sources(root, &mut |path| {
            let parsed = parse_file(path);
            collect_refs_from_file(&parsed, &mut refs);
        });
    }
    refs
}

/// Recursively walk a directory and invoke the callback on every `.rs`
/// file. Skips `target/` and `tests/` (catalog references inside test
/// fixtures are not authoritative consumers).
fn walk_rust_sources(dir: &Path, on_rust: &mut dyn FnMut(&Path)) {
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => panic!("cannot read dir {}: {}", dir.display(), e),
    };
    for ent in entries.flatten() {
        let p = ent.path();
        if p.is_dir() {
            let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("");
            if name == "target" || name.starts_with("bazel-") || name == "tests" {
                continue;
            }
            walk_rust_sources(&p, on_rust);
        } else if p.extension().and_then(|s| s.to_str()) == Some("rs") {
            on_rust(&p);
        }
    }
}

fn collect_refs_from_file(parsed: &File, out: &mut BTreeSet<String>) {
    // (a) `register_catalog_entries! { ... }` invocations at module scope.
    // (b) `<path::to::Entry as CatalogEntry>::read(...)` references in
    //     hand-written resolver bodies — these are token-stream patterns
    //     we can detect across the entire file's macro-and-expression
    //     surface without expanding anything.
    let tokens = parsed.to_token_stream_full();
    walk_tokens_for_refs(tokens, out);
}

trait ToTokenStreamFull {
    fn to_token_stream_full(&self) -> TokenStream;
}

impl ToTokenStreamFull for File {
    fn to_token_stream_full(&self) -> TokenStream {
        use quote::ToTokens;
        let mut ts = TokenStream::new();
        self.to_tokens(&mut ts);
        ts
    }
}

/// Recursively walk a token stream, pulling out two distinct shapes:
///
/// 1. `register_catalog_entries! { root_impl|parent_impl Target { entry::Path => ... } }`
///    — every `entry::Path` (the head of each per-entry clause) is collected.
///    We approximate the grammar by treating any `::`-separated path that
///    appears as the FIRST token after `{` or `,` inside a
///    `register_catalog_entries!` macro body's inner block.
///
/// 2. `<path::to::Entry as CatalogEntry>::read` — the explicit hand-written
///    catalog-entry invocation pattern, recognised by the literal token
///    sequence `< path :: ... :: Entry as CatalogEntry > :: read`.
fn walk_tokens_for_refs(ts: TokenStream, out: &mut BTreeSet<String>) {
    let trees: Vec<TokenTree> = ts.into_iter().collect();

    // Scan for the register_catalog_entries!{...} pattern.
    let mut i = 0;
    while i < trees.len() {
        match (&trees.get(i), &trees.get(i + 1), &trees.get(i + 2)) {
            (Some(TokenTree::Ident(id)), Some(TokenTree::Punct(p)), Some(TokenTree::Group(g)))
                if id == "register_catalog_entries" && p.as_char() == '!' =>
            {
                collect_macro_block_entries(g.stream(), out);
                i += 3;
                continue;
            }
            _ => {}
        }

        // Scan for the `<path :: ... as CatalogEntry>::read` shape.
        if let TokenTree::Punct(p) = &trees[i] {
            if p.as_char() == '<' {
                if let Some(path) = try_match_explicit_read(&trees[i + 1..]) {
                    out.insert(path);
                }
            }
        }

        // Recurse into groups so we catch references nested inside resolver
        // bodies, macro args, etc.
        if let TokenTree::Group(g) = &trees[i] {
            walk_tokens_for_refs(g.stream(), out);
        }
        i += 1;
    }
}

/// After a `<`, try to match `path :: ... :: Name as CatalogEntry > :: read`.
/// Returns the underscore-joined path string (e.g.
/// `mast_store::catalog::Specs`) on success.
fn try_match_explicit_read(after_lt: &[TokenTree]) -> Option<String> {
    // We need: <Ident (::Ident)+> as CatalogEntry > :: read
    // Walk identifiers and `::` punct pairs.
    let mut path_segs: Vec<String> = Vec::new();
    let mut idx = 0;
    // Allow leading `::`.
    if let (Some(TokenTree::Punct(p1)), Some(TokenTree::Punct(p2))) =
        (after_lt.first(), after_lt.get(1))
    {
        if p1.as_char() == ':' && p2.as_char() == ':' {
            idx = 2;
        }
    }
    while let Some(TokenTree::Ident(id)) = after_lt.get(idx) {
        path_segs.push(id.to_string());
        idx += 1;
        // Expect `::` or stop.
        match (after_lt.get(idx), after_lt.get(idx + 1)) {
            (Some(TokenTree::Punct(p1)), Some(TokenTree::Punct(p2)))
                if p1.as_char() == ':' && p2.as_char() == ':' =>
            {
                idx += 2;
            }
            _ => break,
        }
    }
    if path_segs.is_empty() {
        return None;
    }
    // Expect `as`, `CatalogEntry`, `>`, `::`, `read`.
    if !matches!(after_lt.get(idx), Some(TokenTree::Ident(id)) if id == "as") {
        return None;
    }
    if !matches!(
        after_lt.get(idx + 1),
        Some(TokenTree::Ident(id)) if id == "CatalogEntry"
            || id == "mast_internal_catalog_core"
    ) {
        return None;
    }
    // Allow `mast_internal_catalog_core::CatalogEntry` form by skipping over
    // the `::CatalogEntry` chain when present.
    let mut idx2 = idx + 2;
    while let (Some(TokenTree::Punct(p1)), Some(TokenTree::Punct(p2))) =
        (after_lt.get(idx2), after_lt.get(idx2 + 1))
    {
        if p1.as_char() == ':' && p2.as_char() == ':' {
            idx2 += 2;
            // Skip the next ident if it's part of the `as` path.
            if matches!(after_lt.get(idx2), Some(TokenTree::Ident(_))) {
                idx2 += 1;
            } else {
                break;
            }
        } else {
            break;
        }
    }
    if !matches!(after_lt.get(idx2), Some(TokenTree::Punct(p)) if p.as_char() == '>') {
        return None;
    }
    if !matches!(after_lt.get(idx2 + 1), Some(TokenTree::Punct(p)) if p.as_char() == ':') {
        return None;
    }
    if !matches!(after_lt.get(idx2 + 2), Some(TokenTree::Punct(p)) if p.as_char() == ':') {
        return None;
    }
    if !matches!(after_lt.get(idx2 + 3), Some(TokenTree::Ident(id)) if id == "read") {
        return None;
    }
    Some(path_segs.join("::"))
}

/// Inside a `register_catalog_entries! { ... }` invocation body, collect
/// the catalog-entry paths.
///
/// The grammar is:
/// ```ignore
/// register_catalog_entries! {
///     root_impl|parent_impl Target {
///         path::to::Entry [with_args(...)|with_args_optional(...)] => field: Type,
///         ...
///     }
///     ...
/// }
/// ```
fn collect_macro_block_entries(body: TokenStream, out: &mut BTreeSet<String>) {
    let trees: Vec<TokenTree> = body.into_iter().collect();
    let mut i = 0;
    while i < trees.len() {
        // Find `root_impl <Type> { ... }` or `parent_impl <Type> { ... }`.
        if let Some(TokenTree::Ident(id)) = trees.get(i) {
            if id == "root_impl" || id == "parent_impl" {
                // Skip the target type, scan ahead to the brace group.
                let mut j = i + 1;
                while j < trees.len() {
                    if let Some(TokenTree::Group(g)) = trees.get(j) {
                        if g.delimiter() == proc_macro2::Delimiter::Brace {
                            // Inside this group, each entry starts at file
                            // beginning or right after a `,`.
                            extract_entry_paths(g.stream(), out);
                            i = j + 1;
                            break;
                        }
                    }
                    j += 1;
                }
                if i <= j {
                    i = j + 1;
                }
                continue;
            }
        }
        i += 1;
    }
}

/// Each entry inside an impl block starts with a `path::to::Entry` head.
/// Tokens look like `Ident :: Ident :: Ident` followed by optional
/// `with_args(InputName) -> ArgsTy { ... }`, then `=> field_name: Type`,
/// then `,`. We track top-level `,` separators (depth 0) and pick off the
/// path head at the start of each entry.
fn extract_entry_paths(stream: TokenStream, out: &mut BTreeSet<String>) {
    let trees: Vec<TokenTree> = stream.into_iter().collect();

    // Split into top-level segments separated by `,` punctuation. The
    // body never contains `,` inside groups at depth 0 since `with_args`
    // braces are TokenTree::Group nodes.
    let mut segments: Vec<Vec<&TokenTree>> = Vec::new();
    let mut cur: Vec<&TokenTree> = Vec::new();
    for t in &trees {
        if let TokenTree::Punct(p) = t {
            if p.as_char() == ',' && p.spacing() == proc_macro2::Spacing::Alone {
                if !cur.is_empty() {
                    segments.push(std::mem::take(&mut cur));
                }
                continue;
            }
        }
        cur.push(t);
    }
    if !cur.is_empty() {
        segments.push(cur);
    }

    for seg in segments {
        // Take the leading `Ident (:: Ident)*` run.
        let mut path: Vec<String> = Vec::new();
        let mut idx = 0;
        while let Some(TokenTree::Ident(id)) = seg.get(idx) {
            path.push(id.to_string());
            idx += 1;
            match (seg.get(idx), seg.get(idx + 1)) {
                (Some(TokenTree::Punct(p1)), Some(TokenTree::Punct(p2)))
                    if p1.as_char() == ':' && p2.as_char() == ':' =>
                {
                    idx += 2;
                }
                _ => break,
            }
        }
        if !path.is_empty() {
            out.insert(path.join("::"));
        }
    }
}

#[test]
fn catalog_registry_totality() {
    let ws = workspace_root();
    let store_catalog = ws.join("store/src/catalog.rs");
    let inspect_catalog = ws.join("inspect/src/catalog.rs");
    let schema_src = ws.join("schema/src");
    let cli_src = ws.join("cli/src");

    let mut all_entries: Vec<CatalogEntryDecl> = Vec::new();
    all_entries.extend(collect_catalog_entries(
        &store_catalog,
        "mast_store::catalog",
    ));
    all_entries.extend(collect_catalog_entries(
        &inspect_catalog,
        "mast_inspect::catalog",
    ));
    assert!(
        !all_entries.is_empty(),
        "no catalog entries found — module paths under {} and {} must contain at least one \
         `pub struct X; impl CatalogEntry for X` pair",
        store_catalog.display(),
        inspect_catalog.display(),
    );

    // After P2-T4 the catalog-entry consumers live in `schema/read/src/` and
    // `schema/src/` (facade — still holds `mutation.rs` input types but no
    // `register_catalog_entries!` invocations). Scan both so the totality check
    // covers the real resolver home.
    let schema_read_src = ws.join("schema/read/src");
    let refs = collect_consumer_references(&[&schema_src, &schema_read_src, &cli_src]);

    // Bucket missing entries by source file for a clean diagnostic.
    let mut missing: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for e in &all_entries {
        if !refs.contains(&e.fqn) {
            missing
                .entry(e.source_file.clone())
                .or_default()
                .push(e.fqn.clone());
        }
    }
    assert!(
        missing.is_empty(),
        "projection-schema R11 invariant.catalog_registry_totality VIOLATION:\n\
         the following catalog entries are declared but have no consumer across\n\
         `schema/src/` or `cli/src/` (neither via `register_catalog_entries!`\n\
         nor via explicit `<X as CatalogEntry>::read` reference):\n\n{}\n\n\
         To fix: add the entry to the appropriate `register_catalog_entries!` invocation in \
         `schema/src/`, or reference it explicitly as `<path::to::Entry as CatalogEntry>::read` \
         in a hand-written schema resolver or CLI subcommand body.",
        missing
            .iter()
            .map(|(f, ids)| format!("  {} :\n    - {}", f, ids.join("\n    - ")))
            .collect::<Vec<_>>()
            .join("\n"),
    );
}

// ── Unit tests for the fixture-based failure mode ───────────────────────────

#[test]
fn detects_unreferenced_entry_in_fixture() {
    // Fixture mirrors a catalog module that declares an entry the schema
    // forgot to register or invoke. The test asserts the totality check
    // would have flagged it.
    let catalog_src = r#"
        use mast_internal_catalog_core::CatalogEntry;
        pub struct Registered;
        impl CatalogEntry for Registered {
            type Parent = ();
            type Args = ();
            type Output = ();
            type GqlOutput = ();
            type Corpus = ();
            fn read(_: &(), _: &(), _: &()) -> () { () }
        }
        pub struct Unreferenced;
        impl CatalogEntry for Unreferenced {
            type Parent = ();
            type Args = ();
            type Output = ();
            type GqlOutput = ();
            type Corpus = ();
            fn read(_: &(), _: &(), _: &()) -> () { () }
        }
        // Args-shaped struct that should NOT be flagged (no CatalogEntry impl).
        pub struct SomethingArgs { pub a: u32 }
    "#;
    let parsed: File = syn::parse_str(catalog_src).expect("fixture parse");

    let mut impl_targets: BTreeSet<String> = BTreeSet::new();
    for item in &parsed.items {
        if let Item::Impl(item_impl) = item {
            if let Some(n) = impl_is_for_catalog_entry(item_impl) {
                impl_targets.insert(n);
            }
        }
    }
    let mut entries: Vec<String> = Vec::new();
    for item in &parsed.items {
        if let Item::Struct(ItemStruct { ident, vis, .. }) = item {
            if !matches!(vis, syn::Visibility::Public(_)) {
                continue;
            }
            let name = ident.to_string();
            if impl_targets.contains(&name) {
                entries.push(format!("mast_fixture::catalog::{}", name));
            }
        }
    }
    assert_eq!(
        entries,
        vec![
            "mast_fixture::catalog::Registered".to_string(),
            "mast_fixture::catalog::Unreferenced".to_string(),
        ],
        "expected the args-shaped struct to fall out of the entry list \
         (its absence of CatalogEntry impl is the discriminator)"
    );

    // Schema fixture references only Registered. Unreferenced must be missing.
    let schema_src = r#"
        fn _resolver() {
            let _ = <mast_fixture::catalog::Registered as CatalogEntry>::read(&(), &(), &());
        }
    "#;
    let parsed_schema: File = syn::parse_str(schema_src).expect("schema fixture parse");
    let mut refs: BTreeSet<String> = BTreeSet::new();
    collect_refs_from_file(&parsed_schema, &mut refs);
    assert!(
        refs.contains("mast_fixture::catalog::Registered"),
        "expected the schema fixture to surface the explicit-read reference; got {:?}",
        refs
    );
    let missing: Vec<&String> = entries.iter().filter(|e| !refs.contains(*e)).collect();
    assert_eq!(
        missing,
        vec![&"mast_fixture::catalog::Unreferenced".to_string()],
        "fixture should detect exactly the unreferenced entry"
    );
}

#[test]
fn detects_macro_registered_entry_in_fixture() {
    let schema_src = r#"
        register_catalog_entries! {
            root_impl QueryRoot {
                mast_fixture::catalog::Registered => field: Vec<Foo>,
            }
        }
    "#;
    let parsed: File = syn::parse_str(schema_src).expect("schema fixture parse");
    let mut refs: BTreeSet<String> = BTreeSet::new();
    collect_refs_from_file(&parsed, &mut refs);
    assert!(
        refs.contains("mast_fixture::catalog::Registered"),
        "expected the macro-registered entry to be picked up; got {:?}",
        refs
    );
}

#[test]
fn detects_typed_args_macro_registration_in_fixture() {
    let schema_src = r#"
        register_catalog_entries! {
            root_impl QueryRoot {
                mast_fixture::catalog::WithArgs with_args(MyInput) -> mast_fixture::catalog::WithArgsArgs {
                    a: u32,
                    b: Option<String>,
                } => with_args_field: Vec<Foo>,
            }
        }
    "#;
    let parsed: File = syn::parse_str(schema_src).expect("schema fixture parse");
    let mut refs: BTreeSet<String> = BTreeSet::new();
    collect_refs_from_file(&parsed, &mut refs);
    assert!(
        refs.contains("mast_fixture::catalog::WithArgs"),
        "expected the typed-args macro registration to surface the entry; got {:?}",
        refs
    );
}
