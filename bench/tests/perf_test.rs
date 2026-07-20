use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

// Wall-time benchmark for R33: measures `mast lint check specs/` for the
// Rust binary and asserts it completes in well under the loose perf floor.
//
// Pre-cutover this test compared rust vs Go oracle (≤2x). After Go deletion
// the absolute floor (500ms median over 5 runs) is what remains — the
// 28ms-on-this-machine baseline gives a ~17x safety margin, comfortably
// catching catastrophic regressions while not being flaky in CI.

const RUNS: usize = 5;
const PERF_FLOOR_MS: u128 = 500;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap() // bench -> repo root
        .to_path_buf()
}

fn find_rust_binary(root: &Path) -> Option<PathBuf> {
    for profile in ["release", "debug"] {
        let bin = root.join("target").join(profile).join("mast");
        if bin.exists() {
            return Some(bin);
        }
    }
    None
}

fn time_once(bin: &Path, args: &[&str], cwd: &Path) -> u128 {
    let start = Instant::now();
    Command::new(bin)
        .args(args)
        .current_dir(cwd)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap_or_else(|e| panic!("failed to run {:?}: {}", bin, e));
    start.elapsed().as_millis()
}

fn median_ms(bin: &Path, args: &[&str], cwd: &Path, runs: usize) -> u128 {
    let mut times: Vec<u128> = (0..runs).map(|_| time_once(bin, args, cwd)).collect();
    times.sort_unstable();
    times[runs / 2]
}

#[test]
fn perf_floor_lint_check() {
    let root = repo_root();

    let rust_bin = match find_rust_binary(&root) {
        Some(b) => b,
        None => {
            eprintln!("skip: mast binary not found in target/release or target/debug");
            return;
        }
    };

    let specs = root.join("specs");
    let specs_str = specs.to_str().expect("UTF-8 path");
    let args: &[&str] = &["lint", "check", specs_str];

    // warm-up (not measured)
    time_once(&rust_bin, args, &root);

    let rust_ms = median_ms(&rust_bin, args, &root, RUNS);

    println!("rust (mast):       {}ms (median of {})", rust_ms, RUNS);
    println!("perf floor:        {}ms", PERF_FLOOR_MS);

    assert!(
        rust_ms <= PERF_FLOOR_MS,
        "Rust {}ms > {}ms perf floor — investigate regression",
        rust_ms,
        PERF_FLOOR_MS,
    );
}
