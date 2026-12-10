use simplerust_ast::*;
use simplerust_diagnostics::{Diagnostic, Span};
use simplerust_lexer::{Token, TokenKind};

const MAX_DEPTH: usize = 64;

static EOF_TOKEN: Token = Token {
    kind: TokenKind::Eof,
    span: Span::new(0, 0),
};

pub fn parse(tokens: &[Token]) -> Result<Program, Vec<Diagnostic>> {
    if tokens.is_empty() {
        return Ok(Program { items: Vec::new() });
    }
    let mut parser = Parser::new(tokens);
    let program = parser.parse_program();
    if parser.diagnostics.is_empty() {
        Ok(program)
    } else {
        Err(parser.diagnostics)
    }
}

struct Parser<'a> {
    tokens: &'a [Token],
    pos: usize,
    depth: usize,
    diagnostics: Vec<Diagnostic>,
}

impl<'a> Parser<'a> {
    fn new(tokens: &'a [Token]) -> Self {
        Self {
            tokens,
            pos: 0,
            depth: 0,
            diagnostics: Vec::new(),
        }
    }

    fn enter_depth(&mut self, span: Span) -> bool {
        if self.depth >= MAX_DEPTH {
            self.diagnostics.push(Diagnostic::error(
                "E0100",
                format!("maximum parser nesting depth ({MAX_DEPTH}) exceeded"),
                span,
            ));
            return false;
        }
        self.depth += 1;
        true
    }

    fn leave_depth(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn peek(&self) -> &Token {
        self.tokens
            .get(self.pos)
            .unwrap_or_else(|| self.tokens.last().unwrap_or(&EOF_TOKEN))
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.peek().kind
    }

    fn peek_offset(&self, offset: usize) -> &TokenKind {
        self.tokens
            .get(self.pos + offset)
            .map(|t| &t.kind)
            .unwrap_or(&TokenKind::Eof)
    }

    fn is_eof(&self) -> bool {
        matches!(self.peek_kind(), TokenKind::Eof)
    }

    fn advance(&mut self) -> Token {
        let tok = self.peek().clone();
        if !matches!(tok.kind, TokenKind::Eof) {
            self.pos += 1;
        }
        tok
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek_kind(), TokenKind::Newline) {
            self.pos += 1;
        }
    }

    fn eat(&mut self, expected: &TokenKind) -> bool {
        if self.peek_kind() == expected {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, expected: &TokenKind, msg: &str) -> Option<Token> {
        if self.peek_kind() == expected {
            Some(self.advance())
        } else {
            let tok = self.peek().clone();
            self.diagnostics
                .push(Diagnostic::error("E0101", msg, tok.span));
            None
        }
    }

    fn expect_ident(&mut self, msg: &str) -> Option<(String, Span)> {
        match self.peek_kind().clone() {
            TokenKind::Ident(name) => {
                let tok = self.advance();
                Some((name, tok.span))
            }
            _ => {
                let tok = self.peek().clone();
                self.diagnostics
                    .push(Diagnostic::error("E0101", msg, tok.span));
                None
            }
        }
    }

    fn expect_newline_or_eof(&mut self) {
        match self.peek_kind() {
            TokenKind::Newline | TokenKind::Dedent | TokenKind::Eof => {
                if matches!(self.peek_kind(), TokenKind::Newline) {
                    self.pos += 1;
                }
            }
            _ => {
                let span = self.peek().span;
                self.diagnostics
                    .push(Diagnostic::error("E0102", "expected end of line", span));
                self.synchronize_to_newline();
            }
        }
    }

    fn synchronize_to_newline(&mut self) {
        while !matches!(
            self.peek_kind(),
            TokenKind::Newline | TokenKind::Dedent | TokenKind::Eof
        ) {
            self.pos += 1;
        }
        if matches!(self.peek_kind(), TokenKind::Newline) {
            self.pos += 1;
        }
    }

    fn collect_docs_and_attrs(&mut self) -> (Vec<String>, Vec<String>, Vec<Attribute>) {
        let mut docs = Vec::new();
        let mut comments = Vec::new();
        let mut attrs = Vec::new();
        loop {
            self.skip_newlines();
            match self.peek_kind().clone() {
                TokenKind::DocComment(text) => {
                    docs.push(text);
                    self.pos += 1;
                }
                TokenKind::Comment(text) => {
                    comments.push(text);
                    self.pos += 1;
                }
                TokenKind::Attribute(raw) => {
                    let span = self.peek().span;
                    attrs.push(Attribute { raw, span });
                    self.pos += 1;
                }
                _ => break,
            }
        }
        (docs, comments, attrs)
    }

    fn collect_doc_comments(&mut self) -> Vec<String> {
        let mut docs = Vec::new();
        loop {
            self.skip_newlines();
            match self.peek_kind().clone() {
                TokenKind::DocComment(text) => {
                    docs.push(text);
                    self.pos += 1;
                }
                TokenKind::Comment(_) => {
                    self.pos += 1;
                }
                _ => break,
            }
        }
        docs
    }

    fn parse_program(&mut self) -> Program {
        let mut items = Vec::new();
        loop {
            let before = self.pos;
            let (docs, comments, attrs) = self.collect_docs_and_attrs();
            if self.is_eof() {
                break;
            }
            if let Some(item) = self.parse_item(docs, comments, attrs) {
                items.push(item);
            } else {
                self.synchronize_to_newline();
            }
            if self.pos == before && !self.is_eof() {
                self.pos += 1;
            }
        }
        Program { items }
    }

    fn parse_item(
        &mut self,
        doc_comments: Vec<String>,
        comments: Vec<String>,
        attributes: Vec<Attribute>,
    ) -> Option<Item> {
        let start = self.peek().span;
        match self.peek_kind().clone() {
            TokenKind::RawRust(raw) => {
                self.advance();
                Some(Item {
                    doc_comments,
                    comments,
                    attributes,
                    kind: ItemKind::RawRust(raw),
                    span: start,
                })
            }
            TokenKind::MacroDef { name, body } => {
                let end = self.advance().span;
                Some(Item {
                    doc_comments,
                    comments,
                    attributes,
                    kind: ItemKind::MacroDef(MacroDefDecl {
                        name,
                        body,
                        span: start.merge(end),
                    }),
                    span: start.merge(end),
                })
            }
            TokenKind::Import => {
                let decl = self.parse_import()?;
                let span = start.merge(decl.span);
                Some(Item {
                    doc_comments,
                    comments,
                    attributes,
                    kind: ItemKind::Import(decl),
                    span,
                })
            }
            TokenKind::Module => {
                let decl = self.parse_module(false, start)?;
                let span = decl.span;
                Some(Item {
                    doc_comments,
                    comments,
                    attributes,
                    kind: ItemKind::Module(decl),
                    span,
                })
            }
            TokenKind::Const => {
                let decl = self.parse_const_decl(false, start)?;
                let span = decl.span;
                Some(Item {
                    doc_comments,
                    comments,
                    attributes,
                    kind: ItemKind::Const(decl),
                    span,
                })
            }
            TokenKind::Static => {
                let decl = self.parse_static_decl(false, start)?;
                let span = decl.span;
                Some(Item {
                    doc_comments,
                    comments,
                    attributes,
                    kind: ItemKind::Static(decl),
                    span,
                })
            }
            TokenKind::Extern if !self.is_extern_fn() => {
                let decl = self.parse_extern_block(start)?;
                let span = decl.span;
                Some(Item {
                    doc_comments,
                    comments,
                    attributes,
                    kind: ItemKind::ExternBlock(decl),
                    span,
                })
            }
            TokenKind::Public => {
                self.advance();
                match self.peek_kind() {
                    TokenKind::Module => {
                        let decl = self.parse_module(true, start)?;
                        let span = decl.span;
                        Some(Item {
                            doc_comments,
                            comments,
                            attributes,
                            kind: ItemKind::Module(decl),
                            span,
                        })
                    }
                    TokenKind::Const => {
                        let decl = self.parse_const_decl(true, start)?;
                        let span = decl.span;
                        Some(Item {
                            doc_comments,
                            comments,
                            attributes,
                            kind: ItemKind::Const(decl),
                            span,
                        })
                    }
                    TokenKind::Static => {
                        let decl = self.parse_static_decl(true, start)?;
                        let span = decl.span;
                        Some(Item {
                            doc_comments,
                            comments,
                            attributes,
                            kind: ItemKind::Static(decl),
                            span,
                        })
                    }
                    TokenKind::Function | TokenKind::Async | TokenKind::Extern => {
                        let decl = self.parse_function(true, start)?;
                        let span = decl.span;
                        Some(Item {
                            doc_comments,
                            comments,
                            attributes,
                            kind: ItemKind::Function(decl),
                            span,
                        })
                    }
                    TokenKind::Struct => {
                        let decl = self.parse_struct(true, start)?;
                        let span = decl.span;
                        Some(Item {
                            doc_comments,
                            comments,
                            attributes,
                            kind: ItemKind::Struct(decl),
                            span,
                        })
                    }
                    TokenKind::Enum => {
                        let decl = self.parse_enum(true, start)?;
                        let span = decl.span;
                        Some(Item {
                            doc_comments,
                            comments,
                            attributes,
                            kind: ItemKind::Enum(decl),
                            span,
                        })
                    }
                    TokenKind::Trait => {
                        let decl = self.parse_trait(true, start)?;
                        let span = decl.span;
                        Some(Item {
                            doc_comments,
                            comments,
                            attributes,
                            kind: ItemKind::Trait(decl),
                            span,
                        })
                    }
                    _ => {
                        let span = self.peek().span;
                        self.diagnostics.push(Diagnostic::error(
                            "E0103",
                            "expected 'function', 'struct', 'enum', 'trait', 'const', 'static', or 'module' after 'public'",
                            span,
                        ));
                        None
                    }
                }
            }
            TokenKind::Function | TokenKind::Async | TokenKind::Extern => {
                let decl = self.parse_function(false, start)?;
                let span = decl.span;
                Some(Item {
                    doc_comments,
                    comments,
                    attributes,
                    kind: ItemKind::Function(decl),
                    span,
                })
            }
            TokenKind::Struct => {
                let decl = self.parse_struct(false, start)?;
                let span = decl.span;
                Some(Item {
                    doc_comments,
                    comments,
                    attributes,
                    kind: ItemKind::Struct(decl),
                    span,
                })
            }
            TokenKind::Enum => {
                let decl = self.parse_enum(false, start)?;
                let span = decl.span;
                Some(Item {
                    doc_comments,
                    comments,
                    attributes,
                    kind: ItemKind::Enum(decl),
                    span,
                })
            }
            TokenKind::Trait => {
                let decl = self.parse_trait(false, start)?;
                let span = decl.span;
                Some(Item {
                    doc_comments,
                    comments,
                    attributes,
                    kind: ItemKind::Trait(decl),
                    span,
                })
            }
            TokenKind::Implement => {
                let decl = self.parse_impl(start)?;
                let span = decl.span;
                Some(Item {
                    doc_comments,
                    comments,
                    attributes,
                    kind: ItemKind::Impl(decl),
                    span,
                })
            }
            TokenKind::Ident(first) => {
                let mut path = vec![first];
                self.advance();
                while matches!(self.peek_kind(), TokenKind::Dot | TokenKind::DoubleColon) {
                    self.advance();
                    let (seg, _) = self.expect_ident("expected macro path segment")?;
                    path.push(seg);
                }
                if let TokenKind::MacroArgs { delim, body } = self.peek_kind().clone() {
                    let m_span = self.advance().span;
                    self.expect_newline_or_eof();
                    Some(Item {
                        doc_comments,
                        comments,
                        attributes,
                        kind: ItemKind::MacroCall { path, delim, body },
                        span: start.merge(m_span),
                    })
                } else {
                    self.diagnostics.push(Diagnostic::error(
                        "E0103",
                        "expected top-level item ('import', 'module', 'function', 'struct', 'enum', 'trait', 'implement', 'const', 'static', 'macro', or 'extern')",
                        start,
                    ));
                    None
                }
            }
            _ => {
                self.diagnostics.push(Diagnostic::error(
                    "E0103",
                    "expected top-level item ('import', 'module', 'function', 'struct', 'enum', 'trait', 'implement', 'const', 'static', 'macro', or 'extern')",
                    start,
                ));
                None
            }
        }
    }

    fn is_extern_fn(&self) -> bool {
        let mut offset = 1;
        if matches!(self.peek_offset(offset), TokenKind::StringLit(_)) {
            offset += 1;
        }
        matches!(
            self.peek_offset(offset),
            TokenKind::Function | TokenKind::Async
        )
    }

    fn parse_const_decl(&mut self, is_public: bool, start: Span) -> Option<ConstDecl> {
        self.advance(); // 'const'
        let (name, _) = self.expect_ident("expected constant name")?;
        self.expect(&TokenKind::Colon, "expected ':' after constant name")?;
        let ty = self.parse_type()?;
        self.expect(&TokenKind::Eq, "expected '=' after constant type")?;
        let value = self.parse_expr()?;
        let end = value.span;
        self.expect_newline_or_eof();
        Some(ConstDecl {
            is_public,
            name,
            ty,
            value,
            span: start.merge(end),
        })
    }

    fn parse_static_decl(&mut self, is_public: bool, start: Span) -> Option<StaticDecl> {
        self.advance(); // 'static'
        let is_mutable = self.eat(&TokenKind::Mutable);
        let (name, _) = self.expect_ident("expected static name")?;
        self.expect(&TokenKind::Colon, "expected ':' after static name")?;
        let ty = self.parse_type()?;
        self.expect(&TokenKind::Eq, "expected '=' after static type")?;
        let value = self.parse_expr()?;
        let end = value.span;
        self.expect_newline_or_eof();
        Some(StaticDecl {
            is_public,
            is_mutable,
            name,
            ty,
            value,
            span: start.merge(end),
        })
    }

    fn parse_extern_block(&mut self, start: Span) -> Option<ExternBlockDecl> {
        self.advance(); // 'extern'
        let abi = if let TokenKind::StringLit(s) = self.peek_kind().clone() {
            self.advance();
            s
        } else {
            "C".to_string()
        };
        self.expect(&TokenKind::Colon, "expected ':' after extern ABI")?;
        self.expect_newline_or_eof();
        self.expect(&TokenKind::Indent, "expected indented extern declarations")?;

        let mut functions = Vec::new();
        let mut end = start;
        loop {
            let before = self.pos;
            let docs = self.collect_doc_comments();
            if self.eat(&TokenKind::Dedent) || self.is_eof() {
                break;
            }
            let f_start = self.peek().span;
            if self
                .expect(
                    &TokenKind::Function,
                    "expected 'function' inside extern block",
                )
                .is_none()
            {
                self.synchronize_to_newline();
                if self.pos == before && !self.is_eof() {
                    self.pos += 1;
                }
                continue;
            }
            let Some((f_name, _)) = self.expect_ident("expected extern function name") else {
                self.synchronize_to_newline();
                continue;
            };
            if self
                .expect(
                    &TokenKind::LParen,
                    "expected '(' after extern function name",
                )
                .is_none()
            {
                self.synchronize_to_newline();
                continue;
            }
            let mut params = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                let Some(p) = self.parse_param() else {
                    break;
                };
                params.push(p);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            let Some(close) = self.expect(&TokenKind::RParen, "expected ')' after parameters")
            else {
                self.synchronize_to_newline();
                continue;
            };
            let mut f_end = close.span;
            let return_type = if self.eat(&TokenKind::Arrow) {
                let Some(ty) = self.parse_type() else {
                    self.synchronize_to_newline();
                    continue;
                };
                f_end = ty.span;
                Some(ty)
            } else {
                None
            };
            self.expect_newline_or_eof();
            let span = f_start.merge(f_end);
            end = span;
            functions.push(ExternFnSig {
                doc_comments: docs,
                name: f_name,
                params,
                return_type,
                span,
            });
            if self.pos == before && !self.is_eof() {
                self.pos += 1;
            }
        }
        Some(ExternBlockDecl {
            abi,
            functions,
            span: start.merge(end),
        })
    }

    fn parse_where_clause(&mut self) -> Option<Vec<WherePredicate>> {
        if !self.eat(&TokenKind::Where) {
            return Some(Vec::new());
        }
        let mut predicates = Vec::new();
        loop {
            let p_start = self.peek().span;
            let ty = self.parse_type()?;
            self.expect(&TokenKind::Colon, "expected ':' in where predicate")?;
            let mut bounds = Vec::new();
            let mut p_end;
            loop {
                let b = self.parse_type()?;
                p_end = b.span;
                bounds.push(b);
                if !self.eat(&TokenKind::Plus) {
                    break;
                }
            }
            predicates.push(WherePredicate {
                ty,
                bounds,
                span: p_start.merge(p_end),
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
            if matches!(
                self.peek_kind(),
                TokenKind::Colon | TokenKind::Newline | TokenKind::Eof
            ) {
                break;
            }
        }
        Some(predicates)
    }

    fn parse_module(&mut self, is_public: bool, start: Span) -> Option<ModuleDecl> {
        self.advance(); // 'module'
        let (name, end) = self.expect_ident("expected module name after 'module'")?;
        self.expect_newline_or_eof();
        Some(ModuleDecl {
            is_public,
            name,
            span: start.merge(end),
        })
    }

    fn parse_import(&mut self) -> Option<ImportDecl> {
        let start = self.advance().span; // 'import'
        let mut path = Vec::new();
        let (first, mut end) = self.expect_ident("expected module path after 'import'")?;
        path.push(first);
        while self.eat(&TokenKind::Dot) || self.eat(&TokenKind::DoubleColon) {
            let (seg, seg_span) = self.expect_ident("expected path segment after '.'")?;
            path.push(seg);
            end = seg_span;
        }

        let mut alias = None;
        let mut items = Vec::new();

        if self.eat(&TokenKind::As) {
            let (a, a_span) = self.expect_ident("expected alias name after 'as'")?;
            alias = Some(a);
            end = a_span;
        } else if self.eat(&TokenKind::Colon) {
            loop {
                let (name, n_span) = self.expect_ident("expected imported symbol name")?;
                end = n_span;
                let item_alias = if self.eat(&TokenKind::As) {
                    let (a, a_span) = self.expect_ident("expected alias after 'as'")?;
                    end = a_span;
                    Some(a)
                } else {
                    None
                };
                items.push(ImportItem {
                    name,
                    alias: item_alias,
                });
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
        }

        self.expect_newline_or_eof();
        Some(ImportDecl {
            path,
            alias,
            items,
            span: start.merge(end),
        })
    }

    fn expect_lifetime_name(&mut self, msg: &str) -> Option<(String, Span)> {
        if matches!(self.peek_kind(), TokenKind::Static) {
            let span = self.advance().span;
            return Some(("static".to_string(), span));
        }
        self.expect_ident(msg)
    }

    fn parse_generic_params(&mut self) -> Option<Vec<GenericParam>> {
        if !self.eat(&TokenKind::LBracket) {
            return Some(Vec::new());
        }
        let mut params = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
            let p_start = self.peek().span;
            if self.eat(&TokenKind::Lifetime) {
                let (name, n_span) =
                    self.expect_lifetime_name("expected lifetime name after 'lifetime'")?;
                params.push(GenericParam {
                    kind: GenericParamKind::Lifetime(name),
                    span: p_start.merge(n_span),
                });
            } else if self.eat(&TokenKind::Const) {
                let (name, _) = self.expect_ident("expected const generic parameter name")?;
                self.expect(&TokenKind::Colon, "expected ':' after const generic name")?;
                let ty = self.parse_type()?;
                let end = ty.span;
                params.push(GenericParam {
                    kind: GenericParamKind::Const { name, ty },
                    span: p_start.merge(end),
                });
            } else {
                let (name, mut p_end) = self.expect_ident("expected generic parameter name")?;
                let mut bounds = Vec::new();
                if self.eat(&TokenKind::Colon) {
                    loop {
                        let ty = self.parse_type()?;
                        p_end = ty.span;
                        bounds.push(ty);
                        if !self.eat(&TokenKind::Plus) {
                            break;
                        }
                    }
                }
                params.push(GenericParam {
                    kind: GenericParamKind::Type { name, bounds },
                    span: p_start.merge(p_end),
                });
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(
            &TokenKind::RBracket,
            "expected ']' to close generic parameters",
        )?;
        Some(params)
    }

    fn parse_function(&mut self, is_public: bool, start: Span) -> Option<FunctionDecl> {
        let abi = if self.eat(&TokenKind::Extern) {
            if let TokenKind::StringLit(s) = self.peek_kind().clone() {
                self.advance();
                Some(s)
            } else {
                Some("C".to_string())
            }
        } else {
            None
        };
        let is_async = self.eat(&TokenKind::Async);
        self.expect(&TokenKind::Function, "expected 'function'")?;
        let (name, _) = self.expect_ident("expected function name")?;
        let generics = self.parse_generic_params()?;
        self.expect(&TokenKind::LParen, "expected '(' after function name")?;

        let mut params = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
            params.push(self.parse_param()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "expected ')' after parameters")?;

        let return_type = if self.eat(&TokenKind::Arrow) {
            Some(self.parse_type()?)
        } else {
            None
        };
        let where_clause = self.parse_where_clause()?;

        self.expect(&TokenKind::Colon, "expected ':' before function body")?;
        let body = self.parse_block()?;
        let end = body.last().map(|s| s.span).unwrap_or(start);

        Some(FunctionDecl {
            is_public,
            is_async,
            abi,
            name,
            generics,
            params,
            return_type,
            where_clause,
            body,
            span: start.merge(end),
        })
    }

    fn parse_param(&mut self) -> Option<Param> {
        let start = self.peek().span;
        if self.eat(&TokenKind::Borrow) {
            let lifetime = if self.eat(&TokenKind::Lifetime) {
                let (lt, _) =
                    self.expect_lifetime_name("expected lifetime name after 'lifetime'")?;
                Some(lt)
            } else {
                None
            };
            let is_mutable = self.eat(&TokenKind::Mutable);
            if let TokenKind::Ident(name) = self.peek_kind() {
                if name == "self" {
                    let tok = self.advance();
                    return Some(Param::SelfParam {
                        lifetime,
                        is_borrow: true,
                        is_mutable,
                        span: start.merge(tok.span),
                    });
                }
            }
            let span = self.peek().span;
            self.diagnostics.push(Diagnostic::error(
                "E0104",
                "expected 'self' after 'borrow' in parameter",
                span,
            ));
            return None;
        }

        let is_mutable = self.eat(&TokenKind::Mutable);
        let (name, n_span) = self.expect_ident("expected parameter name")?;
        if name == "self" && !matches!(self.peek_kind(), TokenKind::Colon) {
            return Some(Param::SelfParam {
                lifetime: None,
                is_borrow: false,
                is_mutable,
                span: start.merge(n_span),
            });
        }
        self.expect(&TokenKind::Colon, "expected ':' after parameter name")?;
        let ty = self.parse_type()?;
        let span = start.merge(ty.span);
        Some(Param::Typed {
            is_mutable,
            name,
            ty,
            span,
        })
    }

    fn parse_struct(&mut self, is_public: bool, start: Span) -> Option<StructDecl> {
        self.advance(); // 'struct'
        let (name, _) = self.expect_ident("expected struct name")?;
        let generics = self.parse_generic_params()?;

        if self.eat(&TokenKind::LParen) {
            let mut tuple_fields = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                let f_start = self.peek().span;
                let f_pub = self.eat(&TokenKind::Public);
                let ty = self.parse_type()?;
                let f_span = f_start.merge(ty.span);
                tuple_fields.push(TupleField {
                    doc_comments: Vec::new(),
                    is_public: f_pub,
                    ty,
                    span: f_span,
                });
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            let close =
                self.expect(&TokenKind::RParen, "expected ')' after tuple struct fields")?;
            let where_clause = self.parse_where_clause()?;
            let end = where_clause.last().map(|w| w.span).unwrap_or(close.span);
            self.expect_newline_or_eof();
            return Some(StructDecl {
                is_public,
                name,
                generics,
                where_clause,
                is_tuple: true,
                fields: Vec::new(),
                tuple_fields,
                span: start.merge(end),
            });
        }

        let where_clause = self.parse_where_clause()?;
        self.expect(&TokenKind::Colon, "expected ':' after struct header")?;
        self.expect_newline_or_eof();
        self.expect(&TokenKind::Indent, "expected indented struct fields")?;

        let mut fields = Vec::new();
        loop {
            let before = self.pos;
            let doc_comments = self.collect_doc_comments();
            if self.eat(&TokenKind::Dedent) || self.is_eof() {
                break;
            }
            if self.eat(&TokenKind::Pass) {
                self.expect_newline_or_eof();
                continue;
            }
            let f_start = self.peek().span;
            let f_pub = self.eat(&TokenKind::Public);
            if let Some((f_name, _)) = self.expect_ident("expected struct field name") {
                if self
                    .expect(&TokenKind::Colon, "expected ':' after field name")
                    .is_some()
                {
                    if let Some(ty) = self.parse_type() {
                        let f_span = f_start.merge(ty.span);
                        self.expect_newline_or_eof();
                        fields.push(StructField {
                            doc_comments,
                            is_public: f_pub,
                            name: f_name,
                            ty,
                            span: f_span,
                        });
                    } else {
                        self.synchronize_to_newline();
                    }
                } else {
                    self.synchronize_to_newline();
                }
            } else {
                self.synchronize_to_newline();
            }
            if self.pos == before && !self.is_eof() {
                self.pos += 1;
            }
        }

        let end = fields.last().map(|f| f.span).unwrap_or(start);
        Some(StructDecl {
            is_public,
            name,
            generics,
            where_clause,
            is_tuple: false,
            fields,
            tuple_fields: Vec::new(),
            span: start.merge(end),
        })
    }

    fn parse_enum(&mut self, is_public: bool, start: Span) -> Option<EnumDecl> {
        self.advance(); // 'enum'
        let (name, _) = self.expect_ident("expected enum name")?;
        let generics = self.parse_generic_params()?;
        let where_clause = self.parse_where_clause()?;
        self.expect(&TokenKind::Colon, "expected ':' after enum header")?;
        self.expect_newline_or_eof();
        self.expect(&TokenKind::Indent, "expected indented enum variants")?;

        let mut variants = Vec::new();
        loop {
            let before = self.pos;
            let doc_comments = self.collect_doc_comments();
            if self.eat(&TokenKind::Dedent) || self.is_eof() {
                break;
            }
            let v_start = self.peek().span;
            let Some((v_name, mut v_end)) = self.expect_ident("expected enum variant name") else {
                self.synchronize_to_newline();
                if self.pos == before && !self.is_eof() {
                    self.pos += 1;
                }
                continue;
            };
            let kind = if self.eat(&TokenKind::LParen) {
                let mut types = Vec::new();
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    types.push(self.parse_type()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                let close = self.expect(&TokenKind::RParen, "expected ')' after tuple variant")?;
                v_end = close.span;
                self.expect_newline_or_eof();
                EnumVariantKind::Tuple(types)
            } else if self.eat(&TokenKind::Colon) {
                self.expect_newline_or_eof();
                self.expect(
                    &TokenKind::Indent,
                    "expected indented struct variant fields",
                )?;
                let mut fields = Vec::new();
                loop {
                    let f_before = self.pos;
                    let f_docs = self.collect_doc_comments();
                    if self.eat(&TokenKind::Dedent) || self.is_eof() {
                        break;
                    }
                    let f_start = self.peek().span;
                    let f_pub = self.eat(&TokenKind::Public);
                    if let Some((f_name, _)) = self.expect_ident("expected field name") {
                        if self
                            .expect(&TokenKind::Colon, "expected ':' after field name")
                            .is_some()
                        {
                            if let Some(ty) = self.parse_type() {
                                let f_span = f_start.merge(ty.span);
                                v_end = f_span;
                                self.expect_newline_or_eof();
                                fields.push(StructField {
                                    doc_comments: f_docs,
                                    is_public: f_pub,
                                    name: f_name,
                                    ty,
                                    span: f_span,
                                });
                            } else {
                                self.synchronize_to_newline();
                            }
                        } else {
                            self.synchronize_to_newline();
                        }
                    } else {
                        self.synchronize_to_newline();
                    }
                    if self.pos == f_before && !self.is_eof() {
                        self.pos += 1;
                    }
                }
                EnumVariantKind::Struct(fields)
            } else {
                self.expect_newline_or_eof();
                EnumVariantKind::Unit
            };

            variants.push(EnumVariant {
                doc_comments,
                name: v_name,
                kind,
                span: v_start.merge(v_end),
            });
            if self.pos == before && !self.is_eof() {
                self.pos += 1;
            }
        }

        let end = variants.last().map(|v| v.span).unwrap_or(start);
        Some(EnumDecl {
            is_public,
            name,
            generics,
            where_clause,
            variants,
            span: start.merge(end),
        })
    }

    fn parse_trait(&mut self, is_public: bool, start: Span) -> Option<TraitDecl> {
        self.advance(); // 'trait'
        let (name, _) = self.expect_ident("expected trait name")?;
        let generics = self.parse_generic_params()?;
        let where_clause = self.parse_where_clause()?;
        self.expect(&TokenKind::Colon, "expected ':' after trait header")?;
        self.expect_newline_or_eof();
        self.expect(&TokenKind::Indent, "expected indented trait body")?;

        let mut assoc_types = Vec::new();
        let mut methods = Vec::new();
        let mut end = start;
        loop {
            let before = self.pos;
            let docs = self.collect_doc_comments();
            if self.eat(&TokenKind::Dedent) || self.is_eof() {
                break;
            }
            let m_start = self.peek().span;
            if self.eat(&TokenKind::Pass) {
                self.expect_newline_or_eof();
            } else if self.eat(&TokenKind::Type) {
                if let Some((t_name, mut t_end)) =
                    self.expect_ident("expected associated type name")
                {
                    let mut bounds = Vec::new();
                    if self.eat(&TokenKind::Colon) {
                        loop {
                            let Some(b_ty) = self.parse_type() else {
                                self.synchronize_to_newline();
                                break;
                            };
                            t_end = b_ty.span;
                            bounds.push(b_ty);
                            if !self.eat(&TokenKind::Plus) {
                                break;
                            }
                        }
                    }
                    self.expect_newline_or_eof();
                    let span = m_start.merge(t_end);
                    end = span;
                    assoc_types.push(AssocTypeDecl {
                        name: t_name,
                        bounds,
                        span,
                    });
                } else {
                    self.synchronize_to_newline();
                }
            } else if matches!(self.peek_kind(), TokenKind::Function) {
                if let Some(m) = self.parse_trait_method(docs, m_start) {
                    end = m.span;
                    methods.push(m);
                } else {
                    self.synchronize_to_newline();
                }
            } else {
                let span = self.peek().span;
                self.diagnostics.push(Diagnostic::error(
                    "E0105",
                    "expected 'type' or 'function' inside trait block",
                    span,
                ));
                self.synchronize_to_newline();
            }
            if self.pos == before && !self.is_eof() {
                self.pos += 1;
            }
        }

        Some(TraitDecl {
            is_public,
            name,
            generics,
            where_clause,
            assoc_types,
            methods,
            span: start.merge(end),
        })
    }

    fn parse_trait_method(
        &mut self,
        doc_comments: Vec<String>,
        start: Span,
    ) -> Option<TraitMethod> {
        self.advance(); // 'function'
        let (name, _) = self.expect_ident("expected trait method name")?;
        let generics = self.parse_generic_params()?;
        self.expect(&TokenKind::LParen, "expected '(' after trait method name")?;
        let mut params = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
            params.push(self.parse_param()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        let close = self.expect(&TokenKind::RParen, "expected ')' after parameters")?;
        let mut end = close.span;
        let return_type = if self.eat(&TokenKind::Arrow) {
            let ty = self.parse_type()?;
            end = ty.span;
            Some(ty)
        } else {
            None
        };
        let where_clause = self.parse_where_clause()?;
        if let Some(last_w) = where_clause.last() {
            end = last_w.span;
        }
        let body = if self.eat(&TokenKind::Colon) {
            let b = self.parse_block()?;
            if let Some(last) = b.last() {
                end = last.span;
            }
            Some(b)
        } else {
            self.expect_newline_or_eof();
            None
        };
        Some(TraitMethod {
            doc_comments,
            name,
            generics,
            params,
            return_type,
            where_clause,
            body,
            span: start.merge(end),
        })
    }

    fn parse_impl(&mut self, start: Span) -> Option<ImplDecl> {
        self.advance(); // 'implement'
        let generics = self.parse_generic_params()?;
        let first_ty = self.parse_type()?;
        let (trait_ty, target) =
            if self.peek_is_ident("for") || matches!(self.peek_kind(), TokenKind::For) {
                self.advance();
                let target_ty = self.parse_type()?;
                (Some(first_ty), target_ty)
            } else {
                (None, first_ty)
            };
        let where_clause = self.parse_where_clause()?;

        self.expect(&TokenKind::Colon, "expected ':' after implement header")?;
        self.expect_newline_or_eof();
        self.expect(
            &TokenKind::Indent,
            "expected indented methods in implement block",
        )?;

        let mut assoc_types = Vec::new();
        let mut methods = Vec::new();
        loop {
            let before = self.pos;
            let (docs, comments, attrs) = self.collect_docs_and_attrs();
            if self.eat(&TokenKind::Dedent) || self.is_eof() {
                break;
            }
            let m_start = self.peek().span;
            if self.eat(&TokenKind::Type) {
                if let Some((t_name, _)) = self.expect_ident("expected associated type name") {
                    if self
                        .expect(&TokenKind::Eq, "expected '=' in associated type binding")
                        .is_some()
                    {
                        if let Some(ty) = self.parse_type() {
                            let span = m_start.merge(ty.span);
                            self.expect_newline_or_eof();
                            assoc_types.push((t_name, ty, span));
                        } else {
                            self.synchronize_to_newline();
                        }
                    } else {
                        self.synchronize_to_newline();
                    }
                } else {
                    self.synchronize_to_newline();
                }
                if self.pos == before && !self.is_eof() {
                    self.pos += 1;
                }
                continue;
            }
            let is_public = self.eat(&TokenKind::Public);
            if matches!(
                self.peek_kind(),
                TokenKind::Function | TokenKind::Async | TokenKind::Extern
            ) {
                if let Some(func) = self.parse_function(is_public, m_start) {
                    let span = func.span;
                    methods.push(Item {
                        doc_comments: docs,
                        comments,
                        attributes: attrs,
                        kind: ItemKind::Function(func),
                        span,
                    });
                } else {
                    self.synchronize_to_newline();
                }
            } else {
                let span = self.peek().span;
                self.diagnostics.push(Diagnostic::error(
                    "E0105",
                    "expected 'type' or method ('function') inside implement block",
                    span,
                ));
                self.synchronize_to_newline();
            }
            if self.pos == before && !self.is_eof() {
                self.pos += 1;
            }
        }

        let end = methods
            .last()
            .map(|m| m.span)
            .or_else(|| assoc_types.last().map(|(_, _, sp)| *sp))
            .unwrap_or(start);
        Some(ImplDecl {
            generics,
            target,
            trait_ty,
            where_clause,
            assoc_types,
            methods,
            span: start.merge(end),
        })
    }

    fn peek_is_ident(&self, text: &str) -> bool {
        matches!(self.peek_kind(), TokenKind::Ident(s) if s == text)
    }

    fn parse_block(&mut self) -> Option<Vec<Stmt>> {
        let span = self.peek().span;
        if !self.enter_depth(span) {
            return None;
        }
        let res = self.parse_block_inner();
        self.leave_depth();
        res
    }

    fn parse_block_inner(&mut self) -> Option<Vec<Stmt>> {
        self.expect_newline_or_eof();
        self.expect(&TokenKind::Indent, "expected indented block")?;
        let mut stmts = Vec::new();
        loop {
            let before = self.pos;
            while matches!(
                self.peek_kind(),
                TokenKind::Newline | TokenKind::DocComment(_)
            ) {
                self.pos += 1;
            }
            if self.eat(&TokenKind::Dedent) || self.is_eof() {
                break;
            }
            if let Some(stmt) = self.parse_stmt() {
                stmts.push(stmt);
            } else {
                self.synchronize_to_newline();
            }
            if self.pos == before && !self.is_eof() {
                self.pos += 1;
            }
        }
        Some(stmts)
    }

    fn parse_stmt(&mut self) -> Option<Stmt> {
        let start = self.peek().span;
        match self.peek_kind().clone() {
            TokenKind::Comment(text) => {
                self.advance();
                Some(Stmt {
                    kind: StmtKind::Comment(text),
                    span: start,
                })
            }
            TokenKind::RawRust(raw) => {
                self.advance();
                Some(Stmt {
                    kind: StmtKind::RawRust(raw),
                    span: start,
                })
            }
            TokenKind::Let => self.parse_let_stmt(),
            TokenKind::Return => self.parse_return_stmt(),
            TokenKind::If => self.parse_if_stmt(),
            TokenKind::While => self.parse_while_stmt(),
            TokenKind::Loop => self.parse_loop_stmt(),
            TokenKind::For => self.parse_for_stmt(),
            TokenKind::Match => self.parse_match_stmt(),
            TokenKind::Unsafe => {
                self.advance();
                self.expect(&TokenKind::Colon, "expected ':' after 'unsafe'")?;
                let body = self.parse_block()?;
                let end = body.last().map(|s| s.span).unwrap_or(start);
                Some(Stmt {
                    kind: StmtKind::Unsafe { body },
                    span: start.merge(end),
                })
            }
            TokenKind::Break => {
                self.advance();
                self.expect_newline_or_eof();
                Some(Stmt {
                    kind: StmtKind::Break,
                    span: start,
                })
            }
            TokenKind::Continue => {
                self.advance();
                self.expect_newline_or_eof();
                Some(Stmt {
                    kind: StmtKind::Continue,
                    span: start,
                })
            }
            TokenKind::Pass => {
                self.advance();
                self.expect_newline_or_eof();
                Some(Stmt {
                    kind: StmtKind::Pass,
                    span: start,
                })
            }
            _ => {
                let expr = self.parse_expr()?;
                let op = match self.peek_kind() {
                    TokenKind::Eq => Some(AssignOp::Assign),
                    TokenKind::PlusEq => Some(AssignOp::AddAssign),
                    TokenKind::MinusEq => Some(AssignOp::SubAssign),
                    TokenKind::StarEq => Some(AssignOp::MulAssign),
                    TokenKind::SlashEq => Some(AssignOp::DivAssign),
                    _ => None,
                };
                if let Some(op) = op {
                    self.advance();
                    let value = self.parse_expr()?;
                    let span = start.merge(value.span);
                    self.expect_newline_or_eof();
                    Some(Stmt {
                        kind: StmtKind::Assign {
                            target: expr,
                            op,
                            value,
                        },
                        span,
                    })
                } else {
                    let span = expr.span;
                    self.expect_newline_or_eof();
                    Some(Stmt {
                        kind: StmtKind::Expr(expr),
                        span,
                    })
                }
            }
        }
    }

    fn parse_let_stmt(&mut self) -> Option<Stmt> {
        let start = self.advance().span; // 'let'
        let is_mutable = self.eat(&TokenKind::Mutable);
        let pattern = self.parse_pattern_or_tuple()?;
        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type()?)
        } else {
            None
        };
        self.expect(&TokenKind::Eq, "expected '=' in let binding")?;
        let value = self.parse_expr()?;
        let mut end = value.span;
        if !is_mutable && self.eat(&TokenKind::Else) {
            self.expect(&TokenKind::Colon, "expected ':' after 'else' in let-else")?;
            let else_body = self.parse_block()?;
            end = else_body.last().map(|s| s.span).unwrap_or(end);
            return Some(Stmt {
                kind: StmtKind::LetElse {
                    pattern,
                    ty,
                    value,
                    else_body,
                },
                span: start.merge(end),
            });
        }
        self.expect_newline_or_eof();
        Some(Stmt {
            kind: StmtKind::Let {
                is_mutable,
                pattern,
                ty,
                value,
            },
            span: start.merge(end),
        })
    }

    fn parse_return_stmt(&mut self) -> Option<Stmt> {
        let start = self.advance().span; // 'return'
        if matches!(
            self.peek_kind(),
            TokenKind::Newline | TokenKind::Dedent | TokenKind::Eof
        ) {
            self.expect_newline_or_eof();
            return Some(Stmt {
                kind: StmtKind::Return(None),
                span: start,
            });
        }
        let expr = self.parse_expr()?;
        let span = start.merge(expr.span);
        self.expect_newline_or_eof();
        Some(Stmt {
            kind: StmtKind::Return(Some(expr)),
            span,
        })
    }

    fn parse_if_stmt(&mut self) -> Option<Stmt> {
        let start = self.advance().span; // 'if'
        if self.eat(&TokenKind::Let) {
            let pattern = self.parse_pattern()?;
            self.expect(&TokenKind::Eq, "expected '=' in 'if let' condition")?;
            let expr = self.parse_expr()?;
            self.expect(&TokenKind::Colon, "expected ':' after 'if let' condition")?;
            let body = self.parse_block()?;
            let mut end = body.last().map(|s| s.span).unwrap_or(start);
            while matches!(self.peek_kind(), TokenKind::Comment(_)) {
                self.advance();
            }
            let else_branch = if self.eat(&TokenKind::Else) {
                self.expect(&TokenKind::Colon, "expected ':' after else")?;
                let b = self.parse_block()?;
                end = b.last().map(|s| s.span).unwrap_or(end);
                Some(b)
            } else {
                None
            };
            return Some(Stmt {
                kind: StmtKind::IfLet {
                    pattern,
                    expr,
                    body,
                    else_branch,
                },
                span: start.merge(end),
            });
        }

        let mut branches = Vec::new();
        let cond = self.parse_expr()?;
        self.expect(&TokenKind::Colon, "expected ':' after if condition")?;
        let body = self.parse_block()?;
        let mut end = body.last().map(|s| s.span).unwrap_or(start);
        branches.push((cond, body));

        loop {
            while matches!(self.peek_kind(), TokenKind::Comment(_)) {
                self.advance();
            }
            if !self.eat(&TokenKind::Elif) {
                break;
            }
            let c = self.parse_expr()?;
            self.expect(&TokenKind::Colon, "expected ':' after elif condition")?;
            let b = self.parse_block()?;
            end = b.last().map(|s| s.span).unwrap_or(end);
            branches.push((c, b));
        }

        let else_branch = if self.eat(&TokenKind::Else) {
            self.expect(&TokenKind::Colon, "expected ':' after else")?;
            let b = self.parse_block()?;
            end = b.last().map(|s| s.span).unwrap_or(end);
            Some(b)
        } else {
            None
        };

        Some(Stmt {
            kind: StmtKind::If {
                branches,
                else_branch,
            },
            span: start.merge(end),
        })
    }

    fn parse_while_stmt(&mut self) -> Option<Stmt> {
        let start = self.advance().span; // 'while'
        if self.eat(&TokenKind::Let) {
            let pattern = self.parse_pattern()?;
            self.expect(&TokenKind::Eq, "expected '=' in 'while let' condition")?;
            let expr = self.parse_expr()?;
            self.expect(
                &TokenKind::Colon,
                "expected ':' after 'while let' condition",
            )?;
            let body = self.parse_block()?;
            let end = body.last().map(|s| s.span).unwrap_or(start);
            return Some(Stmt {
                kind: StmtKind::WhileLet {
                    pattern,
                    expr,
                    body,
                },
                span: start.merge(end),
            });
        }
        let cond = self.parse_expr()?;
        self.expect(&TokenKind::Colon, "expected ':' after while condition")?;
        let body = self.parse_block()?;
        let end = body.last().map(|s| s.span).unwrap_or(start);
        Some(Stmt {
            kind: StmtKind::While { cond, body },
            span: start.merge(end),
        })
    }

    fn parse_loop_stmt(&mut self) -> Option<Stmt> {
        let start = self.advance().span; // 'loop'
        self.expect(&TokenKind::Colon, "expected ':' after loop")?;
        let body = self.parse_block()?;
        let end = body.last().map(|s| s.span).unwrap_or(start);
        Some(Stmt {
            kind: StmtKind::Loop { body },
            span: start.merge(end),
        })
    }

    fn parse_for_stmt(&mut self) -> Option<Stmt> {
        let start = self.advance().span; // 'for'
        let pattern = self.parse_pattern_or_tuple()?;
        self.expect(&TokenKind::In, "expected 'in' in for loop")?;
        let iter = self.parse_expr()?;
        self.expect(&TokenKind::Colon, "expected ':' after for header")?;
        let body = self.parse_block()?;
        let end = body.last().map(|s| s.span).unwrap_or(start);
        Some(Stmt {
            kind: StmtKind::For {
                pattern,
                iter,
                body,
            },
            span: start.merge(end),
        })
    }

    fn parse_match_stmt(&mut self) -> Option<Stmt> {
        let start = self.advance().span; // 'match'
        let expr = self.parse_expr()?;
        self.expect(&TokenKind::Colon, "expected ':' after match expression")?;
        self.expect_newline_or_eof();
        self.expect(&TokenKind::Indent, "expected indented case arms in match")?;

        let mut arms = Vec::new();
        loop {
            let before = self.pos;
            while matches!(
                self.peek_kind(),
                TokenKind::Newline | TokenKind::DocComment(_) | TokenKind::Comment(_)
            ) {
                self.pos += 1;
            }
            if self.eat(&TokenKind::Dedent) || self.is_eof() {
                break;
            }
            let arm_start = self.peek().span;
            if self
                .expect(&TokenKind::Case, "expected 'case' in match block")
                .is_none()
            {
                self.synchronize_to_newline();
                if self.pos == before && !self.is_eof() {
                    self.pos += 1;
                }
                continue;
            }
            let Some(pattern) = self.parse_pattern() else {
                self.synchronize_to_newline();
                if self.pos == before && !self.is_eof() {
                    self.pos += 1;
                }
                continue;
            };
            let guard = if self.eat(&TokenKind::If) {
                Some(self.parse_expr()?)
            } else {
                None
            };
            if self
                .expect(&TokenKind::Colon, "expected ':' after case pattern")
                .is_none()
            {
                self.synchronize_to_newline();
                if self.pos == before && !self.is_eof() {
                    self.pos += 1;
                }
                continue;
            }
            let Some(body) = self.parse_block() else {
                self.synchronize_to_newline();
                if self.pos == before && !self.is_eof() {
                    self.pos += 1;
                }
                continue;
            };
            let arm_end = body.last().map(|s| s.span).unwrap_or(arm_start);
            arms.push(MatchArm {
                pattern,
                guard,
                body,
                span: arm_start.merge(arm_end),
            });
            if self.pos == before && !self.is_eof() {
                self.pos += 1;
            }
        }

        let end = arms.last().map(|a| a.span).unwrap_or(start);
        Some(Stmt {
            kind: StmtKind::Match { expr, arms },
            span: start.merge(end),
        })
    }

    fn parse_type(&mut self) -> Option<Type> {
        let span = self.peek().span;
        if !self.enter_depth(span) {
            return None;
        }
        let res = self.parse_type_inner();
        self.leave_depth();
        res
    }

    fn parse_type_inner(&mut self) -> Option<Type> {
        let start = self.peek().span;
        if matches!(
            self.peek_kind(),
            TokenKind::IntLit(_) | TokenKind::True | TokenKind::False
        ) {
            let expr = self.parse_primary()?;
            let span = expr.span;
            return Some(Type {
                kind: TypeKind::ConstExpr(Box::new(expr)),
                span,
            });
        }
        if self.eat(&TokenKind::Lifetime) {
            let (lt, end) = self.expect_lifetime_name("expected lifetime name after 'lifetime'")?;
            return Some(Type {
                kind: TypeKind::Lifetime(lt),
                span: start.merge(end),
            });
        }
        if self.eat(&TokenKind::Dynamic) {
            let inner = self.parse_type()?;
            let span = start.merge(inner.span);
            return Some(Type {
                kind: TypeKind::Dynamic(Box::new(inner)),
                span,
            });
        }
        if self.eat(&TokenKind::Borrow) {
            let lifetime = if self.eat(&TokenKind::Lifetime) {
                let (lt, _) =
                    self.expect_lifetime_name("expected lifetime name after 'lifetime'")?;
                Some(lt)
            } else {
                None
            };
            let is_mutable = self.eat(&TokenKind::Mutable);
            let inner = self.parse_type()?;
            let span = start.merge(inner.span);
            return Some(Type {
                kind: TypeKind::Borrow {
                    lifetime,
                    is_mutable,
                    inner: Box::new(inner),
                },
                span,
            });
        }

        if self.eat(&TokenKind::LParen) {
            if self.eat(&TokenKind::RParen) {
                return Some(Type {
                    kind: TypeKind::Unit,
                    span: start.merge(self.tokens[self.pos - 1].span),
                });
            }
            let first = self.parse_type()?;
            if self.eat(&TokenKind::Comma) {
                let mut items = vec![first];
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    items.push(self.parse_type()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                let close = self.expect(&TokenKind::RParen, "expected ')' after tuple type")?;
                return Some(Type {
                    kind: TypeKind::Tuple(items),
                    span: start.merge(close.span),
                });
            }
            self.expect(&TokenKind::RParen, "expected ')' after parenthesized type")?;
            return Some(first);
        }

        if self.eat(&TokenKind::LBracket) {
            let inner = self.parse_type()?;
            if self.eat(&TokenKind::Semicolon) {
                let len = self.parse_expr()?;
                let close = self.expect(&TokenKind::RBracket, "expected ']' after array type")?;
                return Some(Type {
                    kind: TypeKind::Array {
                        elem: Box::new(inner),
                        len: Box::new(len),
                    },
                    span: start.merge(close.span),
                });
            }
            let close = self.expect(&TokenKind::RBracket, "expected ']' after slice type")?;
            return Some(Type {
                kind: TypeKind::Slice(Box::new(inner)),
                span: start.merge(close.span),
            });
        }

        let (first, mut end) = self.expect_ident("expected type name")?;
        if matches!(first.as_str(), "Fn" | "FnMut" | "FnOnce") && self.eat(&TokenKind::LParen) {
            let mut params = Vec::new();
            while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                params.push(self.parse_type()?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            let close = self.expect(&TokenKind::RParen, "expected ')' after Fn parameter types")?;
            end = close.span;
            let ret = if self.eat(&TokenKind::Arrow) {
                let r = self.parse_type()?;
                end = r.span;
                Some(Box::new(r))
            } else {
                None
            };
            return Some(Type {
                kind: TypeKind::FnTrait {
                    name: first,
                    params,
                    ret,
                },
                span: start.merge(end),
            });
        }
        let mut path = vec![first];
        while self.eat(&TokenKind::Dot) || self.eat(&TokenKind::DoubleColon) {
            let (seg, s_span) = self.expect_ident("expected type path segment")?;
            path.push(seg);
            end = s_span;
        }

        let mut args = Vec::new();
        let mut assoc_args = Vec::new();
        if self.eat(&TokenKind::LBracket) {
            while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
                if let TokenKind::Ident(assoc_name) = self.peek_kind().clone() {
                    if matches!(self.peek_offset(1), TokenKind::Eq) {
                        self.advance();
                        self.advance();
                        let val_ty = self.parse_type()?;
                        assoc_args.push((assoc_name, val_ty));
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                        continue;
                    }
                }
                args.push(self.parse_type()?);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            let close =
                self.expect(&TokenKind::RBracket, "expected ']' after generic type args")?;
            end = close.span;
        }

        Some(Type {
            kind: TypeKind::Named {
                path,
                args,
                assoc_args,
            },
            span: start.merge(end),
        })
    }

    fn parse_pattern_or_tuple(&mut self) -> Option<Pattern> {
        let first = self.parse_pattern()?;
        if !self.eat(&TokenKind::Comma) {
            return Some(first);
        }
        let start = first.span;
        let mut items = vec![first];
        loop {
            if matches!(
                self.peek_kind(),
                TokenKind::In | TokenKind::Eq | TokenKind::Colon
            ) {
                break;
            }
            items.push(self.parse_pattern()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        let end = items.last().map(|p| p.span).unwrap_or(start);
        Some(Pattern {
            kind: PatternKind::Tuple(items),
            span: start.merge(end),
        })
    }

    fn parse_pattern(&mut self) -> Option<Pattern> {
        let span = self.peek().span;
        if !self.enter_depth(span) {
            return None;
        }
        let first = self.parse_pattern_inner();
        let res = if let Some(first_pat) = first {
            if self.eat(&TokenKind::Pipe) {
                let start = first_pat.span;
                let mut alts = vec![first_pat];
                loop {
                    let Some(next) = self.parse_pattern_inner() else {
                        self.leave_depth();
                        return None;
                    };
                    alts.push(next);
                    if !self.eat(&TokenKind::Pipe) {
                        break;
                    }
                }
                let end = alts.last().map(|p| p.span).unwrap_or(start);
                Some(Pattern {
                    kind: PatternKind::Or(alts),
                    span: start.merge(end),
                })
            } else {
                Some(first_pat)
            }
        } else {
            None
        };
        self.leave_depth();
        res
    }

    fn parse_pattern_inner(&mut self) -> Option<Pattern> {
        let start = self.peek().span;
        match self.peek_kind().clone() {
            TokenKind::LParen => {
                self.advance();
                let mut items = Vec::new();
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    items.push(self.parse_pattern()?);
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                let close = self.expect(&TokenKind::RParen, "expected ')' in tuple pattern")?;
                Some(Pattern {
                    kind: PatternKind::Tuple(items),
                    span: start.merge(close.span),
                })
            }
            TokenKind::Mutable => {
                self.advance();
                let (name, n_span) = self.expect_ident("expected identifier after 'mutable'")?;
                Some(Pattern {
                    kind: PatternKind::Ident {
                        is_mutable: true,
                        name,
                    },
                    span: start.merge(n_span),
                })
            }
            TokenKind::IntLit(v) => {
                self.advance();
                Some(Pattern {
                    kind: PatternKind::Literal(Expr {
                        kind: ExprKind::IntLit(v),
                        span: start,
                    }),
                    span: start,
                })
            }
            TokenKind::FloatLit(v) => {
                self.advance();
                Some(Pattern {
                    kind: PatternKind::Literal(Expr {
                        kind: ExprKind::FloatLit(v),
                        span: start,
                    }),
                    span: start,
                })
            }
            TokenKind::Minus => {
                self.advance();
                let lit = match self.peek_kind().clone() {
                    TokenKind::IntLit(v) => {
                        let sp = self.advance().span;
                        Expr {
                            kind: ExprKind::IntLit(v),
                            span: sp,
                        }
                    }
                    TokenKind::FloatLit(v) => {
                        let sp = self.advance().span;
                        Expr {
                            kind: ExprKind::FloatLit(v),
                            span: sp,
                        }
                    }
                    _ => {
                        let sp = self.peek().span;
                        self.diagnostics.push(Diagnostic::error(
                            "E0104",
                            "expected numeric literal after '-' in pattern",
                            sp,
                        ));
                        return None;
                    }
                };
                let end = lit.span;
                Some(Pattern {
                    kind: PatternKind::Literal(Expr {
                        kind: ExprKind::Unary {
                            op: UnaryOp::Neg,
                            expr: Box::new(lit),
                        },
                        span: start.merge(end),
                    }),
                    span: start.merge(end),
                })
            }
            TokenKind::StringLit(s) => {
                self.advance();
                Some(Pattern {
                    kind: PatternKind::Literal(Expr {
                        kind: ExprKind::StringLit(s),
                        span: start,
                    }),
                    span: start,
                })
            }
            TokenKind::CharLit(c) => {
                self.advance();
                Some(Pattern {
                    kind: PatternKind::Literal(Expr {
                        kind: ExprKind::CharLit(c),
                        span: start,
                    }),
                    span: start,
                })
            }
            TokenKind::True => {
                self.advance();
                Some(Pattern {
                    kind: PatternKind::Literal(Expr {
                        kind: ExprKind::BoolLit(true),
                        span: start,
                    }),
                    span: start,
                })
            }
            TokenKind::False => {
                self.advance();
                Some(Pattern {
                    kind: PatternKind::Literal(Expr {
                        kind: ExprKind::BoolLit(false),
                        span: start,
                    }),
                    span: start,
                })
            }
            TokenKind::Ident(name) => {
                self.advance();
                if name == "_" {
                    return Some(Pattern {
                        kind: PatternKind::Wildcard,
                        span: start,
                    });
                }
                let mut path = vec![name];
                let mut end = start;
                while self.eat(&TokenKind::Dot) || self.eat(&TokenKind::DoubleColon) {
                    let (seg, seg_span) =
                        self.expect_ident("expected variant path segment in pattern")?;
                    path.push(seg);
                    end = seg_span;
                }
                if self.eat(&TokenKind::LParen) {
                    let mut args = Vec::new();
                    while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                        args.push(self.parse_pattern()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    let close =
                        self.expect(&TokenKind::RParen, "expected ')' after variant pattern")?;
                    return Some(Pattern {
                        kind: PatternKind::Variant { path, args },
                        span: start.merge(close.span),
                    });
                }
                if self.eat(&TokenKind::LBrace) {
                    let mut fields = Vec::new();
                    let mut has_rest = false;
                    while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
                        if self.eat(&TokenKind::DotDot) {
                            has_rest = true;
                            let _ = self.eat(&TokenKind::Comma);
                            break;
                        }
                        let (f_name, _) =
                            self.expect_ident("expected field name or '..' in struct pattern")?;
                        let sub = if self.eat(&TokenKind::Colon) {
                            Some(self.parse_pattern()?)
                        } else {
                            None
                        };
                        fields.push((f_name, sub));
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    let close =
                        self.expect(&TokenKind::RBrace, "expected '}' after struct pattern")?;
                    return Some(Pattern {
                        kind: PatternKind::Struct {
                            path,
                            fields,
                            has_rest,
                        },
                        span: start.merge(close.span),
                    });
                }
                if path.len() > 1 {
                    return Some(Pattern {
                        kind: PatternKind::Variant {
                            path,
                            args: Vec::new(),
                        },
                        span: start.merge(end),
                    });
                }
                Some(Pattern {
                    kind: PatternKind::Ident {
                        is_mutable: false,
                        name: path.into_iter().next().unwrap_or_default(),
                    },
                    span: start,
                })
            }
            _ => {
                self.diagnostics
                    .push(Diagnostic::error("E0106", "expected pattern", start));
                None
            }
        }
    }

    fn parse_expr(&mut self) -> Option<Expr> {
        let span = self.peek().span;
        if !self.enter_depth(span) {
            return None;
        }
        let res = self.parse_expr_bp(1);
        self.leave_depth();
        res
    }

    fn parse_expr_bp(&mut self, min_bp: u8) -> Option<Expr> {
        let mut left = self.parse_unary_expr()?;
        loop {
            match self.peek_kind() {
                TokenKind::DotDot | TokenKind::DotDotEq => {
                    let (l_bp, r_bp) = (7, 8);
                    if l_bp < min_bp {
                        break;
                    }
                    let inclusive = matches!(self.peek_kind(), TokenKind::DotDotEq);
                    self.advance();
                    let right = self.parse_expr_bp(r_bp)?;
                    let span = left.span.merge(right.span);
                    left = Expr {
                        kind: ExprKind::Range {
                            start: Box::new(left),
                            end: Box::new(right),
                            inclusive,
                        },
                        span,
                    };
                }
                _ => {
                    let Some((op, l_bp, r_bp)) = infix_binding_power(self.peek_kind()) else {
                        break;
                    };
                    if l_bp < min_bp {
                        break;
                    }
                    self.advance();
                    let right = self.parse_expr_bp(r_bp)?;
                    let span = left.span.merge(right.span);
                    left = Expr {
                        kind: ExprKind::Binary {
                            left: Box::new(left),
                            op,
                            right: Box::new(right),
                        },
                        span,
                    };
                }
            }
        }
        Some(left)
    }

    fn parse_unary_expr(&mut self) -> Option<Expr> {
        enum Prefix {
            Unary(UnaryOp, Span),
            Borrow(bool, Span),
            Try(Span),
            Await(Span),
        }

        let mut prefixes = Vec::new();
        loop {
            let start = self.peek().span;
            if self.eat(&TokenKind::Minus) {
                prefixes.push(Prefix::Unary(UnaryOp::Neg, start));
            } else if self.eat(&TokenKind::Not) {
                prefixes.push(Prefix::Unary(UnaryOp::Not, start));
            } else if self.eat(&TokenKind::Star) {
                prefixes.push(Prefix::Unary(UnaryOp::Deref, start));
            } else if self.eat(&TokenKind::Borrow) {
                let is_mutable = self.eat(&TokenKind::Mutable);
                prefixes.push(Prefix::Borrow(is_mutable, start));
            } else if self.eat(&TokenKind::Try) {
                prefixes.push(Prefix::Try(start));
            } else if self.eat(&TokenKind::Await) {
                prefixes.push(Prefix::Await(start));
            } else {
                break;
            }
            if prefixes.len() > MAX_DEPTH {
                self.diagnostics.push(Diagnostic::error(
                    "E0100",
                    format!("maximum parser nesting depth ({MAX_DEPTH}) exceeded"),
                    start,
                ));
                return None;
            }
        }

        let mut expr = self.parse_postfix_expr()?;
        for prefix in prefixes.into_iter().rev() {
            expr = match prefix {
                Prefix::Unary(op, start) => {
                    let span = start.merge(expr.span);
                    Expr {
                        kind: ExprKind::Unary {
                            op,
                            expr: Box::new(expr),
                        },
                        span,
                    }
                }
                Prefix::Borrow(is_mutable, start) => {
                    let span = start.merge(expr.span);
                    Expr {
                        kind: ExprKind::Borrow {
                            is_mutable,
                            expr: Box::new(expr),
                        },
                        span,
                    }
                }
                Prefix::Try(start) => {
                    let span = start.merge(expr.span);
                    Expr {
                        kind: ExprKind::Try(Box::new(expr)),
                        span,
                    }
                }
                Prefix::Await(start) => {
                    let span = start.merge(expr.span);
                    Expr {
                        kind: ExprKind::Await(Box::new(expr)),
                        span,
                    }
                }
            };
        }
        Some(expr)
    }

    fn parse_postfix_expr(&mut self) -> Option<Expr> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.eat(&TokenKind::LParen) {
                let args = self.parse_arg_list()?;
                let close = self.expect(&TokenKind::RParen, "expected ')' after call arguments")?;
                let span = expr.span.merge(close.span);
                expr = Expr {
                    kind: ExprKind::Call {
                        callee: Box::new(expr),
                        type_args: Vec::new(),
                        args,
                    },
                    span,
                };
            } else if matches!(self.peek_kind(), TokenKind::LBracket) {
                // Speculatively try `callee[TypeArgs](args)` before falling back to indexing `expr[idx]`.
                if let Some((type_args, args, close_span)) = self.try_parse_generic_call() {
                    let span = expr.span.merge(close_span);
                    expr = Expr {
                        kind: ExprKind::Call {
                            callee: Box::new(expr),
                            type_args,
                            args,
                        },
                        span,
                    };
                } else {
                    self.advance(); // '['
                    let index = self.parse_expr()?;
                    let close = self.expect(&TokenKind::RBracket, "expected ']' after index")?;
                    let span = expr.span.merge(close.span);
                    expr = Expr {
                        kind: ExprKind::Index {
                            base: Box::new(expr),
                            index: Box::new(index),
                        },
                        span,
                    };
                }
            } else if self.eat(&TokenKind::Dot) {
                match self.peek_kind().clone() {
                    TokenKind::IntLit(idx) if idx.bytes().all(|b| b.is_ascii_digit()) => {
                        let tok = self.advance();
                        let span = expr.span.merge(tok.span);
                        expr = Expr {
                            kind: ExprKind::TupleIndex {
                                base: Box::new(expr),
                                index: idx,
                            },
                            span,
                        };
                    }
                    TokenKind::FloatLit(raw) => {
                        if let Some((first, second)) = raw.split_once('.') {
                            if !first.is_empty()
                                && !second.is_empty()
                                && first.bytes().all(|b| b.is_ascii_digit())
                                && second.bytes().all(|b| b.is_ascii_digit())
                            {
                                let tok = self.advance();
                                let span = expr.span.merge(tok.span);
                                let inner = Expr {
                                    kind: ExprKind::TupleIndex {
                                        base: Box::new(expr),
                                        index: first.to_string(),
                                    },
                                    span,
                                };
                                expr = Expr {
                                    kind: ExprKind::TupleIndex {
                                        base: Box::new(inner),
                                        index: second.to_string(),
                                    },
                                    span,
                                };
                                continue;
                            }
                        }
                        let (field, f_span) = self.expect_ident(
                            "expected field, tuple index, or method name after '.'",
                        )?;
                        let span = expr.span.merge(f_span);
                        expr = Expr {
                            kind: ExprKind::FieldAccess {
                                base: Box::new(expr),
                                field,
                            },
                            span,
                        };
                    }
                    _ => {
                        let (field, f_span) = self.expect_ident(
                            "expected field, tuple index, or method name after '.'",
                        )?;
                        let span = expr.span.merge(f_span);
                        expr = Expr {
                            kind: ExprKind::FieldAccess {
                                base: Box::new(expr),
                                field,
                            },
                            span,
                        };
                    }
                }
            } else if matches!(self.peek_kind(), TokenKind::MacroArgs { .. }) {
                let tok = self.advance();
                let TokenKind::MacroArgs { delim, body } = tok.kind else {
                    unreachable!();
                };
                let Some(path) = extract_macro_path(&expr) else {
                    self.diagnostics.push(Diagnostic::error(
                        "E0104",
                        "expected identifier or module path before '!' macro call",
                        expr.span,
                    ));
                    return None;
                };
                let span = expr.span.merge(tok.span);
                expr = Expr {
                    kind: ExprKind::MacroCall { path, delim, body },
                    span,
                };
            } else if self.eat(&TokenKind::Question) {
                let q_span = self.tokens[self.pos - 1].span;
                let span = expr.span.merge(q_span);
                expr = Expr {
                    kind: ExprKind::Try(Box::new(expr)),
                    span,
                };
            } else {
                break;
            }
        }
        Some(expr)
    }

    fn try_parse_generic_call(&mut self) -> Option<(Vec<Type>, Vec<Expr>, Span)> {
        let saved_pos = self.pos;
        let saved_diag_len = self.diagnostics.len();

        self.advance(); // '['
        let mut type_args = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
            if let Some(ty) = self.parse_type() {
                type_args.push(ty);
            } else {
                self.pos = saved_pos;
                self.diagnostics.truncate(saved_diag_len);
                return None;
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        if !self.eat(&TokenKind::RBracket)
            || type_args.is_empty()
            || !self.eat(&TokenKind::LParen)
            || !looks_like_type_arg_list(&type_args)
        {
            self.pos = saved_pos;
            self.diagnostics.truncate(saved_diag_len);
            return None;
        }
        let Some(args) = self.parse_arg_list() else {
            self.pos = saved_pos;
            self.diagnostics.truncate(saved_diag_len);
            return None;
        };
        let Some(close) = self.expect(&TokenKind::RParen, "expected ')' after generic call") else {
            self.pos = saved_pos;
            self.diagnostics.truncate(saved_diag_len);
            return None;
        };
        Some((type_args, args, close.span))
    }

    fn parse_arg_list(&mut self) -> Option<Vec<Expr>> {
        let mut args = Vec::new();
        while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
            args.push(self.parse_expr()?);
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        Some(args)
    }

    fn parse_primary(&mut self) -> Option<Expr> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Move | TokenKind::Lambda => {
                let is_move = self.eat(&TokenKind::Move);
                if is_move {
                    self.expect(&TokenKind::Lambda, "expected 'lambda' after 'move'")?;
                } else {
                    self.advance(); // 'lambda'
                }
                self.expect(&TokenKind::LParen, "expected '(' after 'lambda'")?;
                let mut params = Vec::new();
                while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                    let p_start = self.peek().span;
                    let is_mutable = self.eat(&TokenKind::Mutable);
                    let (name, mut p_end) = self.expect_ident("expected closure parameter name")?;
                    let ty = if self.eat(&TokenKind::Colon) {
                        let t = self.parse_type()?;
                        p_end = t.span;
                        Some(t)
                    } else {
                        None
                    };
                    params.push(ClosureParam {
                        is_mutable,
                        name,
                        ty,
                        span: p_start.merge(p_end),
                    });
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RParen, "expected ')' after closure parameters")?;
                self.expect(&TokenKind::FatArrow, "expected '=>' before closure body")?;
                let body = self.parse_expr()?;
                let span = tok.span.merge(body.span);
                Some(Expr {
                    kind: ExprKind::Closure {
                        is_move,
                        params,
                        body: Box::new(body),
                    },
                    span,
                })
            }
            TokenKind::IntLit(v) => {
                self.advance();
                Some(Expr {
                    kind: ExprKind::IntLit(v),
                    span: tok.span,
                })
            }
            TokenKind::FloatLit(v) => {
                self.advance();
                Some(Expr {
                    kind: ExprKind::FloatLit(v),
                    span: tok.span,
                })
            }
            TokenKind::StringLit(s) => {
                self.advance();
                Some(Expr {
                    kind: ExprKind::StringLit(s),
                    span: tok.span,
                })
            }
            TokenKind::CharLit(c) => {
                self.advance();
                Some(Expr {
                    kind: ExprKind::CharLit(c),
                    span: tok.span,
                })
            }
            TokenKind::True => {
                self.advance();
                Some(Expr {
                    kind: ExprKind::BoolLit(true),
                    span: tok.span,
                })
            }
            TokenKind::False => {
                self.advance();
                Some(Expr {
                    kind: ExprKind::BoolLit(false),
                    span: tok.span,
                })
            }
            TokenKind::LParen => {
                self.advance();
                if self.eat(&TokenKind::RParen) {
                    return Some(Expr {
                        kind: ExprKind::Tuple(Vec::new()),
                        span: tok.span.merge(self.tokens[self.pos - 1].span),
                    });
                }
                let first = self.parse_expr()?;
                if self.eat(&TokenKind::Comma) {
                    let mut items = vec![first];
                    while !matches!(self.peek_kind(), TokenKind::RParen | TokenKind::Eof) {
                        items.push(self.parse_expr()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    let close = self.expect(&TokenKind::RParen, "expected ')' after tuple")?;
                    Some(Expr {
                        kind: ExprKind::Tuple(items),
                        span: tok.span.merge(close.span),
                    })
                } else {
                    let close = self.expect(&TokenKind::RParen, "expected ')'")?;
                    Some(Expr {
                        kind: ExprKind::Group(Box::new(first)),
                        span: tok.span.merge(close.span),
                    })
                }
            }
            TokenKind::LBracket => {
                self.advance();
                if self.eat(&TokenKind::RBracket) {
                    return Some(Expr {
                        kind: ExprKind::Array(Vec::new()),
                        span: tok.span.merge(self.tokens[self.pos - 1].span),
                    });
                }
                let first = self.parse_expr()?;
                if self.eat(&TokenKind::Semicolon) {
                    let len = self.parse_expr()?;
                    let close =
                        self.expect(&TokenKind::RBracket, "expected ']' after repeat array")?;
                    return Some(Expr {
                        kind: ExprKind::ArrayRepeat {
                            value: Box::new(first),
                            len: Box::new(len),
                        },
                        span: tok.span.merge(close.span),
                    });
                }
                let mut items = vec![first];
                if self.eat(&TokenKind::Comma) {
                    while !matches!(self.peek_kind(), TokenKind::RBracket | TokenKind::Eof) {
                        items.push(self.parse_expr()?);
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                }
                let close =
                    self.expect(&TokenKind::RBracket, "expected ']' after array literal")?;
                Some(Expr {
                    kind: ExprKind::Array(items),
                    span: tok.span.merge(close.span),
                })
            }
            TokenKind::Ident(first) => {
                self.advance();
                let mut path = vec![first];
                let mut end = tok.span;
                while matches!(self.peek_kind(), TokenKind::DoubleColon) {
                    self.advance();
                    let (seg, seg_span) = self.expect_ident("expected identifier after '::'")?;
                    path.push(seg);
                    end = seg_span;
                }

                // Check for struct literal `Point { x: 1, y: 2 }` or `Mod.Point { ... }`.
                let last_is_type = path
                    .last()
                    .is_some_and(|s| s.chars().next().is_some_and(|c| c.is_ascii_uppercase()));
                if last_is_type && matches!(self.peek_kind(), TokenKind::LBrace) {
                    self.advance(); // '{'
                    let mut fields = Vec::new();
                    while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
                        let (f_name, _) =
                            self.expect_ident("expected field name in struct literal")?;
                        self.expect(&TokenKind::Colon, "expected ':' after struct field name")?;
                        let val = self.parse_expr()?;
                        fields.push((f_name, val));
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    let close =
                        self.expect(&TokenKind::RBrace, "expected '}' after struct literal")?;
                    return Some(Expr {
                        kind: ExprKind::StructInit { path, fields },
                        span: tok.span.merge(close.span),
                    });
                }

                // Lookahead for `Enum.Variant { field: val }` with dotted path
                if matches!(self.peek_kind(), TokenKind::Dot)
                    && matches!(self.peek_offset(1), TokenKind::Ident(s) if s.chars().next().is_some_and(|c| c.is_ascii_uppercase()))
                    && matches!(self.peek_offset(2), TokenKind::LBrace)
                {
                    self.advance(); // '.'
                    let (seg, _) = self.expect_ident("expected struct/variant name")?;
                    path.push(seg);
                    self.advance(); // '{'
                    let mut fields = Vec::new();
                    while !matches!(self.peek_kind(), TokenKind::RBrace | TokenKind::Eof) {
                        let (f_name, _) =
                            self.expect_ident("expected field name in struct literal")?;
                        self.expect(&TokenKind::Colon, "expected ':' after struct field name")?;
                        let val = self.parse_expr()?;
                        fields.push((f_name, val));
                        if !self.eat(&TokenKind::Comma) {
                            break;
                        }
                    }
                    let close =
                        self.expect(&TokenKind::RBrace, "expected '}' after struct literal")?;
                    return Some(Expr {
                        kind: ExprKind::StructInit { path, fields },
                        span: tok.span.merge(close.span),
                    });
                }

                if path.len() == 1 {
                    Some(Expr {
                        kind: ExprKind::Ident(path.into_iter().next().unwrap_or_default()),
                        span: end,
                    })
                } else {
                    Some(Expr {
                        kind: ExprKind::Path(path),
                        span: tok.span.merge(end),
                    })
                }
            }
            _ => {
                self.diagnostics
                    .push(Diagnostic::error("E0107", "expected expression", tok.span));
                None
            }
        }
    }
}

fn extract_macro_path(expr: &Expr) -> Option<Vec<String>> {
    match &expr.kind {
        ExprKind::Ident(s) => Some(vec![s.clone()]),
        ExprKind::Path(segs) => Some(segs.clone()),
        ExprKind::FieldAccess { base, field } => {
            let mut segs = extract_macro_path(base)?;
            segs.push(field.clone());
            Some(segs)
        }
        _ => None,
    }
}

fn looks_like_type_arg_list(args: &[Type]) -> bool {
    if args.len() > 1 {
        return true;
    }
    match &args[0].kind {
        TypeKind::ConstExpr(_) => false,
        TypeKind::Named {
            path,
            args,
            assoc_args: _,
        } if path.len() == 1 && args.is_empty() => {
            let name = path[0].as_str();
            name == "str" || name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
        }
        _ => true,
    }
}

fn infix_binding_power(kind: &TokenKind) -> Option<(BinaryOp, u8, u8)> {
    match kind {
        TokenKind::Or => Some((BinaryOp::Or, 1, 2)),
        TokenKind::And => Some((BinaryOp::And, 3, 4)),
        TokenKind::EqEq => Some((BinaryOp::Eq, 5, 6)),
        TokenKind::NotEq => Some((BinaryOp::Ne, 5, 6)),
        TokenKind::Lt => Some((BinaryOp::Lt, 5, 6)),
        TokenKind::LtEq => Some((BinaryOp::Le, 5, 6)),
        TokenKind::Gt => Some((BinaryOp::Gt, 5, 6)),
        TokenKind::GtEq => Some((BinaryOp::Ge, 5, 6)),
        TokenKind::Plus => Some((BinaryOp::Add, 9, 10)),
        TokenKind::Minus => Some((BinaryOp::Sub, 9, 10)),
        TokenKind::Star => Some((BinaryOp::Mul, 11, 12)),
        TokenKind::Slash => Some((BinaryOp::Div, 11, 12)),
        TokenKind::Percent => Some((BinaryOp::Mod, 11, 12)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use simplerust_lexer::lex;

    #[test]
    fn parses_function_struct_enum_and_match() {
        let src = "\
import std.collections: HashMap

public struct Point:
    public x: Int32
    public y: Int32

public enum Status:
    Ok(Int32)
    Failed

implement Point:
    public function sum(borrow self) -> Int32:
        return self.x + self.y

public function main():
    let p = Point { x: 2, y: 3 }
    let s = Status.Ok(p.sum())
    match s:
        case Status.Ok(v):
            print(v)
        case Status.Failed:
            pass
";
        let tokens = lex(src).expect("lex ok");
        let prog = parse(&tokens).expect("parse ok");
        assert_eq!(prog.items.len(), 5);
    }

    #[test]
    fn parses_generic_constructor_and_indexing() {
        let src = "\
function demo():
    let mutable v = Vector[Int32]()
    let first = v[0]
    let m = HashMap[String, Int32]()
";
        let tokens = lex(src).expect("lex ok");
        let prog = parse(&tokens).expect("parse ok");
        assert_eq!(prog.items.len(), 1);
    }

    #[test]
    fn guards_against_deep_nesting() {
        let mut src = String::from("function main():\n    let x = ");
        for _ in 0..200 {
            src.push('(');
        }
        src.push('1');
        for _ in 0..200 {
            src.push(')');
        }
        src.push('\n');
        let tokens = lex(&src).expect("lex ok");
        let errs = parse(&tokens).unwrap_err();
        assert_eq!(errs[0].code, "E0100");
    }
}
