#![forbid(unsafe_code)]

//! Lockfile-freshness gate: every workspace-member `[[package]]` entry in the
//! committed `Cargo.lock` must record `[workspace.package].version`.
//!
//! release-please bumps `[workspace.package].version` (via `extra-files` in
//! `release-please-config.json`) but does not regenerate `Cargo.lock`, and the
//! bazel build ignores the lockfile entirely — so without this gate a stale
//! lock lands silently on `main` and surfaces only as phantom churn on the
//! first local `cargo` run. A pure TOML comparison (no cargo resolution, no
//! git, no network) closes that gap on BOTH surfaces:
//!
//! - `bazel test //...` via the `:lockfile` target in this crate's
//!   `BUILD.bazel`, which mounts the COMMITTED `//:Cargo.toml` +
//!   `//:Cargo.lock` as immutable runfiles — the CI `test` step in
//!   `cloudbuild.yaml`. This is the enforcing arm: a stale committed lock
//!   fails here.
//! - `cargo test --workspace` (and the lefthook pre-push hook) — note cargo
//!   auto-resyncs the working-tree lock to the manifest before tests run, so
//!   this arm self-HEALS rather than fails: the drift shows up as a modified
//!   `Cargo.lock` to commit, not a red test.
//!
//! On drift: run `cargo update --workspace` and commit `Cargo.lock`.

use std::path::PathBuf;

use mast_parity_cargo_bazel::{check_lockfile_at, find_workspace_root};

/// Dual-mode workspace-root lookup, mirroring
/// `mast_lang_testutil::workspace_root` (this crate deliberately has no
/// first-party deps, so the two-arm lookup is inlined here).
fn workspace_root() -> PathBuf {
    // Bazel: `data = [...]` files are mounted under `$TEST_SRCDIR/_main/`.
    if let Ok(srcdir) = std::env::var("TEST_SRCDIR") {
        let main = PathBuf::from(srcdir).join("_main");
        if main.exists() {
            return main;
        }
    }
    // Cargo: walk up from this crate's manifest dir.
    find_workspace_root(&PathBuf::from(env!("CARGO_MANIFEST_DIR"))).expect("workspace root")
}

#[test]
fn cargo_lock_matches_workspace_version() {
    let drifts = check_lockfile_at(&workspace_root()).expect("check lockfile");
    let rendered: Vec<String> = drifts.iter().map(ToString::to_string).collect();
    assert!(
        drifts.is_empty(),
        "Cargo.lock is stale relative to [workspace.package].version:\n  {}\n\n\
         fix: run `cargo update --workspace` and commit Cargo.lock",
        rendered.join("\n  ")
    );
}
