//! Wave 2 closure FIX 4 — `projection-schema` v5
//! `invariant.schema_is_derived_shell` enforcement.
//!
//! Per the invariant the mast-schema crate carries no hand-written
//! `#[async_graphql::Object]` impl blocks in steady state — every
//! resolver block is emitted by `register_catalog_entries!`. The
//! invariant currently admits two carve-outs:
//!
//! 1. **Sub-object hand-writes** — small classes of fields that the
//!    macro cannot yet mechanize: `MergedObject` core-fields halves
//!    (`SpecCoreFields`, `RuleCoreFields`, `ComponentCoreFields`,
//!    `DomainCoreFields`), supporting wrappers for record types that
//!    need GraphQL-side projections (`Define`, `Invariant`, `RefEntry`,
//!    `TargetEntry`, `Dep`, `Extends`, `Cite`, `Connection`,
//!    `EdgeType`), and the `Inbound` projection wrapper landed in
//!    Wave 1B.
//! 2. **Documented `QueryRoot*` carve-outs** — `QueryRootFacetFiltered`
//!    holds the three `list*(filter: FacetFilter!)` resolvers under the
//!    shared-input-type carve-out (the macro's `with_args` form would
//!    emit one InputObject per registration, colliding on the
//!    second/third entry); `QueryRootTraversal` holds the seed-plus-args
//!    `Query.traverse(...)` resolver under the v5 carve-out documented
//!    in `projection-schema` R9 `field_shape` and
//!    `invariant.schema_is_derived_shell`; `QueryRootCore` holds the
//!    `pendingRules` and `stats` resolvers pending their Wave 3
//!    macro-emission migration.
//!
//! This test walks every `schema/src/*.rs` file via `syn::parse_file`,
//! collects the target type of every `#[async_graphql::Object]` (and
//! short-form `#[Object]`) impl block, and asserts each appears in the
//! allowlist below. A new hand-written `#[Object]` impl outside the
//! allowlist fails the test with a message naming the offending impl
//! and referencing the spec invariant.
//!
//! The allowlist is the seed for the current carve-out set as of Wave 2
//! closure. Adding a new entry is a deliberate act that requires
//! amending this file in the same PR as the new `#[Object]` impl — the
//! reviewer sees the addition and can ask whether a new macro phase
//! would cover it instead.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use syn::{File, Item, ItemImpl};

/// Allowlist of currently-permitted hand-written `#[Object]` impl target
/// types. Each entry is documented in the doc-comment above and reflects
/// the Wave 2 closure carve-out set. New entries require a same-PR
/// amendment and are reviewed against `projection-schema` v5
/// `invariant.schema_is_derived_shell`.
const ALLOWED_HAND_WRITTEN_OBJECT_TARGETS: &[&str] = &[
    // MergedObject core-fields halves — split from the catalog-backed
    // halves so the macro doesn't have to emit accessor methods over the
    // raw record fields. Each pairs with a `*Catalog` half that IS
    // macro-emitted.
    "SpecCoreFields",
    "RuleCoreFields",
    "ComponentCoreFields",
    "DomainCoreFields",
    // Supporting record-wrapper objects. Each carries simple field
    // accessors over a `mast_*::*Data` record; the macro cannot emit
    // these because their fields are direct accessors, not catalog reads.
    "Define",
    "Invariant",
    "RefEntry",
    "TargetEntry",
    "Dep",
    "Extends",
    "Cite",
    "Connection",
    "EdgeType",
    "ComponentType",
    // SpecHandWritten — the `MergedObject` half of `Spec` that carries
    // resolvers the macro cannot yet emit (the `inbound` resolver
    // returns a non-`Vec<T>`/non-`Option<T>` shape).
    "SpecHandWritten",
    // Inbound — projection wrapper landed in Wave 1B for the
    // `Spec.inbound` field. The underlying catalog entry returns
    // `InboundData`; this `#[Object]` impl projects it to GraphQL.
    "Inbound",
    // QueryRoot* documented carve-outs.
    //
    // `QueryRootFacetFiltered` — the three `list*(filter: FacetFilter!)`
    // resolvers under the shared-input-type carve-out per QA-Y review.
    // The macro's `with_args` form emits one InputObject per
    // registration, which collides on the second/third entry; the
    // hand-written form references one shared `FacetFilter` declared in
    // `scalars.rs`.
    "QueryRootFacetFiltered",
    // `QueryRootTraversal` — the seed-plus-args `Query.traverse(spec:,
    // args:)` resolver under the v5 carve-out per `projection-schema`
    // R9 `field_shape` and `invariant.schema_is_derived_shell`. The
    // macro's `with_args` form emits exactly one argument; the
    // seed-plus-args variant carries two. A future macro phase MAY fold
    // this into the macro output; until then the resolver is a thin
    // pass-through to `<Traverse as CatalogEntry>::read`.
    "QueryRootTraversal",
    // `QueryRootCore` — `pendingRules` and `stats` resolvers pending
    // their Wave 3 macro-emission migration. Both delegate to catalog
    // entries (`PendingHydrated` and `Stats`); the macro can't yet emit
    // them because of projection-helper shape mismatches.
    "QueryRootCore",
    // `QueryRootGovernance` — governance resolvers (constitutions,
    // constitutionCompliance, domainGovernanceDetail, governanceFor).
    // Hand-written because return types carry projection helpers.
    "QueryRootGovernance",
    // `QueryRootScope` — the seed-plus-args `Query.scope(root:, files:)`
    // resolver (ADR-009 Lane U / US-scope). Same carve-out class as
    // `QueryRootTraversal`: the macro's `with_args` form emits exactly one
    // argument, but `scope` carries two seed-shaped args (the changed-file
    // diff). The resolver is a thin pass-through to
    // `<mast_inspect::catalog::Scope as CatalogEntry>::read`.
    "QueryRootScope",
    // `QueryRootGraduate` — the `Query.graduate(specId:, anchors:)` resolver
    // (ADR-009 Lane U / US-D). The ONLY read resolver not backed by a
    // pure-`Corpus` catalog entry: graduation re-formats a mutated `SpecFile`
    // AST and so needs the live `Spec<Linked>`, which the data plane does not
    // store and which `mast-schema` may not name per `build-topology`. The
    // resolver pulls the linked-spec map from the injected `GraduateContext`
    // and delegates to `mast_inspect::graduate_by_id` — the documented thin
    // pass-through for the `graduate` exception (same I10 class as
    // `QueryRootGovernance`).
    "QueryRootGraduate",
    // `QueryRootLintFormat` — the narrow-waist `lintCheck` / `format` /
    // `formatRule` read resolvers (Card 1.1). None is backed by a
    // pure-`Corpus` catalog entry: `lintCheck` re-runs the `mast_lint::check`
    // pipeline against disk (the lint surface is intrinsically a fresh
    // file-parse, not a corpus projection), and `format` / `formatRule` reach
    // the live `Spec<Linked>` AST through the injected `GraduateContext` —
    // exactly the same I10 documented-pass-through class as `QueryRootGraduate`
    // (`build-topology` forbids `mast-schema` naming a `Spec<Linked>`, so the
    // AST is hidden behind `mast_inspect::format_spec_by_id` /
    // `format_rule_by_id`). A future macro phase cannot mechanize either,
    // because neither output is a `Vec<T>`/`Option<T>` over a catalog read.
    "QueryRootLintFormat",
];

fn schema_src_dir() -> PathBuf {
    // After P2-T4 the facade collapsed: resolver source now lives in
    // `schema/read/src/`. The `#[Object]` impl blocks (enforced by the
    // `invariant.schema_is_derived_shell` allowlist) are there, not in
    // `schema/src/` which now holds only the thin facade (`lib.rs`) and
    // the mutation input types (`mutation.rs`, no `#[Object]` impls).
    mast_lang_testutil::crate_path("schema/read/src")
}

fn parse_file(path: &Path) -> File {
    let src = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", path.display(), e));
    syn::parse_file(&src).unwrap_or_else(|e| panic!("cannot parse {}: {}", path.display(), e))
}

/// Returns true if the impl block carries `#[async_graphql::Object]`
/// or its short form `#[Object]`. Excludes `#[SimpleObject]` (a derive
/// macro, not an impl-level attribute) and `#[InputObject]`.
fn carries_object_attribute(item: &ItemImpl) -> bool {
    for attr in &item.attrs {
        let path = attr.path();
        // Match the final path segment exactly to `Object` — async-graphql
        // accepts `#[Object]` (via use) and `#[async_graphql::Object]`.
        if let Some(last) = path.segments.last() {
            if last.ident == "Object" {
                return true;
            }
        }
    }
    false
}

/// Returns the impl-target type name if the impl is for a plain path
/// type (e.g. `impl QueryRootCore { ... }`), `None` otherwise. Generic
/// arms (`impl<T> X<T>`) or trait impls (`impl Foo for X`) are skipped
/// — only inherent impls on bare types are #[Object] candidates.
fn impl_target_name(item: &ItemImpl) -> Option<String> {
    if item.trait_.is_some() {
        return None;
    }
    let self_ty = item.self_ty.as_ref();
    let syn::Type::Path(p) = self_ty else {
        return None;
    };
    Some(p.path.segments.last()?.ident.to_string())
}

/// One offending impl, for diagnostics.
#[derive(Debug)]
struct Offender {
    target: String,
    file: String,
}

#[test]
fn no_hand_written_object_outside_carveouts() {
    let src_dir = schema_src_dir();
    assert!(
        src_dir.is_dir(),
        "expected schema/src to exist at {}",
        src_dir.display()
    );

    let allowed: BTreeSet<&str> = ALLOWED_HAND_WRITTEN_OBJECT_TARGETS
        .iter()
        .copied()
        .collect();
    let mut all_targets: BTreeSet<String> = BTreeSet::new();
    let mut offenders: Vec<Offender> = Vec::new();

    // Non-recursive scan of `schema/src/*.rs` via `read_dir`. If a
    // future refactor introduces nested modules (e.g.
    // `schema/src/foo/mod.rs`), this allowlist check will silently
    // skip them — extend to `walkdir` if that becomes the layout.
    let entries = std::fs::read_dir(&src_dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", src_dir.display(), e));
    for ent in entries.flatten() {
        let p = ent.path();
        if p.extension().and_then(|s| s.to_str()) != Some("rs") {
            continue;
        }
        let parsed = parse_file(&p);
        for item in &parsed.items {
            if let Item::Impl(item_impl) = item {
                if !carries_object_attribute(item_impl) {
                    continue;
                }
                let Some(name) = impl_target_name(item_impl) else {
                    continue;
                };
                all_targets.insert(name.clone());
                if !allowed.contains(name.as_str()) {
                    offenders.push(Offender {
                        target: name,
                        file: p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("<unknown>")
                            .to_string(),
                    });
                }
            }
        }
    }

    assert!(
        !all_targets.is_empty(),
        "no `#[Object]` impl blocks found under {} — the test parser is broken \
         or the schema source layout changed",
        src_dir.display()
    );

    assert!(
        offenders.is_empty(),
        "projection-schema v5 invariant.schema_is_derived_shell VIOLATION:\n\
         the following hand-written `#[Object]` impl blocks are NOT in the \
         documented carve-out allowlist:\n\n{}\n\n\
         To fix: either (a) migrate the resolver to \
         `register_catalog_entries!`-emitted form per `invariant.schema_is_derived_shell`, \
         or (b) if the impl is a deliberate carve-out the macro cannot yet \
         emit, add the target type to `ALLOWED_HAND_WRITTEN_OBJECT_TARGETS` \
         in `schema/tests/no_hand_written_object_outside_carveouts.rs` with \
         an inline doc-comment naming the specific macro limitation it \
         bridges (per `invariant.schema_is_derived_shell` \"each pass-through \
         resolver MUST be documented inline\").",
        offenders
            .iter()
            .map(|o| format!("  - `impl {}` in `schema/src/{}`", o.target, o.file))
            .collect::<Vec<_>>()
            .join("\n")
    );
}

// ── Fixture-based unit tests for the parser ─────────────────────────────────

#[test]
fn parser_recognizes_short_form_object_attribute() {
    // The schema uses `#[Object]` (short form via `use async_graphql::Object`),
    // not the fully-qualified `#[async_graphql::Object]`. The parser must
    // match both.
    let src = r#"
        #[Object]
        impl Foo { async fn x(&self) -> i32 { 0 } }
    "#;
    let parsed: File = syn::parse_str(src).expect("fixture parses");
    let mut targets: Vec<String> = Vec::new();
    for item in &parsed.items {
        if let Item::Impl(ii) = item {
            if carries_object_attribute(ii) {
                if let Some(n) = impl_target_name(ii) {
                    targets.push(n);
                }
            }
        }
    }
    assert_eq!(targets, vec!["Foo".to_string()]);
}

#[test]
fn parser_skips_simple_object_derive() {
    // `#[derive(SimpleObject)]` is a derive macro on a struct, not an
    // impl-level attribute. The parser MUST NOT flag these — they're
    // the project's preferred way to declare a record-shaped GraphQL
    // type and are documented as the carve-out in `invariant.schema_is_derived_shell`.
    let src = r#"
        #[derive(SimpleObject, Clone, Debug)]
        pub struct InboundFileGroup { pub file: String }
    "#;
    let parsed: File = syn::parse_str(src).expect("fixture parses");
    for item in &parsed.items {
        if let Item::Impl(ii) = item {
            assert!(
                !carries_object_attribute(ii),
                "derive(SimpleObject) must not be flagged as a hand-written `#[Object]`"
            );
        }
    }
}

#[test]
fn parser_skips_async_graphql_object_on_trait_impls() {
    // `impl SomeTrait for X { ... }` is not an inherent impl. The
    // `#[Object]` attribute applies only to inherent impls; trait impls
    // carry separate semantics. The parser short-circuits on `trait_`.
    let src = r#"
        impl From<Foo> for Bar { fn from(_: Foo) -> Bar { Bar } }
    "#;
    let parsed: File = syn::parse_str(src).expect("fixture parses");
    for item in &parsed.items {
        if let Item::Impl(ii) = item {
            assert!(
                impl_target_name(ii).is_none(),
                "trait impls must not surface a target name for the carve-out check"
            );
        }
    }
}

#[test]
fn fixture_detects_offending_impl_outside_allowlist() {
    // A hand-written `#[Object]` impl on a type not in the allowlist
    // must produce an Offender record. The fixture mirrors what the
    // walk would record if a new violation appeared in production.
    let src = r#"
        #[Object]
        impl SomeRogueResolver { async fn x(&self) -> i32 { 0 } }
    "#;
    let parsed: File = syn::parse_str(src).expect("fixture parses");
    let allowed: BTreeSet<&str> = ALLOWED_HAND_WRITTEN_OBJECT_TARGETS
        .iter()
        .copied()
        .collect();
    let mut offenders: Vec<Offender> = Vec::new();
    for item in &parsed.items {
        if let Item::Impl(ii) = item {
            if !carries_object_attribute(ii) {
                continue;
            }
            let Some(name) = impl_target_name(ii) else {
                continue;
            };
            if !allowed.contains(name.as_str()) {
                offenders.push(Offender {
                    target: name,
                    file: "<fixture>".to_string(),
                });
            }
        }
    }
    assert_eq!(offenders.len(), 1);
    assert_eq!(offenders[0].target, "SomeRogueResolver");
}
