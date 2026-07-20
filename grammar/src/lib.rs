#![forbid(unsafe_code)]
/// ISO 14977 EBNF grammar for the .mspec language, embedded verbatim.
/// Mirrors the 200-line budget enforced by Go's grammar/grammar_test.go.
pub const EBNF: &str = include_str!("../spec.ebnf");

/// ISO 14977 EBNF grammar for mast/3 (the file the migration ships),
/// covering the `.mspec`, `.march`, and `.mtypes` kinds in one grammar.
/// Subject to the same 200-line hard budget as `EBNF`; enforced by
/// `grammar/tests/line_cap.rs`.
pub const EBNF_V3: &str = include_str!("../spec-v3.ebnf");
