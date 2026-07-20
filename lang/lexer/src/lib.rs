#![forbid(unsafe_code)]
use mast_lang_ast::AsciiBuffer;
use mast_lang_token::{Token, Type};

#[derive(Copy, Clone)]
struct Mark {
    pos: usize,
    line: usize,
    col: usize,
}

pub struct Lexer {
    input: Vec<char>,
    pos: usize,
    line: usize,
    col: usize,
    pending: Vec<Token>,
    /// Leading-space count of the most recent non-blank, non-pipe content
    /// line (the line that anchors a following pipe block). A `key:` line at
    /// 2 spaces records `2`; the pipe block that follows MUST sit at exactly
    /// `anchor_indent_spaces + 2` (anchor depth plus one indent unit) per
    /// lang-sci R10 `exact_indent`. A column-1 content line records `0`.
    anchor_indent_spaces: usize,
}

impl Lexer {
    /// Construct a new lexer over a verified ASCII-only buffer. The
    /// `&AsciiBuffer` parameter is the type-level proof that the input
    /// has already been parsed at the file-read boundary; downstream
    /// `Pos.col` counters and LSP `Position.character` counts agree
    /// because one byte equals one code point equals one UTF-16 code
    /// unit. See `lang-ast::AsciiBuffer` and `specs/lsp-adapter.mspec`.
    pub fn new(input: &AsciiBuffer) -> Self {
        Lexer {
            input: input.as_str().chars().collect(),
            pos: 0,
            line: 1,
            col: 1,
            pending: Vec::new(),
            anchor_indent_spaces: 0,
        }
    }

    pub fn next_token(&mut self) -> Token {
        // Emit buffered tokens first (multi-indent support).
        if !self.pending.is_empty() {
            return self.pending.remove(0);
        }

        loop {
            // Skip blank lines: only when at the start of a line (col==1) and
            // the line is empty — its first char is '\n' (LF blank), or '\r'
            // (the CR of a CRLF blank or a lone CR). CR is ignorable whitespace
            // per lang-lexer R4 (CRLF tolerance). A CRLF blank line is consumed
            // as a unit so the `col == 1` invariant survives for the next line:
            // advancing the CR alone would bump col and leave the LF stranded as
            // a spurious NEWLINE.
            while self.col == 1 && self.pos < self.input.len() {
                match self.input[self.pos] {
                    '\n' => self.advance(),
                    '\r' => {
                        self.advance(); // CR (does not bump the line counter)
                        if self.pos < self.input.len() && self.input[self.pos] == '\n' {
                            self.advance(); // the LF completing a CRLF blank line
                        }
                        // After consuming `\r\n`, col is back to 1 for the loop.
                    }
                    _ => break,
                }
            }

            if self.pos >= self.input.len() {
                return self.tok(Type::Eof, "");
            }

            // Detect multi-level indentation at column 1.
            // Count all leading space pairs and emit one INDENT per pair.
            if self.col == 1 && self.peek(0) == Some(' ') && self.peek(1) == Some(' ') {
                let start_line = self.line;
                // Count all leading spaces.
                let mut space_count = 0;
                while self.peek(space_count) == Some(' ') {
                    space_count += 1;
                }
                // Skip whitespace-only lines (spaces followed by newline, CR, or
                // EOF). CR is accepted so a `<spaces>\r\n` line is treated as
                // blank under CRLF input (lang-lexer R4).
                if self
                    .peek(space_count)
                    .is_none_or(|c| c == '\n' || c == '\r')
                {
                    for _ in 0..space_count {
                        self.advance();
                    }
                    // Also consume the trailing newline so it doesn't emit
                    // NEWLINE. A leading CR is consumed as whitespace; the LF
                    // terminates the blank line.
                    if self.pos < self.input.len() && self.input[self.pos] == '\r' {
                        self.advance();
                    }
                    if self.pos < self.input.len() && self.input[self.pos] == '\n' {
                        self.advance();
                    }
                    continue; // restart loop — treat as blank line
                }
                // Pipe-string block: when the first non-space character on the
                // line is `|`, the line opens a verbatim multi-line value.
                // Gather the whole run of `| …` lines at the anchor+1 indent
                // depth into a single PIPE_STRING token (lang-sci R10 /
                // lang-lexer R15). The indent law is enforced inside
                // `read_pipe_string`: the required depth is the enclosing
                // `key:` line's indent (`anchor_indent_spaces`) plus exactly one
                // indent unit (2 spaces); any `|` line at a different depth is
                // rejected as Illegal — there is no silent absorption.
                // The leading indent is NOT emitted as INDENT tokens — it is
                // consumed as block framing (re-synthesized by the formatter).
                if self.peek(space_count) == Some('|') {
                    let required = self.anchor_indent_spaces + 2;
                    return self.read_pipe_string(required);
                }
                // This is a real content line at `space_count` indentation; it
                // anchors any pipe block that follows on the next line(s).
                self.anchor_indent_spaces = space_count;
                let indent_count = space_count / 2;
                // Advance past all counted spaces.
                for _ in 0..space_count {
                    self.advance();
                }
                // Build INDENT tokens with correct positions.
                for i in 0..indent_count {
                    let start_col = 1 + (i * 2);
                    self.pending.push(Token {
                        kind: Type::Indent,
                        literal: "  ".to_string(),
                        line: start_line,
                        col: start_col,
                        end_line: start_line,
                        end_col: start_col + 2,
                    });
                }
                // Return first INDENT; rest stay in pending.
                return self.pending.remove(0);
            }

            // A content line at column 1 with fewer than two leading spaces
            // (0 or 1 space — including header `key:` lines and a stray single
            // space) anchors a following pipe block at its own shallow depth.
            // Record it so the anchor+1 indent law is computed from this line's
            // depth, not from a stale earlier value (lang-sci R10).
            if self.col == 1 {
                self.anchor_indent_spaces = if self.peek(0) == Some(' ') { 1 } else { 0 };
            }

            break; // exit loop and proceed to normal token handling
        }

        // Skip spaces, tabs, and carriage returns (but not line feeds). CR is
        // ignorable whitespace so CRLF-terminated lines lex identically to LF
        // ones (lang-lexer R4); the trailing `\r` before a `\n` is consumed here
        // and the `\n` still surfaces as a NEWLINE token.
        let _ = self.eat_while(|c| c == ' ' || c == '\t' || c == '\r');

        if self.pos >= self.input.len() {
            return self.tok(Type::Eof, "");
        }

        let ch = self.input[self.pos];

        // A bare `|` at column 1 (no leading spaces, or only a single space that
        // the eat_while above consumed) is a rogue pipe line — it is never
        // absorbed into a PIPE_STRING block. Fall through to the Illegal arm.
        match ch {
            '\n' => {
                let t = self.tok(Type::Newline, "\n");
                self.advance();
                t
            }
            '"' => self.read_string(),
            '@' => self.read_file_ref(),
            '{' => {
                let t = self.tok(Type::Lbrace, "{");
                self.advance();
                t
            }
            '}' => {
                let t = self.tok(Type::Rbrace, "}");
                self.advance();
                t
            }
            '[' => {
                let t = self.tok(Type::Lbracket, "[");
                self.advance();
                t
            }
            ']' => {
                let t = self.tok(Type::Rbracket, "]");
                self.advance();
                t
            }
            ':' => {
                let t = self.tok(Type::Colon, ":");
                self.advance();
                t
            }
            '>' if self.peek(1) == Some('=') => {
                let t = self.tok(Type::Gte, ">=");
                self.advance();
                self.advance();
                t
            }
            // `lang-march` R8 `lexer_arrow_token` / `lexer_precedence_rule`:
            // match the `->` two-character sequence as a standalone ARROW
            // token. This branch sits BEFORE `is_ident_start` so the dash is
            // never absorbed greedily into an identifier (`foo->bar` lexes as
            // `IDENT(foo) , ARROW , IDENT(bar)`). Per `non_breaking_for_mspec`
            // existing `.mspec` source contains no `->` and continues to
            // tokenize byte-identically.
            '-' if self.peek(1) == Some('>') => {
                let t = self.tok(Type::Arrow, "->");
                self.advance();
                self.advance();
                t
            }
            '$' => {
                let t = self.tok(Type::Dollar, "$");
                self.advance();
                t
            }
            c if is_digit(c) => self.read_integer(),
            c if is_ident_start(c) => self.read_ident(),
            _ => {
                let t = self.tok(Type::Illegal, &ch.to_string());
                self.advance();
                t
            }
        }
    }

    fn read_ident(&mut self) -> Token {
        let m = self.mark();
        while self.pos < self.input.len() && is_ident_char(self.input[self.pos]) {
            // `lang-march` R8 `lexer_precedence_rule`: a dash immediately
            // followed by `>` is the ARROW operator, not an identifier
            // continuation. Stop the ident here so `foo->bar` lexes as
            // `IDENT(foo) , ARROW , IDENT(bar)`. Bare dashes inside an
            // identifier (`spec-name`) are unaffected since they are not
            // followed by `>`.
            if self.input[self.pos] == '-' && self.peek(1) == Some('>') {
                break;
            }
            self.advance();
        }
        // Consume "mast/N" slash only when followed by at least one digit.
        if self.pos < self.input.len()
            && self.input[self.pos] == '/'
            && self.peek(1).map(is_digit).unwrap_or(false)
        {
            self.advance(); // consume '/'
            let _ = self.eat_while(is_digit);
        }
        // Absorb optional interior ".ident" suffix (at most one dot).
        if self.pos < self.input.len()
            && self.input[self.pos] == '.'
            && self.peek(1).map(is_ident_start).unwrap_or(false)
        {
            self.advance(); // consume '.'
            let _ = self.eat_while(is_ident_char);
        }
        self.emit_from(m, Type::Ident)
    }

    fn read_integer(&mut self) -> Token {
        let m = self.mark();
        let _ = self.eat_while(is_digit);
        self.emit_from(m, Type::Integer)
    }

    /// Reads a quoted string and emits the full literal including the surrounding
    /// quotes as a STRING token. Missing closing quote before EOL emits ILLEGAL.
    fn read_string(&mut self) -> Token {
        let m = self.mark();
        self.advance(); // consume opening "
        while self.pos < self.input.len()
            && self.input[self.pos] != '"'
            && self.input[self.pos] != '\n'
        {
            self.advance();
        }
        if self.pos >= self.input.len() || self.input[self.pos] == '\n' {
            return self.emit_lit_from(m, Type::Illegal, "\"");
        }
        self.advance(); // consume closing "
        self.emit_from(m, Type::String)
    }

    /// Reads a `|`-prefixed verbatim multi-line block into a single PIPE_STRING
    /// token, enforcing the anchor+1 indent law (lang-sci R10 `exact_indent` /
    /// lang-lexer R15).
    ///
    /// `required_spaces` is the depth every `|` line in the block MUST sit at:
    /// the enclosing `key:` line's indent (`anchor_indent_spaces`) plus exactly
    /// one indent unit (2 spaces). The law is enforced uniformly:
    ///
    /// 1. The opening `|` line MUST have exactly `required_spaces` leading
    ///    spaces. An off-depth opener (any other count, including the
    ///    odd-space cases) is NOT silently absorbed — it is rejected by
    ///    consuming the leading spaces and emitting an ILLEGAL `|` token, the
    ///    same surface a column-0 `|` produces. There is no "start a new block
    ///    at the wrong depth" behavior.
    /// 2. A continuation `|` line at a different depth terminates the block; the
    ///    offending line is left unconsumed and is re-examined by the next
    ///    `next_token()` call, where rule (1) rejects it as an off-depth opener.
    /// 3. A `|` at column 0 (zero leading spaces) is handled upstream by the
    ///    `_` → Illegal arm; this function is never reached for it.
    ///
    /// The framing `<spaces>| ` (leading indent, `|`, one separating space) is
    /// stripped from each line; bodies are joined with `\n`; a bare `|` (no
    /// following space or text) contributes an empty body line. A trailing CR
    /// (CRLF input, lang-lexer R4) is dropped, not copied into the body. Single
    /// buffer allocation per block (E6): one `String` is grown in-place rather
    /// than allocating a `Vec<String>` and then joining.
    fn read_pipe_string(&mut self, required_spaces: usize) -> Token {
        let m = self.mark();
        // Single pre-allocated buffer for the whole block (E6: one allocation per
        // block, not per line). Capacity hint: 64 bytes is arbitrary but avoids
        // the first few reallocations for typical spec bodies.
        let mut literal = String::with_capacity(64);
        let mut first_line = true;
        loop {
            // At column 1. Count leading spaces on this line.
            let mut spaces = 0usize;
            while self.peek(spaces) == Some(' ') {
                spaces += 1;
            }
            // Not a pipe line at all — terminate the block.
            if self.peek(spaces) != Some('|') {
                break;
            }
            // Anchor+1 indent law: every line in the block MUST sit at exactly
            // `required_spaces` leading spaces.
            if spaces != required_spaces {
                if first_line {
                    // Off-depth opener: reject rather than absorb. Consume the
                    // leading spaces and emit ILLEGAL for the `|`, matching the
                    // column-0 rogue-pipe surface (lang-sci R10 `exact_indent`).
                    for _ in 0..spaces {
                        self.advance();
                    }
                    let illegal = self.tok(Type::Illegal, "|");
                    self.advance(); // consume the `|`
                    return illegal;
                }
                // Off-depth continuation: terminate the block and leave the line
                // for the next call, which will reject it via the opener arm.
                break;
            }
            // Consume leading spaces + `|`.
            for _ in 0..=spaces {
                self.advance();
            }
            // Consume exactly one separating space after `|` when present, so
            // `| body` yields `body` and a bare `|` yields an empty body line.
            if self.pos < self.input.len() && self.input[self.pos] == ' ' {
                self.advance();
            }
            // Append newline separator before every line except the first.
            if !first_line {
                literal.push('\n');
            }
            first_line = false;
            // Append the rest of the line verbatim (up to but not including the
            // line terminator). A trailing CR (CRLF) is excluded from the body.
            while self.pos < self.input.len()
                && self.input[self.pos] != '\n'
                && self.input[self.pos] != '\r'
            {
                literal.push(self.input[self.pos]);
                self.advance();
            }
            // Consume an optional CR then the line's trailing newline (block
            // framing). CRLF and lone-LF both terminate the line.
            if self.pos < self.input.len() && self.input[self.pos] == '\r' {
                self.advance();
            }
            if self.pos < self.input.len() && self.input[self.pos] == '\n' {
                self.advance();
            } else {
                break; // EOF ends the block
            }
        }
        self.emit_lit_from(m, Type::PipeString, &literal)
    }

    /// Reads @file=path[#Symbol] as a single FILE_REF token. Stops at any
    /// space, tab, newline, or ']'.
    fn read_file_ref(&mut self) -> Token {
        let m = self.mark();
        let _ = self.eat_while(|c| !is_file_ref_terminator(c));
        self.emit_from(m, Type::FileRef)
    }

    /// Computes the exclusive end position obtained by walking `lit`
    /// forward from `(line, col)`. Handles newlines correctly so the
    /// `Newline` token's end lands on the next line at column 1,
    /// matching the lexer's own advance bookkeeping. The result is
    /// what `lang-ast::Range.end` consumes.
    fn end_from_lit(&self, lit: &str) -> (usize, usize) {
        let mut line = self.line;
        let mut col = self.col;
        for c in lit.chars() {
            if c == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        (line, col)
    }

    fn tok(&self, kind: Type, lit: &str) -> Token {
        let (end_line, end_col) = self.end_from_lit(lit);
        Token {
            kind,
            literal: lit.to_string(),
            line: self.line,
            col: self.col,
            end_line,
            end_col,
        }
    }

    fn mark(&self) -> Mark {
        Mark {
            pos: self.pos,
            line: self.line,
            col: self.col,
        }
    }

    fn emit_from(&self, m: Mark, kind: Type) -> Token {
        // The lexer has already advanced past the literal at this
        // point, so (self.line, self.col) is the exclusive end.
        Token {
            kind,
            literal: self.input[m.pos..self.pos].iter().collect(),
            line: m.line,
            col: m.col,
            end_line: self.line,
            end_col: self.col,
        }
    }

    fn emit_lit_from(&self, m: Mark, kind: Type, literal: &str) -> Token {
        // Same as emit_from: the lexer has advanced past the source
        // bytes the literal represents (even when the synthesized
        // literal differs, e.g. triple-string body extraction). Using
        // the lexer's current position keeps end aligned with where
        // the next token starts.
        Token {
            kind,
            literal: literal.to_string(),
            line: m.line,
            col: m.col,
            end_line: self.line,
            end_col: self.col,
        }
    }

    fn eat_while(&mut self, pred: impl Fn(char) -> bool) -> std::ops::Range<usize> {
        let start = self.pos;
        while self.pos < self.input.len() && pred(self.input[self.pos]) {
            self.advance();
        }
        start..self.pos
    }

    fn advance(&mut self) {
        if self.pos < self.input.len() {
            if self.input[self.pos] == '\n' {
                self.line += 1;
                self.col = 1;
            } else {
                self.col += 1;
            }
            self.pos += 1;
        }
    }

    fn peek(&self, offset: usize) -> Option<char> {
        self.input.get(self.pos + offset).copied()
    }
}

fn is_ident_start(ch: char) -> bool {
    ch.is_ascii_alphabetic()
}

fn is_ident_char(ch: char) -> bool {
    is_ident_start(ch) || is_digit(ch) || ch == '_' || ch == '-'
}

fn is_digit(ch: char) -> bool {
    ch.is_ascii_digit()
}

fn is_file_ref_terminator(ch: char) -> bool {
    ch == ' ' || ch == '\t' || ch == '\n' || ch == ']'
}
