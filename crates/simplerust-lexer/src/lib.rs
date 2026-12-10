use simplerust_diagnostics::{Diagnostic, Span};

const MAX_INDENT_DEPTH: usize = 128;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    // Indentation & structure
    Newline,
    Indent,
    Dedent,
    Eof,

    // Comments & attributes
    DocComment(String),
    Comment(String),
    Attribute(String),
    MacroArgs { delim: char, body: String },
    MacroDef { name: String, body: String },
    RawRust(String),

    // Identifiers & literals
    Ident(String),
    IntLit(String),
    FloatLit(String),
    StringLit(String),
    CharLit(String),

    // Keywords
    Public,
    Function,
    Let,
    Mutable,
    Borrow,
    Lifetime,
    Import,
    Module,
    As,
    Struct,
    Enum,
    Implement,
    Trait,
    Type,
    Return,
    If,
    Elif,
    Else,
    While,
    For,
    In,
    Loop,
    Break,
    Continue,
    Match,
    Case,
    Try,
    Dynamic,
    Lambda,
    Move,
    Async,
    Await,
    Unsafe,
    Const,
    Extern,
    Static,
    Where,
    And,
    Or,
    Not,
    True,
    False,
    Pass,

    // Delimiters
    LParen,
    RParen,
    LBracket,
    RBracket,
    LBrace,
    RBrace,
    Colon,
    Semicolon,
    Comma,
    Dot,
    DoubleColon,
    Arrow,
    FatArrow,
    DotDot,
    DotDotEq,
    Question,
    Pipe,

    // Operators & assignment
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    EqEq,
    NotEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}

pub fn lex(source: &str) -> Result<Vec<Token>, Vec<Diagnostic>> {
    let mut lexer = Lexer::new(source);
    lexer.lex_all();
    if lexer.diagnostics.is_empty() {
        Ok(lexer.tokens)
    } else {
        Err(lexer.diagnostics)
    }
}

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    indent_stack: Vec<usize>,
    bracket_depth: usize,
    at_line_start: bool,
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Lexer<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            indent_stack: vec![0],
            bracket_depth: 0,
            at_line_start: true,
            tokens: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    fn peek_byte(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn peek_byte_at(&self, offset: usize) -> Option<u8> {
        self.bytes.get(self.pos + offset).copied()
    }

    fn lex_all(&mut self) {
        while self.pos < self.bytes.len() {
            if self.at_line_start && self.bracket_depth == 0 {
                self.process_leading_indentation();
                if self.pos >= self.bytes.len() {
                    break;
                }
            }

            let b = self.bytes[self.pos];
            match b {
                b'\0' => {
                    self.diagnostics.push(Diagnostic::error(
                        "E0005",
                        "unexpected NUL byte in source file",
                        Span::new(self.pos, self.pos + 1),
                    ));
                    self.pos += 1;
                }
                b' ' => {
                    self.pos += 1;
                }
                b'\t' => {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "E0001",
                            "tab characters are not allowed in SimpleRust source",
                            Span::new(self.pos, self.pos + 1),
                        )
                        .with_hint("replace tabs with spaces"),
                    );
                    self.pos += 1;
                }
                b'\r' => {
                    if self.peek_byte_at(1) == Some(b'\n') {
                        self.emit_newline(self.pos, self.pos + 2);
                        self.pos += 2;
                    } else {
                        self.emit_newline(self.pos, self.pos + 1);
                        self.pos += 1;
                    }
                }
                b'\n' => {
                    self.emit_newline(self.pos, self.pos + 1);
                    self.pos += 1;
                }
                b'#' => {
                    self.lex_comment();
                }
                b'@' => {
                    self.lex_attribute();
                }
                b'"' => {
                    self.lex_string();
                }
                b'\'' => {
                    self.lex_char();
                }
                b'0'..=b'9' => {
                    self.lex_number();
                }
                b'_' | b'a'..=b'z' | b'A'..=b'Z' => {
                    self.lex_ident_or_keyword();
                }
                b'(' | b'[' | b'{' | b')' | b']' | b'}' | b':' | b';' | b',' | b'.' | b'?'
                | b'+' | b'-' | b'*' | b'/' | b'%' | b'=' | b'!' | b'<' | b'>' | b'|' => {
                    self.lex_punctuation();
                }
                _ => {
                    let ch = self.src[self.pos..].chars().next().unwrap_or('\u{FFFD}');
                    let len = ch.len_utf8();
                    if ch.is_alphabetic() {
                        self.lex_ident_or_keyword();
                    } else {
                        self.diagnostics.push(Diagnostic::error(
                            "E0005",
                            format!("unexpected character '{}'", ch),
                            Span::new(self.pos, self.pos + len),
                        ));
                        self.pos += len;
                    }
                }
            }
        }

        // Ensure trailing newline before unwinding indentation if last token wasn't Newline/Dedent.
        if let Some(last) = self.tokens.last() {
            if !matches!(
                last.kind,
                TokenKind::Newline
                    | TokenKind::Dedent
                    | TokenKind::DocComment(_)
                    | TokenKind::Comment(_)
                    | TokenKind::Attribute(_)
                    | TokenKind::MacroDef { .. }
                    | TokenKind::RawRust(_)
            ) {
                self.tokens.push(Token::new(
                    TokenKind::Newline,
                    Span::new(self.pos, self.pos),
                ));
            }
        }

        while self.indent_stack.len() > 1 {
            self.indent_stack.pop();
            self.tokens
                .push(Token::new(TokenKind::Dedent, Span::new(self.pos, self.pos)));
        }

        self.tokens
            .push(Token::new(TokenKind::Eof, Span::new(self.pos, self.pos)));
    }

    fn emit_newline(&mut self, start: usize, end: usize) {
        if self.bracket_depth == 0 {
            self.at_line_start = true;
            let should_emit = self
                .tokens
                .last()
                .is_some_and(|t| !matches!(t.kind, TokenKind::Newline | TokenKind::Indent));
            if should_emit {
                self.tokens
                    .push(Token::new(TokenKind::Newline, Span::new(start, end)));
            }
        }
    }

    fn process_leading_indentation(&mut self) {
        let mut pending_comments: Vec<(usize, String, Span)> = Vec::new();
        loop {
            let line_start = self.pos;
            let mut indent = 0usize;
            while self.pos < self.bytes.len() {
                match self.bytes[self.pos] {
                    b' ' => {
                        indent += 1;
                        self.pos += 1;
                    }
                    b'\t' => {
                        self.diagnostics.push(
                            Diagnostic::error(
                                "E0001",
                                "tab characters are not allowed in indentation",
                                Span::new(self.pos, self.pos + 1),
                            )
                            .with_hint("indent blocks using spaces only (4 spaces recommended)"),
                        );
                        indent += 4;
                        self.pos += 1;
                    }
                    _ => break,
                }
            }

            if self.pos >= self.bytes.len() {
                self.at_line_start = false;
                let current = *self.indent_stack.last().unwrap_or(&0);
                for (c_indent, body, span) in pending_comments {
                    if c_indent >= current {
                        self.tokens.push(Token::new(TokenKind::Comment(body), span));
                    }
                }
                return;
            }

            // Skip blank lines and buffer regular comments until the next code line settles indentation.
            match self.bytes[self.pos] {
                b'\r' => {
                    self.pos += if self.peek_byte_at(1) == Some(b'\n') {
                        2
                    } else {
                        1
                    };
                    continue;
                }
                b'\n' => {
                    self.pos += 1;
                    continue;
                }
                b'#' => {
                    // Regular comments (# or ###...) do not alter indentation.
                    // Doc comments (## ...) are emitted as tokens at the current indentation level.
                    let is_doc =
                        self.peek_byte_at(1) == Some(b'#') && self.peek_byte_at(2) != Some(b'#');
                    if !is_doc {
                        let c_start = self.pos + 1;
                        self.skip_to_eol();
                        let body = self.src[c_start..self.pos].trim().to_string();
                        pending_comments.push((indent, body, Span::new(line_start, self.pos)));
                        if self.peek_byte() == Some(b'\r') {
                            self.pos += 1;
                        }
                        if self.peek_byte() == Some(b'\n') {
                            self.pos += 1;
                        }
                        continue;
                    }
                }
                _ => {}
            }

            self.at_line_start = false;
            let current = *self.indent_stack.last().unwrap_or(&0);
            if indent > current {
                if self.indent_stack.len() >= MAX_INDENT_DEPTH {
                    self.diagnostics.push(Diagnostic::error(
                        "E0002",
                        format!("maximum indentation depth ({MAX_INDENT_DEPTH}) exceeded"),
                        Span::new(line_start, self.pos),
                    ));
                    return;
                }
                self.indent_stack.push(indent);
                self.tokens.push(Token::new(
                    TokenKind::Indent,
                    Span::new(line_start, self.pos),
                ));
                for (c_indent, body, span) in pending_comments {
                    if c_indent >= indent {
                        self.tokens.push(Token::new(TokenKind::Comment(body), span));
                    }
                }
            } else if indent < current {
                let mut idx = 0usize;
                while self.indent_stack.last().copied().unwrap_or(0) > indent {
                    let top = *self.indent_stack.last().unwrap_or(&0);
                    while idx < pending_comments.len() && pending_comments[idx].0 >= top {
                        let (_, body, span) = pending_comments[idx].clone();
                        self.tokens.push(Token::new(TokenKind::Comment(body), span));
                        idx += 1;
                    }
                    self.indent_stack.pop();
                    self.tokens.push(Token::new(
                        TokenKind::Dedent,
                        Span::new(line_start, self.pos),
                    ));
                }
                if self.indent_stack.last().copied().unwrap_or(0) != indent {
                    self.diagnostics.push(
                        Diagnostic::error(
                            "E0003",
                            "inconsistent dedent level does not match any outer indentation level",
                            Span::new(line_start, self.pos),
                        )
                        .with_hint("align this line with an enclosing block's indentation"),
                    );
                }
                for (c_indent, body, span) in pending_comments.into_iter().skip(idx) {
                    if c_indent >= indent {
                        self.tokens.push(Token::new(TokenKind::Comment(body), span));
                    }
                }
            } else {
                for (c_indent, body, span) in pending_comments {
                    if c_indent >= indent {
                        self.tokens.push(Token::new(TokenKind::Comment(body), span));
                    }
                }
            }
            return;
        }
    }

    fn skip_to_eol(&mut self) {
        while let Some(b) = self.peek_byte() {
            if b == b'\n' || b == b'\r' {
                break;
            }
            self.pos += 1;
        }
    }

    fn lex_comment(&mut self) {
        let start = self.pos;
        if self.peek_byte_at(1) == Some(b'#') && self.peek_byte_at(2) != Some(b'#') {
            self.pos += 2;
            let text_start = self.pos;
            self.skip_to_eol();
            let raw = self.src[text_start..self.pos].trim().to_string();
            self.tokens.push(Token::new(
                TokenKind::DocComment(raw),
                Span::new(start, self.pos),
            ));
            if self.peek_byte() == Some(b'\r') {
                self.pos += 1;
            }
            if self.peek_byte() == Some(b'\n') {
                self.pos += 1;
            }
            if self.bracket_depth == 0 {
                self.at_line_start = true;
            }
        } else {
            self.skip_to_eol();
        }
    }

    fn lex_attribute(&mut self) {
        let start = self.pos;
        self.pos += 1; // '@'
        let raw_start = self.pos;
        while let Some(b) = self.peek_byte() {
            if b.is_ascii_alphanumeric() || b == b'_' || b == b':' || b == b'.' {
                self.pos += 1;
            } else {
                break;
            }
        }
        if self.pos == raw_start {
            self.diagnostics.push(Diagnostic::error(
                "E0005",
                "expected attribute name after '@'",
                Span::new(start, self.pos),
            ));
            return;
        }
        if self.peek_byte() == Some(b'(') {
            let mut paren_depth = 0usize;
            let mut in_str = false;
            while self.pos < self.bytes.len() {
                let b = self.bytes[self.pos];
                if in_str {
                    if b == b'\n' || b == b'\r' {
                        break;
                    }
                    if b == b'\\' && self.pos + 1 < self.bytes.len() {
                        let next_b = self.bytes[self.pos + 1];
                        if next_b == b'\n' || next_b == b'\r' {
                            break;
                        }
                        let ch = self.src[self.pos + 1..].chars().next().unwrap_or('\0');
                        self.pos += 1 + ch.len_utf8();
                        continue;
                    }
                    if b == b'"' {
                        in_str = false;
                    }
                    let ch = self.src[self.pos..].chars().next().unwrap_or('\0');
                    self.pos += ch.len_utf8();
                    continue;
                }
                match b {
                    b'"' => {
                        in_str = true;
                        self.pos += 1;
                    }
                    b'(' => {
                        paren_depth += 1;
                        self.pos += 1;
                    }
                    b')' => {
                        paren_depth -= 1;
                        self.pos += 1;
                        if paren_depth == 0 {
                            break;
                        }
                    }
                    b'\n' | b'\r' => break,
                    _ => {
                        let ch = self.src[self.pos..].chars().next().unwrap_or('\0');
                        self.pos += ch.len_utf8();
                    }
                }
            }
            if paren_depth != 0 {
                self.diagnostics.push(Diagnostic::error(
                    "E0004",
                    "unterminated attribute argument list",
                    Span::new(start, self.pos),
                ));
                return;
            }
        }
        let raw = normalize_attr_paths(&self.src[raw_start..self.pos]);
        self.tokens.push(Token::new(
            TokenKind::Attribute(raw),
            Span::new(start, self.pos),
        ));
        while matches!(self.peek_byte(), Some(b' ')) {
            self.pos += 1;
        }
        if matches!(self.peek_byte(), Some(b'\r' | b'\n') | None) {
            if self.peek_byte() == Some(b'\r') {
                self.pos += 1;
            }
            if self.peek_byte() == Some(b'\n') {
                self.pos += 1;
            }
            if self.bracket_depth == 0 {
                self.at_line_start = true;
            }
        }
    }

    fn lex_string(&mut self) {
        let start = self.pos;
        self.pos += 1; // opening '"'
        let mut content = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            match b {
                b'"' => {
                    self.pos += 1;
                    self.tokens.push(Token::new(
                        TokenKind::StringLit(content),
                        Span::new(start, self.pos),
                    ));
                    return;
                }
                b'\\' => {
                    let esc_start = self.pos;
                    self.pos += 1;
                    if self.pos >= self.bytes.len() || matches!(self.bytes[self.pos], b'\n' | b'\r')
                    {
                        break;
                    }
                    let esc = self.src[self.pos..].chars().next().unwrap_or('\u{FFFD}');
                    self.pos += esc.len_utf8();
                    match esc {
                        'n' => content.push('\n'),
                        'r' => content.push('\r'),
                        't' => content.push('\t'),
                        '\\' => content.push('\\'),
                        '"' => content.push('"'),
                        '\'' => content.push('\''),
                        '0' => content.push('\0'),
                        other => {
                            self.diagnostics.push(Diagnostic::error(
                                "E0004",
                                format!("unknown escape sequence '\\{}'", other),
                                Span::new(esc_start, self.pos),
                            ));
                        }
                    }
                }
                b'\n' | b'\r' => {
                    break;
                }
                _ => {
                    let ch = self.src[self.pos..].chars().next().unwrap_or('\u{FFFD}');
                    content.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }
        self.diagnostics.push(Diagnostic::error(
            "E0004",
            "unterminated string literal",
            Span::new(start, self.pos),
        ));
    }

    fn lex_char(&mut self) {
        let start = self.pos;
        self.pos += 1; // opening '\''
        let mut raw = String::new();
        let mut char_count = 0usize;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'\'' {
                self.pos += 1;
                if char_count == 0 {
                    self.diagnostics.push(Diagnostic::error(
                        "E0004",
                        "empty character literal",
                        Span::new(start, self.pos),
                    ));
                } else if char_count > 1 {
                    self.diagnostics.push(Diagnostic::error(
                        "E0004",
                        "character literal may only contain one codepoint",
                        Span::new(start, self.pos),
                    ));
                } else {
                    self.tokens.push(Token::new(
                        TokenKind::CharLit(raw),
                        Span::new(start, self.pos),
                    ));
                }
                return;
            }
            if b == b'\n' || b == b'\r' {
                break;
            }
            if b == b'\\' {
                let esc_start = self.pos;
                raw.push('\\');
                self.pos += 1;
                if self.pos >= self.bytes.len() || matches!(self.bytes[self.pos], b'\n' | b'\r') {
                    break;
                }
                let esc = self.src[self.pos..].chars().next().unwrap_or('\u{FFFD}');
                raw.push(esc);
                self.pos += esc.len_utf8();
                match esc {
                    'n' | 'r' | 't' | '\\' | '\'' | '"' | '0' => {}
                    'x' => {
                        let mut ok = true;
                        for _ in 0..2 {
                            match self.peek_byte() {
                                Some(h) if h.is_ascii_hexdigit() => {
                                    raw.push(h as char);
                                    self.pos += 1;
                                }
                                _ => {
                                    ok = false;
                                    break;
                                }
                            }
                        }
                        if !ok {
                            self.diagnostics.push(Diagnostic::error(
                                "E0004",
                                "invalid hex escape in character literal",
                                Span::new(esc_start, self.pos),
                            ));
                        }
                    }
                    'u' if self.peek_byte() == Some(b'{') => {
                        raw.push('{');
                        self.pos += 1;
                        let mut digits = 0usize;
                        while let Some(h) = self.peek_byte() {
                            if h.is_ascii_hexdigit() {
                                raw.push(h as char);
                                self.pos += 1;
                                digits += 1;
                            } else {
                                break;
                            }
                        }
                        if self.peek_byte() == Some(b'}') && (1..=6).contains(&digits) {
                            raw.push('}');
                            self.pos += 1;
                        } else {
                            self.diagnostics.push(Diagnostic::error(
                                "E0004",
                                "invalid unicode escape in character literal",
                                Span::new(esc_start, self.pos),
                            ));
                        }
                    }
                    other => {
                        self.diagnostics.push(Diagnostic::error(
                            "E0004",
                            format!("unknown character escape '\\{other}'"),
                            Span::new(esc_start, self.pos),
                        ));
                    }
                }
                char_count += 1;
            } else {
                let ch = self.src[self.pos..].chars().next().unwrap_or('\u{FFFD}');
                raw.push(ch);
                self.pos += ch.len_utf8();
                char_count += 1;
            }
        }
        self.diagnostics.push(Diagnostic::error(
            "E0004",
            "unterminated character literal",
            Span::new(start, self.pos),
        ));
    }

    fn lex_number(&mut self) {
        let start = self.pos;
        let mut is_float = false;

        // Handle hex / binary / octal prefixes
        if self.bytes[self.pos] == b'0' {
            if let Some(prefix) = self.peek_byte_at(1) {
                if matches!(prefix, b'x' | b'b' | b'o') {
                    self.pos += 2;
                    let mut digits = 0usize;
                    while let Some(b) = self.peek_byte() {
                        let valid_digit = match prefix {
                            b'x' => b.is_ascii_hexdigit(),
                            b'b' => matches!(b, b'0' | b'1'),
                            b'o' => matches!(b, b'0'..=b'7'),
                            _ => false,
                        };
                        if valid_digit {
                            digits += 1;
                            self.pos += 1;
                        } else if b == b'_' {
                            self.pos += 1;
                        } else {
                            break;
                        }
                    }
                    if digits == 0 {
                        self.diagnostics.push(Diagnostic::error(
                            "E0004",
                            "numeric literal missing digits after radix prefix",
                            Span::new(start, self.pos),
                        ));
                        return;
                    }
                    if matches!(prefix, b'b' | b'o')
                        && self.peek_byte().is_some_and(|b| b.is_ascii_digit())
                    {
                        self.pos += 1;
                        self.diagnostics.push(Diagnostic::error(
                            "E0004",
                            "invalid digit for base literal",
                            Span::new(start, self.pos),
                        ));
                        return;
                    }
                    self.consume_ident_suffix();
                    let text = self.src[start..self.pos].to_string();
                    self.tokens.push(Token::new(
                        TokenKind::IntLit(text),
                        Span::new(start, self.pos),
                    ));
                    return;
                }
            }
        }

        while let Some(b) = self.peek_byte() {
            if b.is_ascii_digit() || b == b'_' {
                self.pos += 1;
            } else {
                break;
            }
        }

        // Check for fractional part (avoid consuming `..` range operator)
        if self.peek_byte() == Some(b'.')
            && self
                .peek_byte_at(1)
                .is_some_and(|next| next.is_ascii_digit())
        {
            is_float = true;
            self.pos += 1;
            while let Some(b) = self.peek_byte() {
                if b.is_ascii_digit() || b == b'_' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }

        // Optional exponent
        if matches!(self.peek_byte(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek_byte(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let mut exp_digits = 0usize;
            while let Some(b) = self.peek_byte() {
                if b.is_ascii_digit() {
                    exp_digits += 1;
                    self.pos += 1;
                } else if b == b'_' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
            if exp_digits == 0 {
                self.diagnostics.push(Diagnostic::error(
                    "E0004",
                    "expected at least one digit in exponent",
                    Span::new(start, self.pos),
                ));
                return;
            }
        }

        self.consume_ident_suffix();
        let text = self.src[start..self.pos].to_string();
        let kind = if is_float {
            TokenKind::FloatLit(text)
        } else {
            TokenKind::IntLit(text)
        };
        self.tokens
            .push(Token::new(kind, Span::new(start, self.pos)));
    }

    fn consume_ident_suffix(&mut self) {
        if self
            .peek_byte()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        {
            while let Some(b) = self.peek_byte() {
                if b.is_ascii_alphanumeric() || b == b'_' {
                    self.pos += 1;
                } else {
                    break;
                }
            }
        }
    }

    fn lex_ident_or_keyword(&mut self) {
        let start = self.pos;
        let is_stmt_start = self.tokens.last().is_none_or(|t| {
            matches!(
                t.kind,
                TokenKind::Newline
                    | TokenKind::Indent
                    | TokenKind::Dedent
                    | TokenKind::DocComment(_)
                    | TokenKind::Comment(_)
                    | TokenKind::Attribute(_)
                    | TokenKind::MacroDef { .. }
                    | TokenKind::RawRust(_)
            )
        });
        while self.pos < self.bytes.len() {
            let ch = self.src[self.pos..].chars().next().unwrap_or('\0');
            if ch.is_alphanumeric() || ch == '_' {
                self.pos += ch.len_utf8();
            } else {
                break;
            }
        }
        let word = &self.src[start..self.pos];
        if word == "rust"
            && self.bracket_depth == 0
            && is_stmt_start
            && self.try_lex_raw_rust(start)
        {
            return;
        }
        if word == "macro"
            && self.bracket_depth == 0
            && is_stmt_start
            && self.try_lex_macro_def(start)
        {
            return;
        }
        let kind = match word {
            "public" => TokenKind::Public,
            "function" => TokenKind::Function,
            "let" => TokenKind::Let,
            "mutable" => TokenKind::Mutable,
            "borrow" => TokenKind::Borrow,
            "lifetime" => TokenKind::Lifetime,
            "import" => TokenKind::Import,
            "module" => TokenKind::Module,
            "as" => TokenKind::As,
            "struct" => TokenKind::Struct,
            "enum" => TokenKind::Enum,
            "implement" => TokenKind::Implement,
            "trait" => TokenKind::Trait,
            "type" => TokenKind::Type,
            "return" => TokenKind::Return,
            "if" => TokenKind::If,
            "elif" => TokenKind::Elif,
            "else" => TokenKind::Else,
            "while" => TokenKind::While,
            "for" => TokenKind::For,
            "in" => TokenKind::In,
            "loop" => TokenKind::Loop,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "match" => TokenKind::Match,
            "case" => TokenKind::Case,
            "try" => TokenKind::Try,
            "dynamic" => TokenKind::Dynamic,
            "lambda" => TokenKind::Lambda,
            "move" => TokenKind::Move,
            "async" => TokenKind::Async,
            "await" => TokenKind::Await,
            "unsafe" => TokenKind::Unsafe,
            "const" => TokenKind::Const,
            "extern" => TokenKind::Extern,
            "static" => TokenKind::Static,
            "where" => TokenKind::Where,
            "and" => TokenKind::And,
            "or" => TokenKind::Or,
            "not" => TokenKind::Not,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "pass" => TokenKind::Pass,
            _ => TokenKind::Ident(word.to_string()),
        };
        self.tokens
            .push(Token::new(kind, Span::new(start, self.pos)));
    }

    fn try_lex_raw_rust(&mut self, start: usize) -> bool {
        let mut cursor = self.pos;
        if self.bytes.get(cursor) != Some(&b':') {
            return false;
        }
        cursor += 1;
        let Some(body) = self.scan_indented_raw_block(start, cursor, "rust:") else {
            return false;
        };
        if let Some(body) = body {
            self.tokens.push(Token::new(
                TokenKind::RawRust(body),
                Span::new(start, self.pos),
            ));
        }
        true
    }

    fn try_lex_macro_def(&mut self, start: usize) -> bool {
        let mut cursor = self.pos;
        while matches!(self.bytes.get(cursor), Some(b' ')) {
            cursor += 1;
        }
        if cursor == self.pos {
            return false;
        }
        let name_start = cursor;
        while let Some(&b) = self.bytes.get(cursor) {
            if b.is_ascii_alphanumeric() || b == b'_' {
                cursor += 1;
            } else {
                break;
            }
        }
        if cursor == name_start || self.bytes.get(cursor) != Some(&b':') {
            return false;
        }
        let name = self.src[name_start..cursor].to_string();
        cursor += 1;
        let Some(body) = self.scan_indented_raw_block(start, cursor, &format!("macro {name}:"))
        else {
            return false;
        };
        if let Some(body) = body {
            self.tokens.push(Token::new(
                TokenKind::MacroDef { name, body },
                Span::new(start, self.pos),
            ));
        }
        true
    }

    fn scan_indented_raw_block(
        &mut self,
        start: usize,
        mut cursor: usize,
        header_label: &str,
    ) -> Option<Option<String>> {
        while matches!(self.bytes.get(cursor), Some(b' ')) {
            cursor += 1;
        }
        match self.bytes.get(cursor) {
            Some(b'\r') => {
                cursor += 1;
                if self.bytes.get(cursor) == Some(&b'\n') {
                    cursor += 1;
                }
            }
            Some(b'\n') => cursor += 1,
            _ => return None,
        }

        let base_indent = *self.indent_stack.last().unwrap_or(&0);
        let mut body_indent: Option<usize> = None;
        let mut lines = Vec::new();
        let mut scan = cursor;

        while scan < self.bytes.len() {
            let line_start = scan;
            let mut line_end = scan;
            while line_end < self.bytes.len() && !matches!(self.bytes[line_end], b'\n' | b'\r') {
                line_end += 1;
            }
            let raw_line = &self.src[line_start..line_end];
            let spaces = raw_line.bytes().take_while(|b| *b == b' ').count();
            let is_blank = raw_line.trim().is_empty();
            if !is_blank && spaces <= base_indent {
                break;
            }
            if !is_blank && body_indent.is_none() {
                body_indent = Some(spaces);
            }
            if is_blank {
                lines.push(String::new());
            } else {
                let strip = body_indent.unwrap_or(base_indent + 4).min(spaces);
                lines.push(raw_line[strip..].to_string());
            }
            scan = line_end;
            if self.bytes.get(scan) == Some(&b'\r') {
                scan += 1;
            }
            if self.bytes.get(scan) == Some(&b'\n') {
                scan += 1;
            }
        }

        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        self.pos = scan;
        self.at_line_start = true;
        if body_indent.is_none() {
            self.diagnostics.push(Diagnostic::error(
                "E0101",
                format!("expected indented block after '{header_label}'"),
                Span::new(start, self.pos),
            ));
            return Some(None);
        }
        Some(Some(lines.join("\n")))
    }

    fn lex_punctuation(&mut self) {
        let start = self.pos;
        let b = self.bytes[self.pos];
        let next = self.peek_byte_at(1);
        let next2 = self.peek_byte_at(2);

        let (kind, len) = match (b, next, next2) {
            (b'.', Some(b'.'), Some(b'=')) => (TokenKind::DotDotEq, 3),
            (b'.', Some(b'.'), _) => (TokenKind::DotDot, 2),
            (b'.', _, _) => (TokenKind::Dot, 1),
            (b':', Some(b':'), _) => (TokenKind::DoubleColon, 2),
            (b':', _, _) => (TokenKind::Colon, 1),
            (b';', _, _) => (TokenKind::Semicolon, 1),
            (b'-', Some(b'>'), _) => (TokenKind::Arrow, 2),
            (b'-', Some(b'='), _) => (TokenKind::MinusEq, 2),
            (b'-', _, _) => (TokenKind::Minus, 1),
            (b'=', Some(b'>'), _) => (TokenKind::FatArrow, 2),
            (b'=', Some(b'='), _) => (TokenKind::EqEq, 2),
            (b'=', _, _) => (TokenKind::Eq, 1),
            (b'!', Some(b'='), _) => (TokenKind::NotEq, 2),
            (b'!', _, _) => {
                if self.try_lex_macro_args(start) {
                    return;
                }
                self.diagnostics.push(
                    Diagnostic::error(
                        "E0005",
                        "unexpected '!' operator",
                        Span::new(start, start + 1),
                    )
                    .with_hint("use 'not' for logical negation or '!=' for inequality"),
                );
                self.pos += 1;
                return;
            }
            (b'|', _, _) => (TokenKind::Pipe, 1),
            (b'<', Some(b'='), _) => (TokenKind::LtEq, 2),
            (b'<', _, _) => (TokenKind::Lt, 1),
            (b'>', Some(b'='), _) => (TokenKind::GtEq, 2),
            (b'>', _, _) => (TokenKind::Gt, 1),
            (b'+', Some(b'='), _) => (TokenKind::PlusEq, 2),
            (b'+', _, _) => (TokenKind::Plus, 1),
            (b'*', Some(b'='), _) => (TokenKind::StarEq, 2),
            (b'*', _, _) => (TokenKind::Star, 1),
            (b'/', Some(b'='), _) => (TokenKind::SlashEq, 2),
            (b'/', _, _) => (TokenKind::Slash, 1),
            (b'%', _, _) => (TokenKind::Percent, 1),
            (b'?', _, _) => (TokenKind::Question, 1),
            (b',', _, _) => (TokenKind::Comma, 1),
            (b'(', _, _) => {
                self.bracket_depth += 1;
                (TokenKind::LParen, 1)
            }
            (b')', _, _) => {
                self.bracket_depth = self.bracket_depth.saturating_sub(1);
                (TokenKind::RParen, 1)
            }
            (b'[', _, _) => {
                self.bracket_depth += 1;
                (TokenKind::LBracket, 1)
            }
            (b']', _, _) => {
                self.bracket_depth = self.bracket_depth.saturating_sub(1);
                (TokenKind::RBracket, 1)
            }
            (b'{', _, _) => {
                self.bracket_depth += 1;
                (TokenKind::LBrace, 1)
            }
            (b'}', _, _) => {
                self.bracket_depth = self.bracket_depth.saturating_sub(1);
                (TokenKind::RBrace, 1)
            }
            _ => {
                self.pos += 1;
                return;
            }
        };

        self.pos += len;
        self.tokens
            .push(Token::new(kind, Span::new(start, self.pos)));
    }
    fn try_lex_macro_args(&mut self, start: usize) -> bool {
        let preceded_by_ident = self
            .tokens
            .last()
            .is_some_and(|t| matches!(t.kind, TokenKind::Ident(_)) && t.span.end == start);
        if !preceded_by_ident {
            return false;
        }
        let mut cursor = start + 1;
        while matches!(self.bytes.get(cursor), Some(b' ')) {
            cursor += 1;
        }
        let Some(&open_byte) = self.bytes.get(cursor) else {
            return false;
        };
        let (open_delim, close_byte) = match open_byte {
            b'(' => ('(', b')'),
            b'[' => ('[', b']'),
            b'{' => ('{', b'}'),
            _ => return false,
        };
        cursor += 1;
        let body_start = cursor;
        let mut stack = vec![close_byte];
        let mut in_str = false;
        let mut in_char = false;

        while cursor < self.bytes.len() && !stack.is_empty() {
            if stack.len() > 64 {
                self.diagnostics.push(Diagnostic::error(
                    "E0002",
                    "macro invocation nesting depth exceeded",
                    Span::new(start, cursor),
                ));
                self.pos = cursor;
                return true;
            }
            let b = self.bytes[cursor];
            if in_str {
                if b == b'\\' && cursor + 1 < self.bytes.len() {
                    let ch = self.src[cursor + 1..].chars().next().unwrap_or('\0');
                    cursor += 1 + ch.len_utf8();
                    continue;
                }
                if b == b'"' {
                    in_str = false;
                }
                cursor += 1;
                continue;
            }
            if in_char {
                if b == b'\\' && cursor + 1 < self.bytes.len() {
                    let ch = self.src[cursor + 1..].chars().next().unwrap_or('\0');
                    cursor += 1 + ch.len_utf8();
                    continue;
                }
                if b == b'\'' {
                    in_char = false;
                }
                cursor += 1;
                continue;
            }
            match b {
                b'"' => {
                    in_str = true;
                    cursor += 1;
                }
                b'\'' => {
                    // Only treat `'...'` as a char literal; leave lifetimes `'a` untouched.
                    if self.bytes.get(cursor + 1) == Some(&b'\\')
                        || self.bytes.get(cursor + 2) == Some(&b'\'')
                    {
                        in_char = true;
                    }
                    cursor += 1;
                }
                b'/' if self.bytes.get(cursor + 1) == Some(&b'/') => {
                    while cursor < self.bytes.len() && !matches!(self.bytes[cursor], b'\n' | b'\r')
                    {
                        cursor += 1;
                    }
                }
                b'(' => {
                    stack.push(b')');
                    cursor += 1;
                }
                b'[' => {
                    stack.push(b']');
                    cursor += 1;
                }
                b'{' => {
                    stack.push(b'}');
                    cursor += 1;
                }
                b')' | b']' | b'}' => {
                    if stack.last() == Some(&b) {
                        stack.pop();
                    } else {
                        self.diagnostics.push(Diagnostic::error(
                            "E0004",
                            "mismatched delimiter in macro invocation",
                            Span::new(start, cursor + 1),
                        ));
                        self.pos = cursor + 1;
                        return true;
                    }
                    cursor += 1;
                }
                _ => {
                    let ch = self.src[cursor..].chars().next().unwrap_or('\0');
                    cursor += ch.len_utf8();
                }
            }
        }

        if !stack.is_empty() {
            self.diagnostics.push(Diagnostic::error(
                "E0004",
                "unterminated macro invocation",
                Span::new(start, cursor),
            ));
            self.pos = cursor;
            return true;
        }
        let body = self.src[body_start..cursor - 1].to_string();
        self.pos = cursor;
        self.tokens.push(Token::new(
            TokenKind::MacroArgs {
                delim: open_delim,
                body,
            },
            Span::new(start, self.pos),
        ));
        true
    }
}

fn normalize_attr_paths(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut chars = raw.chars().peekable();
    let mut in_str = false;
    let mut in_char = false;

    while let Some(ch) = chars.next() {
        if in_str {
            out.push(ch);
            if ch == '\\' {
                if let Some(esc) = chars.next() {
                    out.push(esc);
                }
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if in_char {
            out.push(ch);
            if ch == '\\' {
                if let Some(esc) = chars.next() {
                    out.push(esc);
                }
            } else if ch == '\'' {
                in_char = false;
            }
            continue;
        }
        match ch {
            '"' => {
                in_str = true;
                out.push('"');
            }
            '\'' => {
                in_char = true;
                out.push('\'');
            }
            '.' => out.push_str("::"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexes_indentation_and_dedents() {
        let src = "function main():\n    if true:\n        print(\"hi\")\n    return\n";
        let tokens = lex(src).expect("should lex");
        let kinds: Vec<TokenKind> = tokens.into_iter().map(|t| t.kind).collect();
        assert!(kinds.contains(&TokenKind::Indent));
        assert_eq!(kinds.iter().filter(|k| **k == TokenKind::Indent).count(), 2);
        assert_eq!(kinds.iter().filter(|k| **k == TokenKind::Dedent).count(), 2);
        assert_eq!(kinds.last(), Some(&TokenKind::Eof));
    }

    #[test]
    fn rejects_tabs_and_bad_dedent() {
        let tab_err = lex("function main():\n\tprint(\"x\")\n").unwrap_err();
        assert_eq!(tab_err[0].code, "E0001");

        let dedent_err = lex("function main():\n    let x = 1\n  let y = 2\n").unwrap_err();
        assert_eq!(dedent_err[0].code, "E0003");
    }

    #[test]
    fn handles_implicit_line_continuation_in_brackets() {
        let src = "function add(\n    a: Int32,\n    b: Int32\n) -> Int32:\n    return a + b\n";
        let tokens = lex(src).expect("should lex multiline signature");
        let indent_count = tokens
            .iter()
            .filter(|t| t.kind == TokenKind::Indent)
            .count();
        assert_eq!(indent_count, 1);
    }

    #[test]
    fn distinguishes_range_from_float() {
        let tokens = lex("for i in 0..10:\n    pass\n").expect("should lex range");
        assert!(tokens.iter().any(|t| t.kind == TokenKind::DotDot));
        assert!(!tokens
            .iter()
            .any(|t| matches!(t.kind, TokenKind::FloatLit(_))));
    }

    #[test]
    fn rejects_unterminated_string_and_nul() {
        let str_err = lex("let s = \"abc\n").unwrap_err();
        assert_eq!(str_err[0].code, "E0004");

        let nul_err = lex("let x = 1\0").unwrap_err();
        assert_eq!(nul_err[0].code, "E0005");
    }

    #[test]
    fn handles_crlf_and_doc_comments() {
        let src = "## Doc line\r\n# ignored\r\nfunction f():\r\n    pass\r\n";
        let tokens = lex(src).expect("should lex CRLF");
        assert!(tokens
            .iter()
            .any(|t| t.kind == TokenKind::DocComment("Doc line".to_string())));
    }
}
