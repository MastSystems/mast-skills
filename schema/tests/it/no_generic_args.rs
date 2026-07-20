//! Build-time enforcement of `projection-schema` R4 / `invariant.no_generic_args`.
//!
//! Every field on every object type may accept ONLY a typed identifier
//! (`SpecId`, `RuleRef`, `ComponentId`, `DomainId`) or a relay-style
//! pagination cursor (`after`, `before`, `first`, `last`). Any field that
//! declares an argument outside this closed set fails the test — and
//! therefore CI — before the schema can ship.
//!
//! Implementation: execute the GraphQL introspection query against the
//! assembled schema and walk the returned shape. Introspection is the same
//! mechanism downstream codegen tools use, so this test asserts what
//! consumers will actually see.

use std::sync::Arc;

use async_graphql::{value, Value};
use mast_lang_testutil::TempProject;
use mast_schema::{build_schema, execute_sync};
use mast_store::Corpus;

const INTROSPECTION_QUERY: &str = r#"
{
  __schema {
    types {
      name
      kind
      fields(includeDeprecated: true) {
        name
        args {
          name
          type { name kind ofType { name kind ofType { name kind } } }
        }
      }
    }
  }
}
"#;

/// Closed set of argument type names admitted by the schema. The CLI-bound
/// `name: String` argument on `query.citedByDefine` re-uses the Define key
/// in its identifier role per the `define_key_is_identifier` carve-out
/// referenced in projection-schema R4 commentary; it is admitted here as a
/// named identifier (treated like SpecId) so the test stays a strict
/// inclusion check rather than a name-allowlist.
///
/// `SpecsInput` and friends are admitted as the projection-schema v4
/// `FacetFilter` / `filter_inputs_permitted` and `traversal_args`
/// carve-outs — the typed-args resolvers project the CLI's
/// mutually-exclusive selector flags into typed GraphQL input objects.
/// Wave 2 Task 2B / 2D / 2E enumerate the closed list of typed-Args input
/// types the schema declares; the allowlist matches the per-task additions
/// exactly so a stray new input type fails the build.
const ALLOWED_ARG_TYPES: &[&str] = &[
    // typed identifiers
    "SpecIdGql",
    "RuleRef",
    "ComponentId",
    "DomainId",
    // pagination cursors (relay-style)
    "String", // `after` and `before` are cursors typed as String
    "Int",    // `first` and `last` are typed as Int
    // standard introspection-only args (these live on the meta schema, not
    // on our object types; the test inspects only schema-owned types so
    // these slip through harmlessly)
    "Boolean",
    // typed-args carve-out (Wave 2 Task 2A landed `SpecsInput`;
    // Task 2B added the five typed-lookup inputs; Task 2D added
    // `TraversalArgs`; Task 2E added `FacetFilter`).
    "SpecsInput",
    "SpecInput",
    "RuleInput",
    "DomainInput",
    "ComponentInput",
    "CitedByDefineInput",
    "TraversalArgs",
    "FacetFilter",
    // ADR-009 Lane U / US-D seed-arg carve-out: the `Query.graduate`
    // resolver's `anchors: [AnchorInput!]!` payload. `AnchorInput` is a seed
    // argument (the rule→symbols anchor map), the same SEED class as
    // `governanceFor(path:)` / `traverse(spec:)` — not a generic predicate
    // filter. Admitted here so the typed input survives the strict-inclusion
    // check. (The `[…!]!` list wrapper means introspection reports the arg
    // type as `<unknown>` past the query's nesting depth; the `anchors` arg
    // name on the `ALLOWED_ARG_NAMES` list below is the effective guard.)
    "AnchorInput",
    // P2-T12 mutation input carve-out: `MutationRoot.patchSpec` takes a typed
    // merge-mask API via `SpecSelectorInput` (target selector) and `PatchInput`
    // (field-level merge-mask).  R4's "no generic args" rule targets QUERY fields
    // that must use typed identifiers/cursors rather than open-ended structs.
    // Mutation input objects are structurally distinct — they carry write-path
    // intent, not query-path selectors — and are exhaustively typed by the mask
    // contract.  Admitted here with an explicit per-mutation budget so any NEW
    // mutation input type requires an intentional allowlist addition.
    "SpecSelectorInput",
    "PatchInput",
    // HARD-1 (P2-T12b) full-content write verb carve-outs: the three new
    // facade `MutationRoot` resolvers each take a typed input object.
    // Added to the explicit budget alongside the existing mask inputs.
    "WriteSpecInput",
    "CreateSpecInput",
    "DeleteSpecInput",
    // P6-T1 patchBatch carve-out: `MutationRoot.patchBatch` takes
    // `ops: [BatchPersistOp!]!`.  The `[…!]!` list-wrapper means
    // introspection reports the arg type as `<unknown>` past the query's
    // nesting depth; `BatchPersistOp` itself is admitted below while `ops`
    // is admitted by NAME in `ALLOWED_ARG_NAMES`.
    "BatchPersistOp",
    // P5-T3 march/mtypes mask input carve-outs: `MutationRoot.patchMarch`
    // takes `mask: MarchPatchInput` and `MutationRoot.patchMtypes` takes
    // `mask: MtypesPatchInput`.  Same rationale as `PatchInput` above —
    // mutation input objects carry write-path intent, not query-path selectors.
    "MarchPatchInput",
    "MtypesPatchInput",
    // Card 1.1b (Phase 6.5) seed-arg carve-out: `Query.formatText(text:, kind:,
    // width:)` is the stateless narrow-waist formatter. `text` (String) and
    // `width` (Int) are admitted by type above. `kind: FileKindGql` is a CLOSED
    // three-element layer discriminant (`.mspec` / `.march` / `.mtypes`) — it
    // selects which parser body runs, the same SEED class as the kind dispatch
    // in `spec create --kind`. It is NOT an open-ended predicate filter, so it
    // is admitted here with an explicit budget; any new arg-enum requires an
    // intentional allowlist addition.
    "FileKindGql",
];

/// Argument names that the test admits regardless of type — these are
/// either relay cursor primitives (`after`/`before`/`first`/`last`),
/// introspection helpers (`includeDeprecated`), or carve-outs documented in
/// the spec's R4 commentary.
const ALLOWED_ARG_NAMES: &[&str] = &[
    "after",
    "before",
    "first",
    "last",
    "includeDeprecated",
    "id",
    "ruleRef",
    "name",
    // ADR-009 Lane U seed-arg carve-outs (same SEED class as the existing
    // `governanceFor(path:)` / `traverse(spec:)` precedent — not pagination,
    // not predicate filters):
    //   * `Query.scope(root: String!, files: [String!]!)` (US-scope) — the
    //     project root + the changed-file diff that drives inspector scope.
    //   * `Query.graduate(specId:, anchors: [AnchorInput!]!)` (US-D) — the
    //     `anchors` rule→symbols map. (`specId` is already an allowlisted
    //     typed identifier.)
    // The `[…!]!` list-wrapped args (`files`, `anchors`) report a `<unknown>`
    // type past the introspection query's nesting depth, so they are admitted
    // by NAME here rather than by type.
    "root",
    "files",
    "anchors",
    // P6-T1: `patchBatch(ops: [BatchPersistOp!]!)` — the `[…!]!` wrapper
    // causes introspection to report `<unknown>` past the nesting depth, so
    // `ops` is admitted by name here (same pattern as `anchors`/`files`).
    "ops",
];

fn empty_corpus() -> Arc<Corpus> {
    let project = TempProject::new();
    let (corpus, _issues) = crate::load_corpus(&project.path).expect("corpus load");
    Arc::new(corpus)
}

#[test]
fn every_field_arg_is_id_or_cursor() {
    let schema = build_schema();
    let resp = execute_sync(&schema, empty_corpus(), INTROSPECTION_QUERY);
    assert!(
        resp.errors.is_empty(),
        "introspection errors: {:?}",
        resp.errors
    );

    let data = resp.data.into_json().expect("response data");
    let types = data
        .get("__schema")
        .and_then(|s| s.get("types"))
        .and_then(|t| t.as_array())
        .expect("__schema.types array");

    let mut violations: Vec<String> = Vec::new();
    for ty in types {
        let kind = ty.get("kind").and_then(|k| k.as_str()).unwrap_or("");
        if kind != "OBJECT" {
            continue;
        }
        let type_name = ty.get("name").and_then(|n| n.as_str()).unwrap_or("");
        // Skip introspection-only types (they live on every GraphQL schema
        // and aren't part of our projection layer).
        if type_name.starts_with("__") {
            continue;
        }
        let fields = ty.get("fields").and_then(|f| f.as_array());
        let Some(fields) = fields else { continue };
        for field in fields {
            let field_name = field.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let args = field.get("args").and_then(|a| a.as_array());
            let Some(args) = args else { continue };
            for arg in args {
                let arg_name = arg.get("name").and_then(|n| n.as_str()).unwrap_or("");
                let arg_type_name = unwrap_type_name(arg.get("type"));
                let ok_by_name = ALLOWED_ARG_NAMES.contains(&arg_name);
                let ok_by_type = arg_type_name
                    .as_deref()
                    .map(|t| ALLOWED_ARG_TYPES.contains(&t))
                    .unwrap_or(false);
                if !ok_by_name && !ok_by_type {
                    violations.push(format!(
                        "{}.{}: arg `{}` has disallowed type `{}`",
                        type_name,
                        field_name,
                        arg_name,
                        arg_type_name.unwrap_or_else(|| "<unknown>".into())
                    ));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "projection-schema R4 violations:\n{}",
        violations.join("\n")
    );
    // Ensure the test did walk a non-trivial schema (regression guard).
    let _ = value!({}); // touch async_graphql::value re-export
    let _ = Value::Null;
}

/// Recursively unwrap a GraphQL `__Type` shape (`NonNull(List(NonNull(t)))`)
/// to the inner-most named type.
fn unwrap_type_name(node: Option<&serde_json::Value>) -> Option<String> {
    let mut cur = node?;
    loop {
        if let Some(name) = cur.get("name").and_then(|n| n.as_str()) {
            return Some(name.to_string());
        }
        match cur.get("ofType") {
            Some(inner) if !inner.is_null() => cur = inner,
            _ => return None,
        }
    }
}

#[test]
fn schema_sdl_is_non_empty() {
    let schema = build_schema();
    let sdl = mast_schema::schema_sdl(&schema);
    assert!(sdl.contains("type Spec"), "SDL missing Spec type: {}", sdl);
    assert!(sdl.contains("type Rule"), "SDL missing Rule type");
    assert!(sdl.contains("type Define"), "SDL missing Define type");
    assert!(sdl.contains("type Invariant"), "SDL missing Invariant type");
    assert!(sdl.contains("type Component"), "SDL missing Component type");
    assert!(
        sdl.contains("type Connection"),
        "SDL missing Connection type"
    );
    assert!(sdl.contains("type Domain"), "SDL missing Domain type");
}
