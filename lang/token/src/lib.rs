#![forbid(unsafe_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Type {
    Illegal,
    Eof,
    Newline,
    Ident,
    String,
    PipeString,
    Integer,
    FileRef,
    Lbrace,
    Rbrace,
    Lbracket,
    Rbracket,
    Colon,
    Gte,
    Dollar,
    Indent,
    Arrow,
}

impl std::fmt::Display for Type {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Type::Illegal => "ILLEGAL",
            Type::Eof => "EOF",
            Type::Newline => "NEWLINE",
            Type::Ident => "IDENT",
            Type::String => "STRING",
            Type::PipeString => "PIPE_STRING",
            Type::Integer => "INTEGER",
            Type::FileRef => "FILE_REF",
            Type::Lbrace => "LBRACE",
            Type::Rbrace => "RBRACE",
            Type::Lbracket => "LBRACKET",
            Type::Rbracket => "RBRACKET",
            Type::Colon => "COLON",
            Type::Gte => "GTE",
            Type::Dollar => "DOLLAR",
            Type::Indent => "INDENT",
            Type::Arrow => "ARROW",
        };
        f.write_str(name)
    }
}

/// Lexer-emitted token carrying its source extent as Cartesian
/// coordinates: `(line, col)` is the start position (1-based row,
/// 1-based column) and `(end_line, end_col)` is one position past the
/// last character covered — the same exclusive-end semantics that
/// `lang-ast::Range` and LSP `Range` use, so the parser's `range_of`
/// helper converts mechanically.
///
/// Per `diagnostic-surface` R1 `range_threading` (v2): every produced
/// token carries both endpoints so downstream layers (parser, AST,
/// lint, LSP) can ask "where on the source does this map to?" without
/// re-walking the input. Single-line tokens have `end_line == line`;
/// multi-line tokens (e.g. `PipeString`) have `end_line > line`.
///
/// `lang-token` is a leaf crate (no workspace deps) so the endpoint
/// fields are flat `usize` here rather than a `Pos`-typed `end: Pos`;
/// the parser projects them into `lang-ast::Range` at the boundary.
#[derive(Debug, Clone)]
pub struct Token {
    pub kind: Type,
    pub literal: String,
    pub line: usize,
    pub col: usize,
    /// End line (inclusive of the line containing the character
    /// immediately after the last character of `literal`).
    pub end_line: usize,
    /// End column (exclusive: 1-based column of the position one past
    /// the last character of `literal` on `end_line`).
    pub end_col: usize,
}
