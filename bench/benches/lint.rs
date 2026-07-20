// Per-file + cross-spec linter benches.
//
// Three benches:
//   - lint_single_file — per-file lint() on a mid-size spec
//   - link_corpus — cross-spec linker (link()) over the in-tree specs/
//   - check_full_corpus — end-to-end check() (lint+link) over specs/, the
//     in-process equivalent of `mast lint check specs/` minus the
//     binary-startup cost

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use mast_lang_ast::AsciiBuffer;
use mast_lang_parser::parse;
use mast_lint::{check, link, lint};
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn specs_dir() -> String {
    repo_root().join("specs").to_string_lossy().into_owned()
}

fn read_spec(name: &str) -> String {
    let path = repo_root().join("specs").join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {}", path.display(), e))
}

fn lint_single_file(c: &mut Criterion) {
    let raw = read_spec("ci-gates.mspec");
    let buf = AsciiBuffer::parse(raw).expect("ascii input");
    let (sf, _errs) = parse(&buf);
    c.bench_function("lint_single_file", |b| {
        b.iter(|| {
            let findings = lint(black_box(&sf));
            black_box(findings);
        })
    });
}

fn link_corpus(c: &mut Criterion) {
    let dir = specs_dir();
    c.bench_function("link_corpus", |b| {
        b.iter(|| {
            let graph = link(black_box(&dir));
            black_box(graph);
        })
    });
}

fn check_full_corpus(c: &mut Criterion) {
    let dir = specs_dir();
    // Smaller sample count: check() touches the whole corpus and is the
    // expensive bench. Default 100 samples would push the bench past
    // ~5s for this group alone.
    let mut group = c.benchmark_group("check_full_corpus_group");
    group.sample_size(20);
    group.bench_function("check_full_corpus", |b| {
        b.iter(|| {
            let findings = check(black_box(&dir), None);
            black_box(findings);
        })
    });
    group.finish();
}

criterion_group!(benches, lint_single_file, link_corpus, check_full_corpus);
criterion_main!(benches);
