//! Drift gate: the committed `schema.graphql` SDL at the workspace root
//! must byte-match what `mast internal schema-dump` would emit.
//!
//! This replaces the bash `schema-dump | diff - schema.graphql` block in
//! `cloudbuild.yaml`. Running the check as a `rust_test` keeps it inside
//! the single fastbuild `bazel test //...` action graph -- it reuses the
//! already-compiled `mast-schema` rlib rather than forcing a second
//! (exec-config) compile of the `mast` binary's `async-graphql` closure.
//!
//! The expected bytes mirror `cmd/mast/src/schema_dump.rs::run_schema_dump`
//! exactly: `schema_sdl(build_schema())` plus the trailing-newline
//! normalization that subcommand applies before writing to stdout.
//!
//! On drift, regenerate and commit:
//!   mast internal schema-dump > schema.graphql

use std::fs;

use mast_lang_testutil::workspace_root;

#[test]
fn committed_schema_graphql_matches_dump() {
    let schema = mast_schema::build_schema();
    let mut expected = mast_schema::schema_sdl(&schema);
    if !expected.ends_with('\n') {
        expected.push('\n');
    }

    let path = workspace_root().join("schema.graphql");
    let committed =
        fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {}: {e}", path.display()));

    assert_eq!(
        committed, expected,
        "schema.graphql is stale -- run `mast internal schema-dump > schema.graphql` and commit"
    );
}
