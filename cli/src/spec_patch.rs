#![forbid(unsafe_code)]

//! CLI-facing patch surface: re-exports `Patch` and `PatchError` from
//! `mast-lang-ast` and provides stdin-parsing helpers that are CLI-specific
//! (they write diagnostics to stderr and return exit codes).

use std::io;

use mast_lang_ast::{BoundaryEntry, Rule};

pub use mast_lang_ast::patch::{Patch, PatchError};

pub fn parse_stdin_rule(raw: &str, stderr: &mut dyn io::Write) -> Result<Rule, i32> {
    let buf = match mast_lang_ast::AsciiBuffer::parse(raw.to_string()) {
        Ok(b) => b,
        Err(e) => {
            writeln!(stderr, "spec patch: non-ascii-content: {}", e).ok();
            return Err(2);
        }
    };
    let (mut sf, parse_errs) = mast_lang_parser::parse(&buf);
    if !parse_errs.is_empty() {
        for e in &parse_errs {
            writeln!(stderr, "spec patch: parse: {}", e).ok();
        }
        return Err(2);
    }
    if sf.rules.len() != 1 {
        writeln!(
            stderr,
            "spec patch: stdin MUST contain exactly one rule (got {})",
            sf.rules.len()
        )
        .ok();
        return Err(1);
    }
    Ok(sf.rules.remove(0))
}

pub fn parse_stdin_boundary_entry(
    raw: &str,
    stderr: &mut dyn io::Write,
) -> Result<BoundaryEntry, i32> {
    let buf = match mast_lang_ast::AsciiBuffer::parse(raw.to_string()) {
        Ok(b) => b,
        Err(e) => {
            writeln!(stderr, "spec patch: non-ascii-content: {}", e).ok();
            return Err(2);
        }
    };
    let (mut sf, parse_errs) = mast_lang_parser::parse(&buf);
    if !parse_errs.is_empty() {
        for e in &parse_errs {
            writeln!(stderr, "spec patch: parse: {}", e).ok();
        }
        return Err(2);
    }
    if sf.boundary.len() != 1 {
        writeln!(
            stderr,
            "spec patch: stdin MUST contain exactly one boundary entry (got {})",
            sf.boundary.len()
        )
        .ok();
        return Err(1);
    }
    Ok(sf.boundary.remove(0))
}
