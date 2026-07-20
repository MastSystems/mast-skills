/// R1: lang/token — Type enum + Token struct matching Go's token package.
///
/// Covers all three MUST constraints:
///   kinds       — 16 variants in Go iota order (discriminants 0..=15), plus
///                 additive post-Go variants appended at the end (e.g. ARROW=16
///                 contributed by `lang-march` R8 lexer_arrow_token).
///   no-keywords — no dedicated keyword variant; all words tokenize as Ident
///   token-struct — Token carries kind literal line col matching Go's Token struct
use mast_lang_token::{Token, Type};

// MUST kinds: discriminants match Go's iota (ILLEGAL=0 … INDENT=15), with the
// L6-layer ARROW variant appended at the next discriminant (16).
#[test]
fn kind_discriminants_match_go_iota() {
    assert_eq!(Type::Illegal as u32, 0);
    assert_eq!(Type::Eof as u32, 1);
    assert_eq!(Type::Newline as u32, 2);
    assert_eq!(Type::Ident as u32, 3);
    assert_eq!(Type::String as u32, 4);
    assert_eq!(Type::PipeString as u32, 5);
    assert_eq!(Type::Integer as u32, 6);
    assert_eq!(Type::FileRef as u32, 7);
    assert_eq!(Type::Lbrace as u32, 8);
    assert_eq!(Type::Rbrace as u32, 9);
    assert_eq!(Type::Lbracket as u32, 10);
    assert_eq!(Type::Rbracket as u32, 11);
    assert_eq!(Type::Colon as u32, 12);
    assert_eq!(Type::Gte as u32, 13);
    assert_eq!(Type::Dollar as u32, 14);
    assert_eq!(Type::Indent as u32, 15);
    // Additive post-Go variants — `lang-march` R8 lexer_arrow_token.
    assert_eq!(Type::Arrow as u32, 16);
}

// MUST kinds: Display strings match Go's typeNames array
#[test]
fn kind_display_matches_go_type_names() {
    let cases = [
        (Type::Illegal, "ILLEGAL"),
        (Type::Eof, "EOF"),
        (Type::Newline, "NEWLINE"),
        (Type::Ident, "IDENT"),
        (Type::String, "STRING"),
        (Type::PipeString, "PIPE_STRING"),
        (Type::Integer, "INTEGER"),
        (Type::FileRef, "FILE_REF"),
        (Type::Lbrace, "LBRACE"),
        (Type::Rbrace, "RBRACE"),
        (Type::Lbracket, "LBRACKET"),
        (Type::Rbracket, "RBRACKET"),
        (Type::Colon, "COLON"),
        (Type::Gte, "GTE"),
        (Type::Dollar, "DOLLAR"),
        (Type::Indent, "INDENT"),
        (Type::Arrow, "ARROW"),
    ];
    for (kind, expected) in cases {
        assert_eq!(
            kind.to_string(),
            expected,
            "Display mismatch for {expected}"
        );
    }
}

// MUST no-keywords: the only text-word variant is Ident; no other word-based variants exist
#[test]
fn no_keyword_variants() {
    // All variants are enumerated here; if a keyword variant were added the
    // discriminant test above would already fail, but this test makes the
    // intent explicit: the only bare-word kind is Ident.
    let all_kinds = [
        Type::Illegal,
        Type::Eof,
        Type::Newline,
        Type::Ident,
        Type::String,
        Type::PipeString,
        Type::Integer,
        Type::FileRef,
        Type::Lbrace,
        Type::Rbrace,
        Type::Lbracket,
        Type::Rbracket,
        Type::Colon,
        Type::Gte,
        Type::Dollar,
        Type::Indent,
        Type::Arrow,
    ];
    // 16 Go-iota variants plus the additive ARROW variant from `lang-march` R8.
    assert_eq!(all_kinds.len(), 17);
    // No variant other than Ident has a name that looks like a keyword
    for kind in all_kinds {
        let name = kind.to_string();
        let is_keyword_like = matches!(
            name.as_str(),
            "GIVEN"
                | "THEN"
                | "WHEN"
                | "LANG"
                | "SPEC"
                | "STATUS"
                | "RULE"
                | "MUST"
                | "SHOULD"
                | "MAY"
        );
        assert!(!is_keyword_like, "unexpected keyword variant: {name}");
    }
}

// MUST token-struct: Token carries kind literal line col matching Go's Token struct
#[test]
fn token_struct_fields() {
    let tok = Token {
        kind: Type::Ident,
        literal: "spec".to_string(),
        line: 1,
        col: 1,
        end_line: 1,
        end_col: 5,
    };
    assert_eq!(tok.kind, Type::Ident);
    assert_eq!(tok.literal, "spec");
    assert_eq!(tok.line, 1);
    assert_eq!(tok.col, 1);
    assert_eq!(tok.end_line, 1);
    assert_eq!(tok.end_col, 5);
}

#[test]
fn token_struct_eof_sentinel() {
    let tok = Token {
        kind: Type::Eof,
        literal: String::new(),
        line: 42,
        col: 1,
        end_line: 42,
        end_col: 1,
    };
    assert_eq!(tok.kind, Type::Eof);
    assert!(tok.literal.is_empty());
    assert_eq!(tok.line, 42);
}
