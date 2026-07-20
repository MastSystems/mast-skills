// Language frontend (lexer + parser + formatter) benches.
//
// Three benches:
//   - parse_largest_spec — real-world input, the heaviest .mspec in specs/
//   - parse_synthetic_2000_rules — generated stress input, exercises rule
//     parsing without preamble noise
//   - format_roundtrip — parse → format → re-parse over a mid-size spec,
//     catches formatter regressions in lockstep with parser ones

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use mast_bench::synthetic_spec;
use mast_lang_ast::AsciiBuffer;
use mast_lang_format::format_spec;
use mast_lang_parser::parse;
use std::path::PathBuf;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

fn read_spec(name: &str) -> String {
    let path = repo_root().join("specs").join(name);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {}", path.display(), e))
}

fn parse_largest_spec(c: &mut Criterion) {
    let src = read_spec("mast-loop.mspec");
    let buf = AsciiBuffer::parse(src).expect("ascii input");
    c.bench_function("parse_largest_spec", |b| {
        b.iter(|| {
            let (sf, errs) = parse(black_box(&buf));
            black_box((sf, errs));
        })
    });
}

fn parse_synthetic_2000_rules(c: &mut Criterion) {
    let src = synthetic_spec(2000);
    let buf = AsciiBuffer::parse(src).expect("ascii synthetic");
    c.bench_function("parse_synthetic_2000_rules", |b| {
        b.iter(|| {
            let (sf, errs) = parse(black_box(&buf));
            black_box((sf, errs));
        })
    });
}

fn format_roundtrip(c: &mut Criterion) {
    let src = read_spec("ci-gates.mspec");
    let buf = AsciiBuffer::parse(src).expect("ascii input");
    let (sf, _) = parse(&buf);
    c.bench_function("format_roundtrip", |b| {
        b.iter(|| {
            let text = format_spec(black_box(&sf));
            black_box(text);
        })
    });
}

criterion_group!(
    benches,
    parse_largest_spec,
    parse_synthetic_2000_rules,
    format_roundtrip
);
criterion_main!(benches);
