#![forbid(unsafe_code)]
//! P3-T4 — `syn`-walk totality test: every maskable `SpecFile` field is
//! registered in `schema/write/src/mask/registry.rs`.
//!
//! Strategy:
//! 1. `syn::parse_file` `lang/ast/src/lib.rs`; find `pub struct SpecFile`;
//!    collect its field idents.
//! 2. Apply the `NON_MASKABLE` deny-list (see const below).
//! 3. `syn::parse_file` `schema/write/src/mask/registry.rs`; descend into the
//!    `maskable_field!` token group; collect each line's `-> <ast_target>` ident.
//! 4. Assert every field NOT on the deny-list appears as at least one
//!    `ast_target`.
//!
//! The test goes RED if a new `SpecFile` field is added without either:
//!   (a) registering it in the `maskable_field!` block, OR
//!   (b) adding it to `NON_MASKABLE`.
//!
//! Mirrors `schema/tests/it/catalog_registry_totality.rs` (facade crate).
//! Reuses `mast_lang_testutil::workspace_root()` for path resolution.

use std::collections::BTreeSet;
use std::path::Path;

use proc_macro2::{TokenStream, TokenTree};
use syn::{Fields, File, Item, ItemStruct};

use mast_lang_testutil::workspace_root;

// ── NON_MASKABLE deny-list (design doc A.4) ──────────────────────────────────
//
// These fields are intentionally excluded from the mask registry:
// - `spec_id`, `lang`            — selector/identity fields
// - `*_pos` fields               — source-position scaffolding, not patchable
// - `uses`, `exports`, `tiers`, `extends`, `references`, `targets`
//                                — structural/metadata, not individually patchable
// - `deps`                       — deps editing intentionally deferred;
//                                  `SpecFile.deps` is not maskable
//                                  (no `dependsOn` field in `PatchInput`;
//                                  omitting it from the deny-list would
//                                  false-positive the totality test and
//                                  permanently block P3)
const NON_MASKABLE: &[&str] = &[
    // Identity / selector
    "spec_id",
    "lang",
    // Source-position scaffolding
    "lang_pos",
    "spec_id_pos",
    "status_pos",
    "version_pos",
    "references_pos",
    "targets_pos",
    "depends_pos",
    "define_pos",
    "boundary_pos",
    "exports_pos",
    // Structural / metadata — not individually patchable
    "uses",
    "exports",
    "tiers",
    "extends",
    "references",
    "targets",
    // Intentionally deferred — no `dependsOn` field in PatchInput
    "deps",
];

// ── Helpers ───────────────────────────────────────────────────────────────────

fn parse_file(path: &Path) -> File {
    let src = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
    syn::parse_file(&src).unwrap_or_else(|e| panic!("cannot parse {}: {}", path.display(), e))
}

/// Collect all field idents from `pub struct SpecFile { ... }` in the parsed file.
fn collect_spec_file_fields(parsed: &File) -> Vec<String> {
    for item in &parsed.items {
        if let Item::Struct(ItemStruct {
            ident, fields, vis, ..
        }) = item
        {
            if ident == "SpecFile" && matches!(vis, syn::Visibility::Public(_)) {
                if let Fields::Named(named) = fields {
                    return named
                        .named
                        .iter()
                        .filter_map(|f| f.ident.as_ref().map(|id| id.to_string()))
                        .collect();
                }
            }
        }
    }
    panic!("could not find `pub struct SpecFile` in lang/ast/src/lib.rs");
}

/// Collect the `ast_target` idents from the `maskable_field!` macro invocation.
///
/// Grammar of the relevant part of each registry line:
/// ```ignore
/// <gql_field> => <kind>(...) : <WireType> -> <ast_target> via <Resolver>,
/// ```
/// We scan for `->`  (two `Punct` tokens `-` and `>`) and collect the
/// `Ident` immediately following them.
fn collect_registry_ast_targets(parsed: &File) -> BTreeSet<String> {
    use quote::ToTokens;

    // Find the `maskable_field! { ... }` invocation at module scope.
    for item in &parsed.items {
        // The macro call appears as a bare macro invocation item.
        if let Item::Macro(mac_item) = item {
            let last_seg = mac_item.mac.path.segments.last();
            if last_seg.map(|s| s.ident.to_string()).as_deref() == Some("maskable_field") {
                let ts: TokenStream = mac_item.mac.tokens.clone();
                let mut targets = BTreeSet::new();
                collect_arrow_targets(ts, &mut targets);
                return targets;
            }
        }
        // The macro may also be emitted as a verbatim item if it's at top level
        // with no semicolon. Fall back to scanning token streams from all items.
        let mut ts = TokenStream::new();
        item.to_tokens(&mut ts);
        // Look for maskable_field inside any item (handles inline macro calls).
        if let Some(targets) = try_extract_maskable_field_targets(ts) {
            if !targets.is_empty() {
                return targets;
            }
        }
    }
    panic!(
        "could not find `maskable_field!` invocation in {}",
        "schema/write/src/mask/registry.rs"
    );
}

/// Walk a `TokenStream` to find a `maskable_field! { ... }` invocation and
/// extract `ast_target` idents from it. Returns `None` if not found.
fn try_extract_maskable_field_targets(ts: TokenStream) -> Option<BTreeSet<String>> {
    let trees: Vec<TokenTree> = ts.into_iter().collect();
    let mut i = 0;
    while i < trees.len() {
        match (&trees.get(i), &trees.get(i + 1), &trees.get(i + 2)) {
            (Some(TokenTree::Ident(id)), Some(TokenTree::Punct(p)), Some(TokenTree::Group(g)))
                if id == "maskable_field" && p.as_char() == '!' =>
            {
                let mut targets = BTreeSet::new();
                collect_arrow_targets(g.stream(), &mut targets);
                return Some(targets);
            }
            _ => {}
        }
        // Recurse into groups.
        if let TokenTree::Group(g) = &trees[i] {
            if let Some(inner) = try_extract_maskable_field_targets(g.stream()) {
                if !inner.is_empty() {
                    return Some(inner);
                }
            }
        }
        i += 1;
    }
    None
}

/// Walk a `TokenStream` recursively, collecting the `Ident` that follows each
/// `->` token pair (a `-` `Punct` immediately followed by a `>` `Punct`).
fn collect_arrow_targets(ts: TokenStream, out: &mut BTreeSet<String>) {
    let trees: Vec<TokenTree> = ts.into_iter().collect();
    let mut i = 0;
    while i < trees.len() {
        // Check for `->` (two consecutive Punct tokens '-' and '>').
        if let (Some(TokenTree::Punct(p1)), Some(TokenTree::Punct(p2))) =
            (trees.get(i), trees.get(i + 1))
        {
            if p1.as_char() == '-' && p2.as_char() == '>' {
                // The very next token after `->` must be the ast_target Ident.
                if let Some(TokenTree::Ident(id)) = trees.get(i + 2) {
                    out.insert(id.to_string());
                }
                i += 3;
                continue;
            }
        }
        // Recurse into groups (braces, brackets, parens).
        if let TokenTree::Group(g) = &trees[i] {
            collect_arrow_targets(g.stream(), out);
        }
        i += 1;
    }
}

// ── Main totality test ────────────────────────────────────────────────────────

#[test]
fn mask_registry_totality() {
    let ws = workspace_root();
    let ast_path = ws.join("lang/ast/src/lib.rs");
    let registry_path = ws.join("schema/write/src/mask/registry.rs");

    let ast_parsed = parse_file(&ast_path);
    let registry_parsed = parse_file(&registry_path);

    let all_fields = collect_spec_file_fields(&ast_parsed);
    assert!(
        !all_fields.is_empty(),
        "no fields found in `pub struct SpecFile` in {}",
        ast_path.display(),
    );

    let deny_set: BTreeSet<&str> = NON_MASKABLE.iter().copied().collect();

    let maskable: Vec<&str> = all_fields
        .iter()
        .map(|s| s.as_str())
        .filter(|f| !deny_set.contains(f))
        .collect();

    assert!(
        !maskable.is_empty(),
        "all SpecFile fields appear in the deny-list — something is wrong with the deny-list"
    );

    let registered = collect_registry_ast_targets(&registry_parsed);

    let mut unregistered: Vec<&str> = maskable
        .iter()
        .copied()
        .filter(|f| !registered.contains(*f))
        .collect();
    unregistered.sort_unstable();

    assert!(
        unregistered.is_empty(),
        "mask_registry_totality VIOLATION (P3-T4):\n\
         the following SpecFile fields are maskable but have no `-> <field>` line\n\
         in the `maskable_field!` registry at schema/write/src/mask/registry.rs:\n\n\
         {}\n\n\
         To fix: add the field to the `maskable_field!` block with an appropriate\n\
         `-> {}` target and `via <Resolver>` binding, OR add the field name to\n\
         `NON_MASKABLE` in schema/write/tests/it/mask_registry_totality.rs with\n\
         a comment explaining why it is not maskable.",
        unregistered
            .iter()
            .map(|f| format!("  - {f}"))
            .collect::<Vec<_>>()
            .join("\n"),
        unregistered.first().copied().unwrap_or("???"),
    );
}

// ── Fixture-based unit tests ──────────────────────────────────────────────────

/// Confirms `collect_spec_file_fields` extracts field idents correctly.
#[test]
fn fixture_collect_spec_file_fields() {
    let src = r#"
        pub struct SpecFile {
            pub spec_title: String,
            pub status: Lifecycle,
            pub rules: Vec<Rule>,
        }
    "#;
    let parsed: File = syn::parse_str(src).expect("fixture parse");
    let fields = collect_spec_file_fields(&parsed);
    assert_eq!(fields, vec!["spec_title", "status", "rules"]);
}

/// Confirms `collect_arrow_targets` picks up `-> ast_target` idents.
#[test]
fn fixture_collect_arrow_targets() {
    let src: TokenStream = syn::parse_str(
        r#"
        parent SpecFile, input PatchInput {
            title => scalar(required) : FieldUpdateString -> spec_title via ScalarTitle,
            rules => keyed_leaf_parse(foo) : Vec<RuleEntryInput> -> rules via RulesCollection,
            boundary_in => direction_replace(In) : FieldUpdateStringList -> boundary via BoundaryIn,
            boundary_out => direction_replace(Out) : FieldUpdateStringList -> boundary via BoundaryOut,
        }
        "#,
    )
    .expect("token parse");
    let mut targets = BTreeSet::new();
    collect_arrow_targets(src, &mut targets);
    assert!(
        targets.contains("spec_title"),
        "expected spec_title in targets: {:?}",
        targets
    );
    assert!(
        targets.contains("rules"),
        "expected rules in targets: {:?}",
        targets
    );
    assert!(
        targets.contains("boundary"),
        "expected boundary in targets: {:?}",
        targets
    );
}

/// TDD-red confirmation: deleting a registry line surfaces the missing field.
///
/// This test simulates what happens when a `SpecFile` field (`defines`) is
/// present and maskable, but its `-> defines` line is absent from the registry.
/// It MUST name `defines` in the failure output.
#[test]
fn fixture_detects_missing_registry_line() {
    // Minimal SpecFile with two maskable fields.
    let all_fields = ["spec_title".to_string(), "defines".to_string()];
    let deny_set: BTreeSet<&str> = BTreeSet::new(); // nothing denied

    let maskable: Vec<&str> = all_fields
        .iter()
        .map(|s| s.as_str())
        .filter(|f| !deny_set.contains(f))
        .collect();

    // Registry that covers only `spec_title`, NOT `defines`.
    let src: TokenStream = syn::parse_str(
        r#"
        title => scalar(required) : FieldUpdateString -> spec_title via ScalarTitle,
        "#,
    )
    .expect("token parse");
    let mut registered = BTreeSet::new();
    collect_arrow_targets(src, &mut registered);

    let unregistered: Vec<&str> = maskable
        .iter()
        .copied()
        .filter(|f| !registered.contains(*f))
        .collect();

    assert_eq!(
        unregistered,
        vec!["defines"],
        "fixture must detect exactly `defines` as unregistered"
    );
}
