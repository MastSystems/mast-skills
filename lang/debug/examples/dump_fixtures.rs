//! Dev helper: dumps the L6/L5/L7-imports fixtures so the golden bytes can
//! be captured. Run via `cargo run --example dump_fixtures -p mast-lang-debug`.
//! Intentionally lives next to the debug crate so it picks up the same crate
//! deps without surfacing in the public API.

use mast_lang_ast::{AsciiBuffer, FileKind};
use mast_lang_debug::dump;
use mast_lang_format::format;
use mast_lang_parser::parse_str;

fn ascii(s: &str) -> AsciiBuffer {
    AsciiBuffer::parse(s.to_string()).expect("dump_fixtures fixture is ASCII")
}

fn main() {
    let cases: &[(&str, &str, FileKind)] = &[
        (
            "minimal.march",
            mast_lang_testutil::read_fixture("valid/minimal.march"),
            FileKind::March,
        ),
        (
            "full.march",
            mast_lang_testutil::read_fixture("valid/full.march"),
            FileKind::March,
        ),
        (
            "minimal.mtypes",
            mast_lang_testutil::read_fixture("valid/minimal.mtypes"),
            FileKind::MarchTypes,
        ),
        (
            "full.mtypes",
            mast_lang_testutil::read_fixture("valid/full.mtypes"),
            FileKind::MarchTypes,
        ),
        (
            "with-imports.mspec",
            mast_lang_testutil::read_fixture("valid/with-imports.mspec"),
            FileKind::Mspec,
        ),
    ];

    for (name, content, kind) in cases {
        println!("==== {} ====", name);
        let buf = ascii(content);
        let (ast, errs) = parse_str(&buf, *kind);
        if !errs.is_empty() {
            eprintln!("PARSE ERRORS for {}:", name);
            for e in &errs {
                eprintln!("  {}", e);
            }
        }
        println!("---- FORMAT ----");
        let fmt1 = format(&ast);
        println!("{}", fmt1);
        let buf2 = ascii(&fmt1);
        let (ast2, errs2) = parse_str(&buf2, *kind);
        if !errs2.is_empty() {
            eprintln!("RE-PARSE ERRORS for {}:", name);
            for e in &errs2 {
                eprintln!("  {}", e);
            }
        }
        let fmt2 = format(&ast2);
        if fmt1 != fmt2 {
            eprintln!("IDEMPOTENCY VIOLATION for {}", name);
            for (i, (a, b)) in fmt1.lines().zip(fmt2.lines()).enumerate() {
                if a != b {
                    eprintln!("  line {}: '{}' vs '{}'", i + 1, a, b);
                }
            }
        }
        println!("---- DUMP ----");
        print!("{}", dump(&ast));
    }
}
