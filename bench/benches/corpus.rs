// Corpus discovery + load benches plus the end-to-end binary timing.
//
// Three benches:
//   - corpus_discovery — index::discover() walker over specs/
//   - corpus_load_to_store — lint::load() returning (SpecGraph, Vec<Result>),
//     covers per-file parse + linker scaffolding
//   - cli_lint_check_binary — out-of-process `mast lint check specs/`,
//     the user-visible end-to-end measurement that includes process
//     startup. Higher threshold (15%) on the gate side because cold-cache
//     and runner-jitter noise dominate the small process-startup cost.

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use mast_index::discover;
use mast_lint::load;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn specs_dir() -> String {
    repo_root().join("specs").to_string_lossy().into_owned()
}

fn corpus_discovery(c: &mut Criterion) {
    let dir = specs_dir();
    c.bench_function("corpus_discovery", |b| {
        b.iter(|| {
            let paths = discover(black_box(&dir)).expect("discover");
            black_box(paths);
        })
    });
}

fn corpus_load_to_store(c: &mut Criterion) {
    let dir = specs_dir();
    c.bench_function("corpus_load_to_store", |b| {
        b.iter(|| {
            let (graph, findings) = load(black_box(&dir));
            black_box((graph, findings));
        })
    });
}

fn cli_lint_check_binary(c: &mut Criterion) {
    // Skip when the release binary is missing — otherwise the bench
    // would silently re-time `bash: command not found`. The release
    // binary is what CI uses; debug builds are off the hot path.
    let root = repo_root();
    let bin = root.join("target/release/mast");
    if !bin.exists() {
        eprintln!(
            "skip cli_lint_check_binary: {} not found (run `cargo build --release -p mast`)",
            bin.display()
        );
        return;
    }
    let specs = root.join("specs");
    let specs_str = specs.to_string_lossy().into_owned();
    let mut group = c.benchmark_group("cli_lint_check_binary");
    // Process-startup-included bench; 50 samples balances noise vs.
    // total wall-clock budget for this group (~10-15s).
    group.sample_size(50);
    group.bench_function("cli_lint_check_binary", |b| {
        b.iter(|| {
            let status = Command::new(&bin)
                .args(["lint", "check", &specs_str])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .expect("spawn mast");
            black_box(status);
        })
    });
    group.finish();
}

criterion_group!(
    benches,
    corpus_discovery,
    corpus_load_to_store,
    cli_lint_check_binary
);
criterion_main!(benches);
