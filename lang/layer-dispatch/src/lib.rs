#![forbid(unsafe_code)]
//! Path-to-`FileKind` dispatcher per `lang-march` R3 (`layer_dispatch_crate`).
//! Maps a file extension to a `FileKind`, lexes the bytes with the unified
//! lexer, and delegates to the unified parser entry. No sentinel tokens, no
//! lexer-constructor changes, no per-layer parser crates — this is a thin
//! shim and nothing else.

use std::path::Path;

use mast_lang_ast::{AsciiBuffer, Ast, FileKind};
use mast_lang_lexer::Lexer;
use mast_lang_parser::{parse_tokens, ParseError};

/// Read `path` from disk, derive its `FileKind` from the file extension,
/// lex with the unified lexer, and call `parse_tokens` per
/// `lang-march` R3 (`extension_to_filekind`, `calls_unified_entry`).
/// Returns `ParseError::UnknownExtension` for paths whose extension is not
/// in `{.mspec, .march, .mtypes}`, and `ParseError::Io` for filesystem
/// read failures. Otherwise returns the partial AST plus accumulated parse
/// errors per `lang-parser` R1 (`non_nil_partial_ast`).
///
/// The file bytes are routed through [`AsciiBuffer::parse`] before the
/// lexer ever sees them per the corpus-wide ASCII-only convention from
/// `specs/lsp-adapter.mspec`. A non-ASCII byte surfaces as
/// `ParseError::Io` whose `message` carries the structured `NonAsciiByte`
/// diagnostic — this keeps the layer-dispatch error surface unchanged
/// while still attributing the failure to a specific position.
pub fn parse_file(path: &Path) -> Result<(Ast, Vec<ParseError>), ParseError> {
    let kind = file_kind_from_path(path)?;
    let raw = std::fs::read_to_string(path).map_err(|e| ParseError::Io {
        path: path.display().to_string(),
        message: e.to_string(),
    })?;
    let buf = AsciiBuffer::parse(raw).map_err(|e| ParseError::Io {
        path: path.display().to_string(),
        message: e.to_string(),
    })?;
    let mut tokens = Lexer::new(&buf);
    Ok(parse_tokens(&mut tokens, kind))
}

fn file_kind_from_path(path: &Path) -> Result<FileKind, ParseError> {
    match path.extension().and_then(|s| s.to_str()) {
        Some("mspec") => Ok(FileKind::Mspec),
        Some("march") => Ok(FileKind::March),
        Some("mtypes") => Ok(FileKind::MarchTypes),
        Some(other) => Err(ParseError::UnknownExtension {
            extension: format!(".{other}"),
        }),
        None => Err(ParseError::UnknownExtension {
            extension: String::new(),
        }),
    }
}
