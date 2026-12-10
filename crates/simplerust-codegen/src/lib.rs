use std::cell::RefCell;
use std::collections::HashSet;

use simplerust_ast::*;
use simplerust_diagnostics::{SourceFile, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColumnMapping {
    pub rs_line: usize,
    pub rs_col: usize,
    pub rs_end_col: usize,
    pub sr_span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SourceMap {
    /// 0-indexed vector where index `line - 1` stores the originating SimpleRust Span.
    line_spans: Vec<Span>,
    /// Column-range segments for generated Rust lines (used for SourceMap v2 precision).
    col_mappings: Vec<ColumnMapping>,
}

impl SourceMap {
    /// Looks up the originating SimpleRust span for a 1-based generated Rust line number.
    pub fn lookup_rust_line(&self, line: usize) -> Option<Span> {
        if line == 0 {
            return None;
        }
        self.line_spans.get(line - 1).copied()
    }

    /// Looks up the narrowest originating SimpleRust span for a 1-based `(line, col)`.
    pub fn lookup_rust_line_col(&self, line: usize, col: usize) -> Option<Span> {
        if line == 0 {
            return None;
        }
        let best = self
            .col_mappings
            .iter()
            .filter(|m| m.rs_line == line && col >= m.rs_col && col <= m.rs_end_col)
            .min_by_key(|m| m.rs_end_col.saturating_sub(m.rs_col))
            .map(|m| m.sr_span);
        best.or_else(|| self.lookup_rust_line(line))
    }

    pub fn line_count(&self) -> usize {
        self.line_spans.len()
    }

    pub fn col_mappings(&self) -> &[ColumnMapping] {
        &self.col_mappings
    }

    /// Serializes line- and column-accurate mappings as SourceMap v2 JSON for debuggers and symbolication.
    pub fn to_json(&self, rs_file: &str, sr_file: &SourceFile) -> String {
        let mut entries = Vec::with_capacity(self.line_spans.len());
        let mut col_by_line: std::collections::HashMap<usize, (usize, usize)> =
            std::collections::HashMap::new();
        for cm in &self.col_mappings {
            col_by_line
                .entry(cm.rs_line)
                .or_insert((cm.rs_col, cm.rs_end_col));
        }
        for (idx, span) in self.line_spans.iter().enumerate() {
            let rs_line = idx + 1;
            let lc = sr_file.line_col(span.start);
            let (rs_col, rs_end_col) = col_by_line.get(&rs_line).copied().unwrap_or((1, 1));
            entries.push(format!(
                r#"{{"rs_line":{rs_line},"rs_col":{rs_col},"rs_end_col":{rs_end_col},"sr_line":{},"sr_col":{}}}"#,
                lc.line, lc.col
            ));
        }
        format!(
            r#"{{"version":2,"rs_file":{},"sr_file":{},"mappings":[{}]}}"#,
            format_rust_string_literal(rs_file),
            format_rust_string_literal(&sr_file.name),
            entries.join(",")
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodegenOutput {
    pub rust_code: String,
    pub source_map: SourceMap,
}

pub fn generate(program: &Program) -> CodegenOutput {
    let mut gen = Generator::new(program);
    gen.emit_program(program);
    CodegenOutput {
        rust_code: gen.buf,
        source_map: SourceMap {
            line_spans: gen.line_spans,
            col_mappings: gen.col_mappings,
        },
    }
}

struct Generator {
    buf: String,
    line_spans: Vec<Span>,
    col_mappings: Vec<ColumnMapping>,
    indent: usize,
    path_roots: HashSet<String>,
    locals: RefCell<Vec<HashSet<String>>>,
    type_params: RefCell<Vec<HashSet<String>>>,
}

impl Generator {
    fn new(program: &Program) -> Self {
        let mut path_roots = HashSet::new();
        for builtin in [
            "std", "core", "alloc", "Self", "crate", "super", "Int8", "Int16", "Int32", "Int64",
            "Int128", "ISize", "UInt8", "UInt16", "UInt32", "UInt64", "UInt128", "USize",
            "Float32", "Float64", "String", "Vec", "Vector", "HashMap", "HashSet", "BTreeMap",
            "BTreeSet", "Option", "Result", "Box", "Rc", "Arc", "File", "Path", "PathBuf", "Ok",
            "Err", "Some", "Ordering",
        ] {
            path_roots.insert(builtin.to_string());
        }

        for item in &program.items {
            match &item.kind {
                ItemKind::Import(imp) => {
                    if let Some(alias) = &imp.alias {
                        path_roots.insert(alias.clone());
                    } else if imp.items.is_empty() {
                        if let Some(last) = imp.path.last() {
                            path_roots.insert(last.clone());
                        }
                    } else {
                        for it in &imp.items {
                            let local = it.alias.as_ref().unwrap_or(&it.name);
                            path_roots.insert(local.clone());
                        }
                    }
                }
                ItemKind::Module(m) => {
                    path_roots.insert(m.name.clone());
                }
                ItemKind::Struct(s) => {
                    path_roots.insert(s.name.clone());
                }
                ItemKind::Enum(e) => {
                    path_roots.insert(e.name.clone());
                }
                ItemKind::Trait(t) => {
                    path_roots.insert(t.name.clone());
                }
                ItemKind::Const(_)
                | ItemKind::Static(_)
                | ItemKind::ExternBlock(_)
                | ItemKind::MacroDef(_)
                | ItemKind::MacroCall { .. }
                | ItemKind::RawRust(_)
                | ItemKind::Function(_)
                | ItemKind::Impl(_) => {}
            }
        }

        Self {
            buf: String::new(),
            line_spans: Vec::new(),
            col_mappings: Vec::new(),
            indent: 0,
            path_roots,
            locals: RefCell::new(Vec::new()),
            type_params: RefCell::new(Vec::new()),
        }
    }

    fn push_scope(&self) {
        self.locals.borrow_mut().push(HashSet::new());
    }

    fn pop_scope(&self) {
        self.locals.borrow_mut().pop();
    }

    fn push_generics(&self, generics: &[GenericParam]) {
        let mut set = HashSet::new();
        for g in generics {
            if let GenericParamKind::Type { name, .. } = &g.kind {
                set.insert(name.clone());
            }
        }
        self.type_params.borrow_mut().push(set);
    }

    fn pop_generics(&self) {
        self.type_params.borrow_mut().pop();
    }

    fn bind_local(&self, name: &str) {
        if let Some(top) = self.locals.borrow_mut().last_mut() {
            top.insert(name.to_string());
        }
    }

    fn bind_pattern(&self, pat: &Pattern) {
        match &pat.kind {
            PatternKind::Ident { name, .. } => self.bind_local(name),
            PatternKind::Tuple(items) => {
                for p in items {
                    self.bind_pattern(p);
                }
            }
            PatternKind::Or(alts) => {
                if let Some(first) = alts.first() {
                    self.bind_pattern(first);
                }
            }
            PatternKind::Variant { args, .. } => {
                for p in args {
                    self.bind_pattern(p);
                }
            }
            PatternKind::Struct { fields, .. } => {
                for (name, sub) in fields {
                    match sub {
                        Some(p) => self.bind_pattern(p),
                        None => self.bind_local(name),
                    }
                }
            }
            PatternKind::Wildcard | PatternKind::Literal(_) => {}
        }
    }

    fn is_shadowed(&self, name: &str) -> bool {
        self.locals
            .borrow()
            .iter()
            .any(|scope| scope.contains(name))
    }

    fn is_type_param(&self, name: &str) -> bool {
        self.type_params
            .borrow()
            .iter()
            .any(|scope| scope.contains(name))
    }

    fn is_path_root(&self, name: &str) -> bool {
        (self.path_roots.contains(name) || self.is_type_param(name)) && !self.is_shadowed(name)
    }

    fn is_static_path_expr(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Ident(name) => self.is_path_root(name),
            ExprKind::Path(_) => true,
            ExprKind::FieldAccess { base, .. } => self.is_static_path_expr(base),
            _ => false,
        }
    }

    fn write_indent(&mut self) {
        for _ in 0..self.indent {
            self.buf.push_str("    ");
        }
    }

    fn push_line(&mut self, line: &str, span: Span) {
        let rs_line = self.line_spans.len() + 1;
        if !line.is_empty() {
            let rs_col = self.indent * 4 + 1;
            let rs_end_col = self.indent * 4 + line.len();
            self.write_indent();
            self.buf.push_str(line);
            self.col_mappings.push(ColumnMapping {
                rs_line,
                rs_col,
                rs_end_col,
                sr_span: span,
            });
        }
        self.buf.push('\n');
        self.line_spans.push(span);
    }

    fn emit_doc_comments(&mut self, docs: &[String], span: Span) {
        for doc in docs {
            if doc.is_empty() {
                self.push_line("///", span);
            } else {
                self.push_line(&format!("/// {doc}"), span);
            }
        }
    }

    fn emit_program(&mut self, program: &Program) {
        self.push_line(
            "// Generated by SimpleRust compiler (simplerust)",
            Span::new(0, 0),
        );
        self.push_line(
            "#![allow(unused_parens, clippy::needless_return)]",
            Span::new(0, 0),
        );
        self.push_line("", Span::new(0, 0));

        for (idx, item) in program.items.iter().enumerate() {
            self.emit_item(item);
            if idx + 1 < program.items.len() {
                self.push_line("", item.span);
            }
        }
    }

    fn emit_comments(&mut self, comments: &[String], span: Span) {
        for c in comments {
            if c.is_empty() {
                self.push_line("//", span);
            } else {
                self.push_line(&format!("// {c}"), span);
            }
        }
    }

    fn emit_raw_rust(&mut self, raw: &str, span: Span) {
        for line in raw.lines() {
            if line.is_empty() {
                self.push_line("", span);
            } else {
                self.push_line(line, span);
            }
        }
    }

    fn emit_item(&mut self, item: &Item) {
        self.emit_doc_comments(&item.doc_comments, item.span);
        self.emit_comments(&item.comments, item.span);
        for attr in &item.attributes {
            self.push_line(&format!("#[{}]", attr.raw), attr.span);
        }
        match &item.kind {
            ItemKind::Import(imp) => {
                let base = imp.path.join("::");
                if let Some(alias) = &imp.alias {
                    self.push_line(&format!("use {base} as {alias};"), item.span);
                } else if imp.items.is_empty() {
                    self.push_line(&format!("use {base};"), item.span);
                } else if imp.items.len() == 1 {
                    let it = &imp.items[0];
                    if let Some(alias) = &it.alias {
                        self.push_line(&format!("use {base}::{} as {alias};", it.name), item.span);
                    } else {
                        self.push_line(&format!("use {base}::{};", it.name), item.span);
                    }
                } else {
                    let parts: Vec<String> = imp
                        .items
                        .iter()
                        .map(|it| {
                            if let Some(alias) = &it.alias {
                                format!("{} as {alias}", it.name)
                            } else {
                                it.name.clone()
                            }
                        })
                        .collect();
                    self.push_line(&format!("use {base}::{{{}}};", parts.join(", ")), item.span);
                }
            }
            ItemKind::Module(m) => {
                let vis = if m.is_public { "pub " } else { "" };
                self.push_line(&format!("{vis}mod {};", m.name), item.span);
            }
            ItemKind::Const(c) => {
                let vis = if c.is_public { "pub " } else { "" };
                self.push_line(
                    &format!(
                        "{vis}const {}: {} = {};",
                        c.name,
                        self.format_type(&c.ty),
                        self.format_expr(&c.value)
                    ),
                    item.span,
                );
            }
            ItemKind::Static(s) => {
                let vis = if s.is_public { "pub " } else { "" };
                let mut_kw = if s.is_mutable { "mut " } else { "" };
                self.push_line(
                    &format!(
                        "{vis}static {mut_kw}{}: {} = {};",
                        s.name,
                        self.format_type(&s.ty),
                        self.format_expr(&s.value)
                    ),
                    item.span,
                );
            }
            ItemKind::ExternBlock(eb) => {
                self.push_line(
                    &format!("extern {} {{", format_rust_string_literal(&eb.abi)),
                    eb.span,
                );
                self.indent += 1;
                for f in &eb.functions {
                    self.emit_doc_comments(&f.doc_comments, f.span);
                    self.push_scope();
                    let params = self.format_params(&f.params);
                    let ret = match &f.return_type {
                        Some(ty) => format!(" -> {}", self.format_type(ty)),
                        None => String::new(),
                    };
                    self.push_line(&format!("fn {}({params}){ret};", f.name), f.span);
                    self.pop_scope();
                }
                self.indent -= 1;
                self.push_line("}", eb.span);
            }
            ItemKind::MacroDef(md) => {
                self.push_line(&format!("macro_rules! {} {{", md.name), md.span);
                self.indent += 1;
                self.emit_raw_rust(&md.body, md.span);
                self.indent -= 1;
                self.push_line("}", md.span);
            }
            ItemKind::MacroCall { path, delim, body } => {
                let p = path.join("::");
                let (open, close) = match delim {
                    '[' => ('[', ']'),
                    '{' => ('{', '}'),
                    _ => ('(', ')'),
                };
                let suffix = if *delim == '{' { "" } else { ";" };
                self.push_line(&format!("{p}!{open}{body}{close}{suffix}"), item.span);
            }
            ItemKind::RawRust(raw) => self.emit_raw_rust(raw, item.span),
            ItemKind::Function(func) => self.emit_function(func),
            ItemKind::Struct(st) => self.emit_struct(st),
            ItemKind::Enum(en) => self.emit_enum(en),
            ItemKind::Trait(tr) => self.emit_trait(tr),
            ItemKind::Impl(im) => self.emit_impl(im),
        }
    }

    fn format_where_clause(&self, preds: &[WherePredicate]) -> String {
        if preds.is_empty() {
            return String::new();
        }
        let parts: Vec<String> = preds
            .iter()
            .map(|p| {
                let b: Vec<String> = p.bounds.iter().map(|t| self.format_type(t)).collect();
                format!("{}: {}", self.format_type(&p.ty), b.join(" + "))
            })
            .collect();
        format!(" where {}", parts.join(", "))
    }

    fn emit_generics(&self, generics: &[GenericParam]) -> String {
        if generics.is_empty() {
            return String::new();
        }
        let parts: Vec<String> = generics
            .iter()
            .map(|g| match &g.kind {
                GenericParamKind::Lifetime(lt) => format!("'{lt}"),
                GenericParamKind::Type { name, bounds } => {
                    if bounds.is_empty() {
                        name.clone()
                    } else {
                        let b: Vec<String> = bounds.iter().map(|t| self.format_type(t)).collect();
                        format!("{name}: {}", b.join(" + "))
                    }
                }
                GenericParamKind::Const { name, ty } => {
                    format!("const {name}: {}", self.format_type(ty))
                }
            })
            .collect();
        format!("<{}>", parts.join(", "))
    }

    fn emit_function(&mut self, func: &FunctionDecl) {
        self.push_scope();
        self.push_generics(&func.generics);
        let vis = if func.is_public { "pub " } else { "" };
        let async_kw = if func.is_async { "async " } else { "" };
        let abi_kw = match &func.abi {
            Some(abi) => format!("extern {} ", format_rust_string_literal(abi)),
            None => String::new(),
        };
        let gen = self.emit_generics(&func.generics);
        let params = self.format_params(&func.params);
        let ret = match &func.return_type {
            Some(ty) => format!(" -> {}", self.format_type(ty)),
            None => String::new(),
        };
        let where_str = self.format_where_clause(&func.where_clause);

        self.push_line(
            &format!(
                "{vis}{async_kw}{abi_kw}fn {}{gen}({params}){ret}{where_str} {{",
                func.name,
            ),
            func.span,
        );
        self.indent += 1;
        for stmt in &func.body {
            self.emit_stmt(stmt);
        }
        self.indent -= 1;
        self.push_line("}", func.span);
        self.pop_generics();
        self.pop_scope();
    }

    fn emit_struct(&mut self, st: &StructDecl) {
        self.push_generics(&st.generics);
        let vis = if st.is_public { "pub " } else { "" };
        let gen = self.emit_generics(&st.generics);
        let where_str = self.format_where_clause(&st.where_clause);
        if st.is_tuple {
            let fields: Vec<String> = st
                .tuple_fields
                .iter()
                .map(|f| {
                    let fvis = if f.is_public { "pub " } else { "" };
                    format!("{fvis}{}", self.format_type(&f.ty))
                })
                .collect();
            self.push_line(
                &format!(
                    "{vis}struct {}{gen}({}){where_str};",
                    st.name,
                    fields.join(", ")
                ),
                st.span,
            );
            self.pop_generics();
            return;
        }
        if st.fields.is_empty() {
            self.push_line(
                &format!("{vis}struct {}{gen}{where_str};", st.name),
                st.span,
            );
            self.pop_generics();
            return;
        }
        self.push_line(
            &format!("{vis}struct {}{gen}{where_str} {{", st.name),
            st.span,
        );
        self.indent += 1;
        for field in &st.fields {
            self.emit_doc_comments(&field.doc_comments, field.span);
            let fvis = if field.is_public { "pub " } else { "" };
            self.push_line(
                &format!("{fvis}{}: {},", field.name, self.format_type(&field.ty)),
                field.span,
            );
        }
        self.indent -= 1;
        self.push_line("}", st.span);
        self.pop_generics();
    }

    fn emit_enum(&mut self, en: &EnumDecl) {
        self.push_generics(&en.generics);
        let vis = if en.is_public { "pub " } else { "" };
        let gen = self.emit_generics(&en.generics);
        let where_str = self.format_where_clause(&en.where_clause);
        self.push_line(
            &format!("{vis}enum {}{gen}{where_str} {{", en.name),
            en.span,
        );
        self.indent += 1;
        for var in &en.variants {
            self.emit_doc_comments(&var.doc_comments, var.span);
            match &var.kind {
                EnumVariantKind::Unit => {
                    self.push_line(&format!("{},", var.name), var.span);
                }
                EnumVariantKind::Tuple(types) => {
                    let ts: Vec<String> = types.iter().map(|t| self.format_type(t)).collect();
                    self.push_line(&format!("{}({}),", var.name, ts.join(", ")), var.span);
                }
                EnumVariantKind::Struct(fields) => {
                    self.push_line(&format!("{} {{", var.name), var.span);
                    self.indent += 1;
                    for field in fields {
                        self.emit_doc_comments(&field.doc_comments, field.span);
                        self.push_line(
                            &format!("{}: {},", field.name, self.format_type(&field.ty)),
                            field.span,
                        );
                    }
                    self.indent -= 1;
                    self.push_line("},", var.span);
                }
            }
        }
        self.indent -= 1;
        self.push_line("}", en.span);
        self.pop_generics();
    }

    fn emit_trait(&mut self, tr: &TraitDecl) {
        self.push_generics(&tr.generics);
        let vis = if tr.is_public { "pub " } else { "" };
        let gen = self.emit_generics(&tr.generics);
        let where_str = self.format_where_clause(&tr.where_clause);
        self.push_line(
            &format!("{vis}trait {}{gen}{where_str} {{", tr.name),
            tr.span,
        );
        self.indent += 1;
        for assoc in &tr.assoc_types {
            let bounds = if assoc.bounds.is_empty() {
                String::new()
            } else {
                let b: Vec<String> = assoc.bounds.iter().map(|t| self.format_type(t)).collect();
                format!(": {}", b.join(" + "))
            };
            self.push_line(&format!("type {}{bounds};", assoc.name), assoc.span);
        }
        for (idx, method) in tr.methods.iter().enumerate() {
            if idx > 0 || !tr.assoc_types.is_empty() {
                self.push_line("", method.span);
            }
            self.emit_doc_comments(&method.doc_comments, method.span);
            self.push_scope();
            self.push_generics(&method.generics);
            let mgen = self.emit_generics(&method.generics);
            let params = self.format_params(&method.params);
            let ret = match &method.return_type {
                Some(ty) => format!(" -> {}", self.format_type(ty)),
                None => String::new(),
            };
            let mwhere = self.format_where_clause(&method.where_clause);
            match &method.body {
                Some(body) => {
                    self.push_line(
                        &format!("fn {}{mgen}({params}){ret}{mwhere} {{", method.name),
                        method.span,
                    );
                    self.indent += 1;
                    for s in body {
                        self.emit_stmt(s);
                    }
                    self.indent -= 1;
                    self.push_line("}", method.span);
                }
                None => {
                    self.push_line(
                        &format!("fn {}{mgen}({params}){ret}{mwhere};", method.name),
                        method.span,
                    );
                }
            }
            self.pop_generics();
            self.pop_scope();
        }
        self.indent -= 1;
        self.push_line("}", tr.span);
        self.pop_generics();
    }

    fn format_params(&mut self, params: &[Param]) -> String {
        params
            .iter()
            .map(|p| match p {
                Param::SelfParam {
                    lifetime,
                    is_borrow,
                    is_mutable,
                    ..
                } => {
                    self.bind_local("self");
                    let lt = match lifetime {
                        Some(l) => format!("'{l} "),
                        None => String::new(),
                    };
                    match (*is_borrow, *is_mutable) {
                        (true, true) => format!("&{lt}mut self"),
                        (true, false) => format!("&{lt}self"),
                        (false, true) => "mut self".to_string(),
                        (false, false) => "self".to_string(),
                    }
                }
                Param::Typed {
                    is_mutable,
                    name,
                    ty,
                    ..
                } => {
                    self.bind_local(name);
                    let m = if *is_mutable { "mut " } else { "" };
                    format!("{m}{name}: {}", self.format_type(ty))
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    fn emit_impl(&mut self, im: &ImplDecl) {
        self.push_generics(&im.generics);
        let gen = self.emit_generics(&im.generics);
        let target = self.format_type(&im.target);
        let where_str = self.format_where_clause(&im.where_clause);
        let header = match &im.trait_ty {
            Some(tr) => format!(
                "impl{gen} {} for {target}{where_str} {{",
                self.format_type(tr)
            ),
            None => format!("impl{gen} {target}{where_str} {{"),
        };
        self.push_line(&header, im.span);
        self.indent += 1;
        for (name, ty, span) in &im.assoc_types {
            self.push_line(&format!("type {name} = {};", self.format_type(ty)), *span);
        }
        if !im.assoc_types.is_empty() && !im.methods.is_empty() {
            self.push_line("", im.span);
        }
        for (idx, method) in im.methods.iter().enumerate() {
            self.emit_item(method);
            if idx + 1 < im.methods.len() {
                self.push_line("", method.span);
            }
        }
        self.indent -= 1;
        self.push_line("}", im.span);
        self.pop_generics();
    }

    fn emit_stmt(&mut self, stmt: &Stmt) {
        match &stmt.kind {
            StmtKind::Let {
                is_mutable,
                pattern,
                ty,
                value,
            } => {
                let mut_kw = if *is_mutable { "mut " } else { "" };
                let pat_str = self.format_pattern(pattern);
                let ty_str = match ty {
                    Some(t) => format!(": {}", self.format_type(t)),
                    None => String::new(),
                };
                let val_str = self.format_expr(value);
                self.bind_pattern(pattern);
                self.push_line(
                    &format!("let {mut_kw}{pat_str}{ty_str} = {val_str};"),
                    stmt.span,
                );
            }
            StmtKind::Assign { target, op, value } => {
                let op_str = match op {
                    AssignOp::Assign => "=",
                    AssignOp::AddAssign => "+=",
                    AssignOp::SubAssign => "-=",
                    AssignOp::MulAssign => "*=",
                    AssignOp::DivAssign => "/=",
                };
                self.push_line(
                    &format!(
                        "{} {op_str} {};",
                        self.format_expr(target),
                        self.format_expr(value)
                    ),
                    stmt.span,
                );
            }
            StmtKind::Return(opt) => match opt {
                Some(expr) => {
                    self.push_line(&format!("return {};", self.format_expr(expr)), stmt.span);
                }
                None => self.push_line("return;", stmt.span),
            },
            StmtKind::If {
                branches,
                else_branch,
            } => {
                for (idx, (cond, body)) in branches.iter().enumerate() {
                    let kw = if idx == 0 { "if" } else { "} else if" };
                    self.push_line(&format!("{kw} {} {{", self.format_expr(cond)), cond.span);
                    self.indent += 1;
                    self.push_scope();
                    for s in body {
                        self.emit_stmt(s);
                    }
                    self.pop_scope();
                    self.indent -= 1;
                }
                if let Some(else_body) = else_branch {
                    self.push_line("} else {", stmt.span);
                    self.indent += 1;
                    self.push_scope();
                    for s in else_body {
                        self.emit_stmt(s);
                    }
                    self.pop_scope();
                    self.indent -= 1;
                }
                self.push_line("}", stmt.span);
            }
            StmtKind::While { cond, body } => {
                self.push_line(&format!("while {} {{", self.format_expr(cond)), stmt.span);
                self.indent += 1;
                self.push_scope();
                for s in body {
                    self.emit_stmt(s);
                }
                self.pop_scope();
                self.indent -= 1;
                self.push_line("}", stmt.span);
            }
            StmtKind::Loop { body } => {
                self.push_line("loop {", stmt.span);
                self.indent += 1;
                self.push_scope();
                for s in body {
                    self.emit_stmt(s);
                }
                self.pop_scope();
                self.indent -= 1;
                self.push_line("}", stmt.span);
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                let pat_str = self.format_pattern(pattern);
                let iter_str = self.format_expr(iter);
                self.push_line(&format!("for {pat_str} in {iter_str} {{"), stmt.span);
                self.indent += 1;
                self.push_scope();
                self.bind_pattern(pattern);
                for s in body {
                    self.emit_stmt(s);
                }
                self.pop_scope();
                self.indent -= 1;
                self.push_line("}", stmt.span);
            }
            StmtKind::Match { expr, arms } => {
                self.push_line(&format!("match {} {{", self.format_expr(expr)), stmt.span);
                self.indent += 1;
                for arm in arms {
                    self.push_scope();
                    self.bind_pattern(&arm.pattern);
                    let pat_str = self.format_pattern(&arm.pattern);
                    let guard_str = match &arm.guard {
                        Some(g) => format!(" if {}", self.format_expr(g)),
                        None => String::new(),
                    };
                    self.push_line(&format!("{pat_str}{guard_str} => {{"), arm.span);
                    self.indent += 1;
                    for s in &arm.body {
                        self.emit_stmt(s);
                    }
                    self.pop_scope();
                    self.indent -= 1;
                    self.push_line("}", arm.span);
                }
                self.indent -= 1;
                self.push_line("}", stmt.span);
            }
            StmtKind::Unsafe { body } => {
                self.push_line("unsafe {", stmt.span);
                self.indent += 1;
                self.push_scope();
                for s in body {
                    self.emit_stmt(s);
                }
                self.pop_scope();
                self.indent -= 1;
                self.push_line("}", stmt.span);
            }
            StmtKind::LetElse {
                pattern,
                ty,
                value,
                else_body,
            } => {
                let pat_str = self.format_pattern(pattern);
                let ty_str = match ty {
                    Some(t) => format!(": {}", self.format_type(t)),
                    None => String::new(),
                };
                let val_str = self.format_expr(value);
                self.push_line(
                    &format!("let {pat_str}{ty_str} = {val_str} else {{"),
                    stmt.span,
                );
                self.indent += 1;
                self.push_scope();
                for s in else_body {
                    self.emit_stmt(s);
                }
                self.pop_scope();
                self.indent -= 1;
                self.push_line("};", stmt.span);
                self.bind_pattern(pattern);
            }
            StmtKind::IfLet {
                pattern,
                expr,
                body,
                else_branch,
            } => {
                let pat_str = self.format_pattern(pattern);
                let expr_str = self.format_expr(expr);
                self.push_line(&format!("if let {pat_str} = {expr_str} {{"), stmt.span);
                self.indent += 1;
                self.push_scope();
                self.bind_pattern(pattern);
                for s in body {
                    self.emit_stmt(s);
                }
                self.pop_scope();
                self.indent -= 1;
                if let Some(else_body) = else_branch {
                    self.push_line("} else {", stmt.span);
                    self.indent += 1;
                    self.push_scope();
                    for s in else_body {
                        self.emit_stmt(s);
                    }
                    self.pop_scope();
                    self.indent -= 1;
                }
                self.push_line("}", stmt.span);
            }
            StmtKind::WhileLet {
                pattern,
                expr,
                body,
            } => {
                let pat_str = self.format_pattern(pattern);
                let expr_str = self.format_expr(expr);
                self.push_line(&format!("while let {pat_str} = {expr_str} {{"), stmt.span);
                self.indent += 1;
                self.push_scope();
                self.bind_pattern(pattern);
                for s in body {
                    self.emit_stmt(s);
                }
                self.pop_scope();
                self.indent -= 1;
                self.push_line("}", stmt.span);
            }
            StmtKind::RawRust(raw) => self.emit_raw_rust(raw, stmt.span),
            StmtKind::Comment(text) => {
                if text.is_empty() {
                    self.push_line("//", stmt.span);
                } else {
                    self.push_line(&format!("// {text}"), stmt.span);
                }
            }
            StmtKind::Break => self.push_line("break;", stmt.span),
            StmtKind::Continue => self.push_line("continue;", stmt.span),
            StmtKind::Pass => self.push_line("// pass", stmt.span),
            StmtKind::Expr(expr) => {
                self.push_line(&format!("{};", self.format_expr(expr)), stmt.span);
            }
        }
    }

    fn format_pattern(&self, pat: &Pattern) -> String {
        match &pat.kind {
            PatternKind::Wildcard => "_".to_string(),
            PatternKind::Ident { is_mutable, name } => {
                if *is_mutable {
                    format!("mut {name}")
                } else {
                    name.clone()
                }
            }
            PatternKind::Tuple(items) => {
                if items.len() == 1 {
                    format!("({},)", self.format_pattern(&items[0]))
                } else {
                    let parts: Vec<String> = items.iter().map(|p| self.format_pattern(p)).collect();
                    format!("({})", parts.join(", "))
                }
            }
            PatternKind::Or(alts) => {
                let parts: Vec<String> = alts.iter().map(|p| self.format_pattern(p)).collect();
                parts.join(" | ")
            }
            PatternKind::Literal(expr) => self.format_expr(expr),
            PatternKind::Variant { path, args } => {
                let p = path.join("::");
                if args.is_empty() {
                    p
                } else {
                    let a: Vec<String> = args.iter().map(|arg| self.format_pattern(arg)).collect();
                    format!("{p}({})", a.join(", "))
                }
            }
            PatternKind::Struct {
                path,
                fields,
                has_rest,
            } => {
                let p = path.join("::");
                let mut parts: Vec<String> = fields
                    .iter()
                    .map(|(k, sub)| match sub {
                        Some(pat) => format!("{k}: {}", self.format_pattern(pat)),
                        None => k.clone(),
                    })
                    .collect();
                if *has_rest {
                    parts.push("..".to_string());
                }
                format!("{p} {{ {} }}", parts.join(", "))
            }
        }
    }

    fn format_expr(&self, expr: &Expr) -> String {
        match &expr.kind {
            ExprKind::IntLit(v) | ExprKind::FloatLit(v) => v.clone(),
            ExprKind::BoolLit(b) => b.to_string(),
            ExprKind::StringLit(s) => format_rust_string_literal(s),
            ExprKind::CharLit(c) => format!("'{c}'"),
            ExprKind::Ident(name) => map_type_name(name).to_string(),
            ExprKind::Path(segs) => segs
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    if i == 0 {
                        map_type_name(s).to_string()
                    } else {
                        s.clone()
                    }
                })
                .collect::<Vec<_>>()
                .join("::"),
            ExprKind::Borrow { is_mutable, expr } => {
                let kw = if *is_mutable { "&mut " } else { "&" };
                format!("{kw}{}", self.format_expr(expr))
            }
            ExprKind::Try(inner) => match &inner.kind {
                ExprKind::Binary { .. }
                | ExprKind::Unary { .. }
                | ExprKind::Range { .. }
                | ExprKind::Borrow { .. }
                | ExprKind::Closure { .. }
                | ExprKind::Await(_) => {
                    format!("({})?", self.format_expr(inner))
                }
                _ => format!("{}?", self.format_expr(inner)),
            },
            ExprKind::Await(inner) => {
                format!("({}).await", self.format_expr(inner))
            }
            ExprKind::Unary { op, expr } => {
                let op_str = match op {
                    UnaryOp::Neg => "-",
                    UnaryOp::Not => "!",
                    UnaryOp::Deref => "*",
                };
                match &expr.kind {
                    ExprKind::Binary { .. } | ExprKind::Range { .. } => {
                        format!("{op_str}({})", self.format_expr(expr))
                    }
                    _ => format!("{op_str}{}", self.format_expr(expr)),
                }
            }
            ExprKind::Binary { left, op, right } => {
                let op_str = match op {
                    BinaryOp::Add => "+",
                    BinaryOp::Sub => "-",
                    BinaryOp::Mul => "*",
                    BinaryOp::Div => "/",
                    BinaryOp::Mod => "%",
                    BinaryOp::Eq => "==",
                    BinaryOp::Ne => "!=",
                    BinaryOp::Lt => "<",
                    BinaryOp::Le => "<=",
                    BinaryOp::Gt => ">",
                    BinaryOp::Ge => ">=",
                    BinaryOp::And => "&&",
                    BinaryOp::Or => "||",
                };
                format!(
                    "{} {op_str} {}",
                    self.format_expr_with_parens(left, *op, true),
                    self.format_expr_with_parens(right, *op, false)
                )
            }
            ExprKind::Range {
                start,
                end,
                inclusive,
            } => {
                let op = if *inclusive { "..=" } else { ".." };
                format!("{}{op}{}", self.format_expr(start), self.format_expr(end))
            }
            ExprKind::Call {
                callee,
                type_args,
                args,
            } => {
                if type_args.is_empty() {
                    if let ExprKind::Ident(name) = &callee.kind {
                        if name == "print" || name == "eprint" {
                            let macro_name = if name == "print" {
                                "println!"
                            } else {
                                "eprintln!"
                            };
                            return self.format_print_macro(macro_name, args);
                        }
                        if name == "panic" || name == "assert" {
                            let arg_strs: Vec<String> =
                                args.iter().map(|a| self.format_expr(a)).collect();
                            return format!("{name}!({})", arg_strs.join(", "));
                        }
                    }
                }
                let callee_str = self.format_expr(callee);
                let arg_strs: Vec<String> = args.iter().map(|a| self.format_expr(a)).collect();
                if type_args.is_empty() {
                    format!("{callee_str}({})", arg_strs.join(", "))
                } else {
                    let t_strs: Vec<String> =
                        type_args.iter().map(|t| self.format_type(t)).collect();
                    if args.is_empty() && is_constructor_callee(callee) {
                        format!("{callee_str}::<{}>::new()", t_strs.join(", "))
                    } else {
                        format!(
                            "{callee_str}::<{}>({})",
                            t_strs.join(", "),
                            arg_strs.join(", ")
                        )
                    }
                }
            }
            ExprKind::MacroCall { path, delim, body } => {
                let p = path.join("::");
                let (open, close) = match delim {
                    '[' => ('[', ']'),
                    '{' => ('{', '}'),
                    _ => ('(', ')'),
                };
                format!("{p}!{open}{body}{close}")
            }
            ExprKind::FieldAccess { base, field } => {
                let base_str = self.format_expr(base);
                if self.is_static_path_expr(base) {
                    format!("{base_str}::{field}")
                } else {
                    format!("{base_str}.{field}")
                }
            }
            ExprKind::TupleIndex { base, index } => {
                format!("{}.{index}", self.format_expr(base))
            }
            ExprKind::Index { base, index } => {
                format!("{}[{}]", self.format_expr(base), self.format_expr(index))
            }
            ExprKind::Tuple(items) => {
                if items.len() == 1 {
                    format!("({},)", self.format_expr(&items[0]))
                } else {
                    let parts: Vec<String> = items.iter().map(|i| self.format_expr(i)).collect();
                    format!("({})", parts.join(", "))
                }
            }
            ExprKind::Array(items) => {
                let parts: Vec<String> = items.iter().map(|i| self.format_expr(i)).collect();
                format!("[{}]", parts.join(", "))
            }
            ExprKind::ArrayRepeat { value, len } => {
                format!("[{}; {}]", self.format_expr(value), self.format_expr(len))
            }
            ExprKind::StructInit { path, fields } => {
                let p = path.join("::");
                let f_strs: Vec<String> = fields
                    .iter()
                    .map(|(k, v)| format!("{k}: {}", self.format_expr(v)))
                    .collect();
                format!("{p} {{ {} }}", f_strs.join(", "))
            }
            ExprKind::Closure {
                is_move,
                params,
                body,
            } => {
                self.push_scope();
                let p_strs: Vec<String> = params
                    .iter()
                    .map(|p| {
                        self.bind_local(&p.name);
                        let m = if p.is_mutable { "mut " } else { "" };
                        match &p.ty {
                            Some(t) => format!("{m}{}: {}", p.name, self.format_type(t)),
                            None => format!("{m}{}", p.name),
                        }
                    })
                    .collect();
                let mv = if *is_move { "move " } else { "" };
                let body_str = self.format_expr(body);
                self.pop_scope();
                format!("{mv}|{}| {body_str}", p_strs.join(", "))
            }
            ExprKind::Group(inner) => format!("({})", self.format_expr(inner)),
        }
    }

    fn format_expr_with_parens(&self, expr: &Expr, parent_op: BinaryOp, is_left: bool) -> String {
        match &expr.kind {
            ExprKind::Binary { op, .. } => {
                let parent_prec = precedence(parent_op);
                let child_prec = precedence(*op);
                let needs_parens =
                    child_prec < parent_prec || (!is_left && child_prec == parent_prec);
                if needs_parens {
                    return format!("({})", self.format_expr(expr));
                }
            }
            ExprKind::Range { .. } => {
                return format!("({})", self.format_expr(expr));
            }
            _ => {}
        }
        self.format_expr(expr)
    }

    fn format_print_macro(&self, macro_name: &str, args: &[Expr]) -> String {
        if args.is_empty() {
            return format!("{macro_name}()");
        }
        if let ExprKind::StringLit(_) = &args[0].kind {
            let parts: Vec<String> = args.iter().map(|a| self.format_expr(a)).collect();
            return format!("{macro_name}({})", parts.join(", "));
        }
        let placeholders = vec!["{}"; args.len()].join(" ");
        let formatted_args: Vec<String> = args.iter().map(|a| self.format_expr(a)).collect();
        format!(
            "{macro_name}(\"{placeholders}\", {})",
            formatted_args.join(", ")
        )
    }

    fn format_type(&self, ty: &Type) -> String {
        match &ty.kind {
            TypeKind::Unit => "()".to_string(),
            TypeKind::Lifetime(lt) => format!("'{lt}"),
            TypeKind::ConstExpr(expr) => self.format_expr(expr),
            TypeKind::Slice(inner) => format!("[{}]", self.format_type(inner)),
            TypeKind::Array { elem, len } => {
                format!("[{}; {}]", self.format_type(elem), self.format_expr(len))
            }
            TypeKind::Tuple(items) => {
                if items.len() == 1 {
                    format!("({},)", self.format_type(&items[0]))
                } else {
                    let parts: Vec<String> = items.iter().map(|t| self.format_type(t)).collect();
                    format!("({})", parts.join(", "))
                }
            }
            TypeKind::Dynamic(inner) => format!("dyn {}", self.format_type(inner)),
            TypeKind::Borrow {
                lifetime,
                is_mutable,
                inner,
            } => {
                let lt = match lifetime {
                    Some(l) => format!("'{l} "),
                    None => String::new(),
                };
                let mut_kw = if *is_mutable { "mut " } else { "" };
                format!("&{lt}{mut_kw}{}", self.format_type(inner))
            }
            TypeKind::FnTrait { name, params, ret } => {
                let ps: Vec<String> = params.iter().map(|p| self.format_type(p)).collect();
                let r = match ret {
                    Some(rt) => format!(" -> {}", self.format_type(rt)),
                    None => String::new(),
                };
                format!("{name}({}){r}", ps.join(", "))
            }
            TypeKind::Named {
                path,
                args,
                assoc_args,
            } => {
                let mapped_path = if path.len() == 1 {
                    map_type_name(&path[0]).to_string()
                } else {
                    path.join("::")
                };
                if args.is_empty() && assoc_args.is_empty() {
                    mapped_path
                } else {
                    let mut all_args: Vec<String> =
                        args.iter().map(|t| self.format_type(t)).collect();
                    for (name, ty) in assoc_args {
                        all_args.push(format!("{name} = {}", self.format_type(ty)));
                    }
                    format!("{mapped_path}<{}>", all_args.join(", "))
                }
            }
        }
    }
}

fn map_type_name(name: &str) -> &str {
    match name {
        "Int8" => "i8",
        "Int16" => "i16",
        "Int32" => "i32",
        "Int64" => "i64",
        "Int128" => "i128",
        "ISize" => "isize",
        "UInt8" => "u8",
        "UInt16" => "u16",
        "UInt32" => "u32",
        "UInt64" => "u64",
        "UInt128" => "u128",
        "USize" => "usize",
        "Float32" => "f32",
        "Float64" => "f64",
        "Bool" => "bool",
        "Char" => "char",
        "Vector" => "Vec",
        other => other,
    }
}

fn is_constructor_callee(callee: &Expr) -> bool {
    let last_seg = match &callee.kind {
        ExprKind::Ident(name) => Some(name.as_str()),
        ExprKind::Path(segs) => segs.last().map(String::as_str),
        ExprKind::FieldAccess { field, .. } => Some(field.as_str()),
        _ => None,
    };
    let Some(name) = last_seg else {
        return false;
    };
    matches!(
        name,
        "Vector"
            | "Vec"
            | "HashMap"
            | "HashSet"
            | "BTreeMap"
            | "BTreeSet"
            | "Box"
            | "String"
            | "Option"
            | "Result"
    ) || name.chars().next().is_some_and(|c| c.is_ascii_uppercase())
}

fn precedence(op: BinaryOp) -> u8 {
    match op {
        BinaryOp::Or => 1,
        BinaryOp::And => 2,
        BinaryOp::Eq | BinaryOp::Ne | BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
            3
        }
        BinaryOp::Add | BinaryOp::Sub => 4,
        BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => 5,
    }
}

fn format_rust_string_literal(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\0' => out.push_str("\\0"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use simplerust_lexer::lex;
    use simplerust_parser::parse;

    #[test]
    fn lowers_hashmap_and_borrowing_faithfully() {
        let src = "\
import std.collections: HashMap

function update(msg: borrow mutable String):
    msg.push_str(\"!\")

public function main():
    let mutable users = HashMap[String, Int32]()
    users.insert(String.from(\"Alice\"), 25)
    let mutable s = String.from(\"hi\")
    update(borrow mutable s)
    print(\"{} {}\", s, users.len())
";
        let tokens = lex(src).expect("lex");
        let prog = parse(&tokens).expect("parse");
        let out = generate(&prog);
        assert!(out.rust_code.contains("use std::collections::HashMap;"));
        assert!(out.rust_code.contains("fn update(msg: &mut String)"));
        assert!(out
            .rust_code
            .contains("let mut users = HashMap::<String, i32>::new();"));
        assert!(out.rust_code.contains("String::from(\"Alice\")"));
        assert!(out.rust_code.contains("update(&mut s);"));
        assert!(out
            .rust_code
            .contains("println!(\"{} {}\", s, users.len());"));
        assert!(out.source_map.lookup_rust_line(4).is_some());
    }

    #[test]
    fn local_variable_shadows_module_name() {
        let src = "\
import std.fs

function demo(fs: borrow str) -> USize:
    return fs.len()
";
        let tokens = lex(src).expect("lex");
        let prog = parse(&tokens).expect("parse");
        let out = generate(&prog);
        assert!(out.rust_code.contains("return fs.len();"));
        assert!(!out.rust_code.contains("fs::len()"));
    }

    #[test]
    fn never_silently_allocates_strings_or_arrays() {
        let src = "\
function check():
    let s = \"literal\"
    let arr = [1, 2, 3]
";
        let tokens = lex(src).expect("lex");
        let prog = parse(&tokens).expect("parse");
        let out = generate(&prog);
        assert!(out.rust_code.contains("let s = \"literal\";"));
        assert!(!out.rust_code.contains("to_string"));
        assert!(out.rust_code.contains("let arr = [1, 2, 3];"));
        assert!(!out.rust_code.contains("vec!"));
    }

    #[test]
    fn sourcemap_v2_tracks_columns_and_serializes_version_2() {
        let src = "public function main():\n    let x = 42\n";
        let sf = SourceFile::new("app.sr", src);
        let tokens = lex(src).expect("lex");
        let prog = parse(&tokens).expect("parse");
        let out = generate(&prog);
        let json = out.source_map.to_json("app.rs", &sf);
        assert!(json.contains("\"version\":2"));
        assert!(json.contains("\"rs_col\":"));
        assert!(json.contains("\"rs_end_col\":"));
        let let_line = out
            .rust_code
            .lines()
            .enumerate()
            .find(|(_, l)| l.contains("let x = 42"))
            .map(|(i, _)| i + 1)
            .expect("find let line");
        let span = out
            .source_map
            .lookup_rust_line_col(let_line, 6)
            .expect("column lookup");
        assert_eq!(sf.line_col(span.start).line, 2);
    }
}
