#![forbid(unsafe_code)]

//! Integration gate: the real workspace must be in cargo<->bazel first-party
//! dependency parity. Runs under `cargo test --workspace`; the equivalent CI
//! gate is `bazel run //parity/cargo-bazel:check` (see `cloudbuild.yaml`).
//!
//! This walks the committed source tree, so it is a Cargo-side gate by design
//! (a sandboxed `bazel test` cannot see the whole tree). The pure parsing /
//! comparison logic is unit-tested in the library and runs under both.

use std::path::PathBuf;

use mast_parity_cargo_bazel::{check_workspace, find_workspace_root};

#[test]
fn workspace_is_in_first_party_dep_parity() {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = find_workspace_root(&here).expect("workspace root");
    let report = check_workspace(&root).expect("check workspace");
    assert!(
        !report.has_drift(),
        "first-party dependency drift detected:\n\n{}",
        report.render()
    );
}
