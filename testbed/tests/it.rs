//! Consolidated integration-test entry point for `mast-testbed` — the ONE
//! integration-test binary the crate ships (onboarding-testbed R11
//! `single_test_binary`, mirroring `cli/tests/it.rs`).
//!
//! Every test here drives the **real compiled `mast` binary** as a
//! subprocess against a synthesized foreign host repository (R7). When no
//! binary is built the tests print a `skip:` line and pass, matching the
//! perf-floor harness convention (R7 `graceful_skip`).

use std::path::Path;

use mast_lang_testutil::TempProject;
use mast_testbed::{run_scenario, synthesize_into, Phase, ProbeRunner, Scenario, SubprocessRunner};

fn locate_or_skip(test: &str) -> Option<SubprocessRunner> {
    match SubprocessRunner::locate() {
        Ok(r) => Some(r),
        Err(e) => {
            eprintln!("skip: {test}: {e}");
            None
        }
    }
}

/// The headline guarantee: a full 72-cell sweep over the phase ladder yields
/// zero findings on golden seeds — the real binary onboards a foreign repo
/// exactly as the expectation matrix pins, at every phase (R2, R6, R7).
#[test]
fn full_sweep_matches_the_matrix_on_golden_seeds() {
    let Some(runner) = locate_or_skip("full_sweep_matches_the_matrix_on_golden_seeds") else {
        return;
    };
    for seed in [1u64, 2, 3] {
        let report = run_scenario(seed, &runner).expect("scenario run");
        assert_eq!(report.evaluations.len(), 72, "seed {seed}: sweep not total");
        assert!(
            report.findings.is_empty(),
            "seed {seed}: findings against the real binary:\n{}",
            report.to_json_pretty()
        );
    }
}

/// Invariant I2 `deterministic`: replaying a seed reproduces the transcript
/// byte-for-byte (up to the temp-root prefix, which reports normalize away).
#[test]
fn same_seed_replays_to_an_identical_transcript() {
    let Some(runner) = locate_or_skip("same_seed_replays_to_an_identical_transcript") else {
        return;
    };
    let a = run_scenario(7, &runner).expect("first run");
    let b = run_scenario(7, &runner).expect("second run");
    assert_eq!(a.to_json(), b.to_json());
}

/// Out-of-catalog onboarding flow: the synthesized repo is a viable target
/// for `mast doctor` — bare classifies as P0, and a fully linked corpus
/// classifies as P7 (the doctor and the testbed share the Phase ladder via
/// `mast-internal-onboarding-core`; R9 `single_source`).
#[test]
fn doctor_walks_the_synthesized_repo() {
    let Some(runner) = locate_or_skip("doctor_walks_the_synthesized_repo") else {
        return;
    };
    let scenario = Scenario::from_seed(4);

    let doctor_first_line = |root: &Path| -> String {
        let out = std::process::Command::new(runner.binary())
            .arg("doctor")
            .current_dir(root)
            .output()
            .expect("doctor runs");
        assert!(out.status.success(), "doctor exits 0");
        String::from_utf8(out.stdout)
            .expect("utf8")
            .lines()
            .next()
            .unwrap_or_default()
            .to_string()
    };

    let bare = TempProject::new();
    std::fs::remove_file(Path::new(&bare.path).join("mast.toml")).expect("unseed");
    synthesize_into(&scenario, Path::new(&bare.path), Phase::Bare, None).expect("bare synth");
    assert_eq!(
        doctor_first_line(Path::new(&bare.path)),
        "mast doctor: phase P0 (Bare)"
    );

    let linked = TempProject::new();
    std::fs::remove_file(Path::new(&linked.path).join("mast.toml")).expect("unseed");
    synthesize_into(
        &scenario,
        Path::new(&linked.path),
        Phase::Linked,
        Some(&runner as &dyn ProbeRunner),
    )
    .expect("linked synth");
    assert_eq!(
        doctor_first_line(Path::new(&linked.path)),
        "mast doctor: phase P7 (Linked)"
    );
}

/// R2 `foreign_repo` + invariant I1 `sandboxed`: the harness runs entirely
/// under its own temp roots and never reads or mutates the mast-spec
/// working-tree corpus — staged hosts carry none of this workspace's specs.
#[test]
fn synthesized_host_is_foreign_and_sandboxed() {
    let Some(runner) = locate_or_skip("synthesized_host_is_foreign_and_sandboxed") else {
        return;
    };
    let scenario = Scenario::from_seed(9);
    let host = TempProject::new();
    let root = Path::new(&host.path);
    std::fs::remove_file(root.join("mast.toml")).expect("unseed");
    synthesize_into(
        &scenario,
        root,
        Phase::Linked,
        Some(&runner as &dyn ProbeRunner),
    )
    .expect("synth");

    // The staged corpus is the scenario's generated content, not this
    // repository's: none of mast-spec's own spec ids may appear.
    let staged: Vec<String> = std::fs::read_dir(root.join("specs"))
        .expect("specs dir")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    for foreign_marker in ["core.mspec", "cli-api-contract.mspec", "data-plane.mspec"] {
        assert!(
            !staged.contains(&foreign_marker.to_string()),
            "host repo leaked a mast-spec corpus file: {foreign_marker}"
        );
    }
    // And the host root sits under the OS temp dir, not under the workspace.
    // Canonicalize both sides: on macOS `temp_dir()` returns the `/var/...`
    // symlink while the host root is already resolved to `/private/var/...`.
    let temp = std::env::temp_dir()
        .canonicalize()
        .expect("canonicalize temp dir");
    let root = root.canonicalize().expect("canonicalize host root");
    assert!(
        root.starts_with(&temp),
        "host root {} escaped the temp dir {}",
        root.display(),
        temp.display()
    );
}
