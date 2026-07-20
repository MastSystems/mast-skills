#![forbid(unsafe_code)]

//! Integration gate: the committed `mise.toml` must equal what the generator
//! produces from the current `MODULE.bazel` + `web/package.json`.
//!
//! Runs under `cargo test --workspace`; the CI equivalent is
//! `bazel run //tools/gen-mise` (default `--check`, see `cloudbuild.yaml`).
//! This reads the committed source tree, so it is a Cargo-side gate by design
//! (a sandboxed `bazel test` cannot see the whole tree). The pure generation
//! logic is unit-tested in the library and runs under both.

use std::path::PathBuf;

use mast_tools_gen_mise::generate;

#[test]
fn committed_mise_toml_is_fresh() {
    // tools/gen-mise -> workspace root is two levels up.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("canonicalize workspace root");

    let module = std::fs::read_to_string(root.join("MODULE.bazel")).expect("read MODULE.bazel");
    let pkg = std::fs::read_to_string(root.join("web/package.json")).expect("read package.json");
    let want = generate(&module, &pkg).expect("generate mise.toml");
    let got = std::fs::read_to_string(root.join("mise.toml")).expect("read mise.toml");

    assert_eq!(
        got, want,
        "mise.toml is stale. Run:  bazel run //tools/gen-mise -- --write"
    );
}
