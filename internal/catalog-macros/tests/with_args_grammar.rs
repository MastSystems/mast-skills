//! Compile-test for the Phase 7 `with_args` grammar in
//! `register_catalog_entries!`.
//!
//! The macro emits resolver bodies that pull a `Corpus` out of the
//! async-graphql context via `ctx.data_unchecked::<Arc<mast_store::Corpus>>()`.
//! To exercise the macro without pulling in `mast-store` (which would create
//! a dev-dep cycle), this test declares its own `mast_store` shim module
//! whose `Corpus` is a unit struct. The `CatalogEntry::Corpus` associated
//! type for the fixture entries binds to that shim.
//!
//! The test exercises three things:
//!
//! 1. The macro accepts the new `with_args(InputName) -> ArgsType { fields }`
//!    grammar.
//! 2. The emitted `InputObject` derives correctly (presence of the type and
//!    its fields verified by the schema constructor).
//! 3. The emitted `From<InputName> for ArgsType` impl is callable and
//!    performs the documented per-field `.into()` (or `.map(Into::into)` for
//!    `Option<T>`) projection.
//! 4. The Phase 6 no-args grammar still compiles unchanged (backward-compat).

use std::sync::Arc;

use async_graphql::{EmptyMutation, EmptySubscription, Request, Schema};
use mast_internal_catalog_core::{CatalogEntry, SchemaField};
use mast_internal_catalog_macros::register_catalog_entries;

// Shim `mast_store` module so the macro's hardcoded
// `::mast_store::Corpus` resolves under the test crate.
mod mast_store {
    #[derive(Default)]
    pub struct Corpus {
        pub specs: Vec<String>,
    }
}

// ─── Args + entry fixtures ────────────────────────────────────────────────────

#[derive(Debug, Default, Clone)]
pub struct SpecsArgs {
    pub status: Option<String>,
    pub file: Option<String>,
}

pub struct Specs;

impl CatalogEntry for Specs {
    type Parent = ();
    type Args = SpecsArgs;
    type Output = Vec<String>;
    type GqlOutput = Vec<String>;
    type Corpus = mast_store::Corpus;

    fn read(corpus: &mast_store::Corpus, _parent: &(), args: &SpecsArgs) -> Vec<String> {
        let prefix = args.file.as_deref().unwrap_or("");
        corpus
            .specs
            .iter()
            .filter(|s| s.starts_with(prefix))
            .cloned()
            .collect()
    }
}

impl SchemaField for Specs {}

#[derive(Debug, Clone, Default)]
pub struct SpecArgs {
    pub id: String,
}

pub struct Spec;

impl CatalogEntry for Spec {
    type Parent = ();
    type Args = SpecArgs;
    type Output = Option<String>;
    type GqlOutput = Option<String>;
    type Corpus = mast_store::Corpus;

    fn read(corpus: &mast_store::Corpus, _parent: &(), args: &SpecArgs) -> Option<String> {
        corpus.specs.iter().find(|s| **s == args.id).cloned()
    }
}

impl SchemaField for Spec {}

// A no-args catalog entry exercising the Phase 6 grammar untouched.
pub struct AllSpecs;

impl CatalogEntry for AllSpecs {
    type Parent = ();
    type Args = ();
    type Output = Vec<String>;
    type GqlOutput = Vec<String>;
    type Corpus = mast_store::Corpus;

    fn read(corpus: &mast_store::Corpus, _parent: &(), _args: &()) -> Vec<String> {
        corpus.specs.clone()
    }
}

impl SchemaField for AllSpecs {}

// ─── Schema scaffolding ───────────────────────────────────────────────────────

pub struct QueryRoot;

register_catalog_entries! {
    root_impl QueryRoot {
        // Phase 6 — no-args form, unchanged.
        crate::AllSpecs => all_specs: Vec<String>,
        // Phase 7 — typed args, Vec output, mandatory args.
        crate::Specs with_args(SpecsInput) -> crate::SpecsArgs {
            status: Option<String>,
            file: Option<String>,
        } => specs: Vec<String>,
        // Phase 7 — typed args, Option output, optional args (defaults).
        crate::Spec with_args_optional(SpecInput) -> crate::SpecArgs {
            id: String,
        } => spec: Option<String>,
    }
}

// ─── Tests ────────────────────────────────────────────────────────────────────

fn corpus_with(specs: Vec<&str>) -> Arc<mast_store::Corpus> {
    Arc::new(mast_store::Corpus {
        specs: specs.into_iter().map(String::from).collect(),
    })
}

fn build_schema() -> Schema<QueryRoot, EmptyMutation, EmptySubscription> {
    Schema::build(QueryRoot, EmptyMutation, EmptySubscription).finish()
}

async fn exec(query: &str, corpus: Arc<mast_store::Corpus>) -> async_graphql::Response {
    build_schema()
        .execute(Request::new(query).data(corpus))
        .await
}

#[test]
fn from_impl_projects_each_field_via_into() {
    // The `From<SpecsInput> for SpecsArgs` impl emitted by the macro should
    // move each field across — `Option<String>` maps to `Option<String>`
    // via the identity `Into` impl.
    let input = SpecsInput {
        status: Some("active".to_string()),
        file: Some("lang.mspec".to_string()),
    };
    let args: SpecsArgs = input.into();
    assert_eq!(args.status.as_deref(), Some("active"));
    assert_eq!(args.file.as_deref(), Some("lang.mspec"));
}

#[test]
fn phase6_no_args_still_runs() {
    let corpus = corpus_with(vec!["a", "b", "c"]);
    let resp = futures_lite::future::block_on(exec("{ allSpecs }", corpus));
    let data: serde_json::Value = serde_json::to_value(resp.data.into_json().unwrap()).unwrap();
    let got: Vec<&str> = data["allSpecs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(got, vec!["a", "b", "c"]);
}

#[test]
fn typed_args_vec_output_threads_input_to_args() {
    let corpus = corpus_with(vec!["lang-ast", "lang-lexer", "store"]);
    let resp = futures_lite::future::block_on(exec(r#"{ specs(args: { file: "lang" }) }"#, corpus));
    let data = resp.data.into_json().unwrap();
    assert_eq!(
        data["specs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect::<Vec<_>>(),
        vec!["lang-ast", "lang-lexer"]
    );
}

#[test]
fn typed_args_optional_arglist_defaults() {
    // `with_args_optional` makes the GraphQL argument nullable; omitting it
    // falls back to `<ArgsType>::default()`.
    let corpus = corpus_with(vec!["foo"]);
    let resp = futures_lite::future::block_on(exec("{ spec }", corpus));
    let data = resp.data.into_json().unwrap();
    // Default `SpecArgs { id: "" }` finds no spec.
    assert!(data["spec"].is_null());
}

#[test]
fn typed_args_option_output_threads_input_to_args() {
    let corpus = corpus_with(vec!["foo", "bar"]);
    let resp = futures_lite::future::block_on(exec(r#"{ spec(args: { id: "bar" }) }"#, corpus));
    let data = resp.data.into_json().unwrap();
    assert_eq!(data["spec"].as_str().unwrap(), "bar");
}

#[test]
fn sdl_declares_input_object_type() {
    let sdl = build_schema().sdl();
    assert!(
        sdl.contains("input SpecsInput"),
        "SDL should declare SpecsInput input type: {sdl}"
    );
    assert!(
        sdl.contains("input SpecInput"),
        "SDL should declare SpecInput input type: {sdl}"
    );
    // Field name should be on the QueryRoot with an `args` argument.
    assert!(
        sdl.contains("specs(args: SpecsInput!)"),
        "specs field should accept required SpecsInput arg: {sdl}"
    );
    // Optional variant should be nullable.
    assert!(
        sdl.contains("spec(args: SpecInput)"),
        "spec field should accept optional SpecInput arg: {sdl}"
    );
}
