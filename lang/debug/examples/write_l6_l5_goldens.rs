//! Dev helper: writes the `.sexp` goldens for the L6/L5/L7-imports fixtures
//! to `lang/debug/testdata/goldens/`. Run via
//! `cargo run --example write_l6_l5_goldens -p mast-lang-debug`.
//!
//! This is a one-shot generator — the goldens once written are checked into
//! source control and the `corpus_goldens` test guards them against drift.

use mast_lang_ast::{AsciiBuffer, FileKind};
use mast_lang_debug::dump;
use mast_lang_parser::parse_str;
use std::fs;
use std::path::PathBuf;

fn main() {
    let crate_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let goldens_dir = crate_dir.join("testdata/goldens");

    let cases: &[(&str, &str, FileKind)] = &[
        (
            "minimal.march.sexp",
            mast_lang_testutil::read_fixture("valid/minimal.march"),
            FileKind::March,
        ),
        (
            "full.march.sexp",
            mast_lang_testutil::read_fixture("valid/full.march"),
            FileKind::March,
        ),
        (
            "minimal.mtypes.sexp",
            mast_lang_testutil::read_fixture("valid/minimal.mtypes"),
            FileKind::MarchTypes,
        ),
        (
            "full.mtypes.sexp",
            mast_lang_testutil::read_fixture("valid/full.mtypes"),
            FileKind::MarchTypes,
        ),
        (
            "with-imports.mspec.sexp",
            mast_lang_testutil::read_fixture("valid/with-imports.mspec"),
            FileKind::Mspec,
        ),
    ];

    for (name, content, kind) in cases {
        let buf = AsciiBuffer::parse(content.to_string()).expect("golden fixture is ASCII");
        let (ast, errs) = parse_str(&buf, *kind);
        assert!(errs.is_empty(), "parse errors writing {}: {:?}", name, errs);
        let dumped = dump(&ast);
        let path = goldens_dir.join(name);
        fs::write(&path, &dumped).unwrap_or_else(|e| panic!("write {}: {}", path.display(), e));
        println!("wrote {}", path.display());
    }
}
