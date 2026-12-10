use std::collections::HashMap;
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};

use simplerust_ast::{
    ItemKind, Param, Pattern, PatternKind, Program, Stmt, StmtKind, Type, TypeKind,
};
use simplerust_diagnostics::{Diagnostic, Severity, SourceFile};
use simplerust_format::format_source;
use simplerust_lexer::lex;
use simplerust_parser::parse;

const MAX_LSP_FRAME_BYTES: usize = 16 * 1024 * 1024;
const MAX_LSP_HEADER_BYTES: usize = 8 * 1024;
const MAX_LSP_HEADERS: usize = 64;
const MAX_JSON_DEPTH: usize = 64;
const MAX_OPEN_DOCS: usize = 256;

/// Minimal JSON value representation parsed using only the Rust standard library.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum JsonValue {
    Null,
    Bool(bool),
    Number(String),
    Str(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub(crate) fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            JsonValue::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    pub(crate) fn as_usize(&self) -> Option<usize> {
        match self {
            JsonValue::Number(raw) => raw.parse::<usize>().ok(),
            _ => None,
        }
    }

    pub(crate) fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(entries) => {
                entries.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
            }
            _ => None,
        }
    }

    fn as_raw_json_id(&self) -> Option<String> {
        match self {
            JsonValue::Number(raw) => Some(raw.clone()),
            JsonValue::Str(s) => Some(format!("\"{}\"", json_escape(s))),
            JsonValue::Null => Some("null".to_string()),
            _ => None,
        }
    }
}

pub(crate) struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    pub(crate) fn parse(input: &'a str) -> Result<JsonValue, &'static str> {
        let mut parser = Self {
            bytes: input.as_bytes(),
            pos: 0,
        };
        let value = parser.parse_value(0)?;
        parser.skip_ws();
        if parser.pos != parser.bytes.len() {
            return Err("trailing tokens after JSON value");
        }
        Ok(value)
    }

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue, &'static str> {
        if depth > MAX_JSON_DEPTH {
            return Err("JSON nesting depth exceeded");
        }
        self.skip_ws();
        match self.peek() {
            Some(b'n') => self.parse_literal(b"null", JsonValue::Null),
            Some(b't') => self.parse_literal(b"true", JsonValue::Bool(true)),
            Some(b'f') => self.parse_literal(b"false", JsonValue::Bool(false)),
            Some(b'"') => self.parse_string().map(JsonValue::Str),
            Some(b'[') => self.parse_array(depth + 1),
            Some(b'{') => self.parse_object(depth + 1),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            _ => Err("unexpected token in JSON value"),
        }
    }

    fn parse_literal(&mut self, lit: &[u8], value: JsonValue) -> Result<JsonValue, &'static str> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Ok(value)
        } else {
            Err("invalid JSON literal")
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue, &'static str> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(b'1'..=b'9') => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return Err("invalid JSON number"),
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err("invalid JSON fraction");
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return Err("invalid JSON exponent");
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let raw = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| "utf8")?;
        Ok(JsonValue::Number(raw.to_string()))
    }

    fn parse_string(&mut self) -> Result<String, &'static str> {
        if self.peek() != Some(b'"') {
            return Err("expected string opening quote");
        }
        self.pos += 1;
        let mut out = String::new();

        while let Some(&b) = self.bytes.get(self.pos) {
            if b == b'"' {
                self.pos += 1;
                return Ok(out);
            }
            if b == b'\\' {
                self.pos += 1;
                let esc = *self.bytes.get(self.pos).ok_or("unterminated escape")?;
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{0008}'),
                    b'f' => out.push('\u{000c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let code = self.parse_hex4()?;
                        if (0xD800..=0xDBFF).contains(&code) {
                            if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                return Err("unpaired UTF-16 high surrogate");
                            }
                            self.pos += 2;
                            let low = self.parse_hex4()?;
                            if !(0xDC00..=0xDFFF).contains(&low) {
                                return Err("invalid UTF-16 low surrogate");
                            }
                            let combined =
                                0x10000 + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                            let ch = char::from_u32(combined).ok_or("invalid scalar")?;
                            out.push(ch);
                        } else if (0xDC00..=0xDFFF).contains(&code) {
                            return Err("unpaired UTF-16 low surrogate");
                        } else {
                            let ch = char::from_u32(code as u32).ok_or("invalid scalar")?;
                            out.push(ch);
                        }
                    }
                    _ => return Err("invalid JSON escape"),
                }
            } else if b < 0x20 {
                return Err("unescaped control character in JSON string");
            } else if b < 0x80 {
                out.push(b as char);
                self.pos += 1;
            } else {
                let tail =
                    std::str::from_utf8(&self.bytes[self.pos..]).map_err(|_| "invalid utf8")?;
                let ch = tail.chars().next().ok_or("invalid utf8 char")?;
                out.push(ch);
                self.pos += ch.len_utf8();
            }
        }
        Err("unterminated JSON string")
    }

    fn parse_hex4(&mut self) -> Result<u16, &'static str> {
        let slice = self
            .bytes
            .get(self.pos..self.pos + 4)
            .ok_or("short unicode escape")?;
        if !slice.iter().all(|b| b.is_ascii_hexdigit()) {
            return Err("invalid hex digit");
        }
        let s = std::str::from_utf8(slice).map_err(|_| "invalid unicode escape")?;
        let val = u16::from_str_radix(s, 16).map_err(|_| "invalid hex digit")?;
        self.pos += 4;
        Ok(val)
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue, &'static str> {
        self.pos += 1; // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            items.push(self.parse_value(depth)?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err("expected ',' or ']' in JSON array"),
            }
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue, &'static str> {
        self.pos += 1; // '{'
        let mut entries = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err("expected ':' after JSON object key");
            }
            self.pos += 1;
            let value = self.parse_value(depth)?;
            entries.push((key, value));
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(entries));
                }
                _ => return Err("expected ',' or '}' in JSON object"),
            }
        }
    }
}

#[derive(Debug, Clone)]
struct SymbolEntry {
    name: String,
    kind: u8,
    detail: String,
    docs: String,
    params: Vec<String>,
    line: usize,
    col: usize,
    end_line: usize,
    end_col: usize,
}

impl SymbolEntry {
    #[allow(clippy::too_many_arguments)]
    fn new(
        name: String,
        kind: u8,
        detail: String,
        docs: String,
        line: usize,
        col: usize,
        end_line: usize,
        end_col: usize,
    ) -> Self {
        Self {
            name,
            kind,
            detail,
            docs,
            params: Vec::new(),
            line,
            col,
            end_line,
            end_col,
        }
    }

    fn with_params(mut self, params: Vec<String>) -> Self {
        self.params = params;
        self
    }
}

/// Runs the SimpleRust Language Server over stdin/stdout using LSP JSON-RPC 2.0.
pub fn serve_stdio() -> io::Result<()> {
    serve_stdio_checked().map(|_| ())
}

/// Runs the SimpleRust Language Server and returns whether `shutdown` was cleanly requested before `exit`.
pub fn serve_stdio_checked() -> io::Result<bool> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = io::BufWriter::new(stdout.lock());
    handle_lsp_io_inner(&mut reader, &mut writer)
}

/// Processes LSP JSON-RPC messages from `reader` and writes responses/notifications to `writer`.
pub fn handle_lsp_io(reader: &mut dyn BufRead, writer: &mut dyn Write) -> io::Result<()> {
    handle_lsp_io_inner(reader, writer).map(|_| ())
}

fn handle_lsp_io_inner(reader: &mut dyn BufRead, writer: &mut dyn Write) -> io::Result<bool> {
    let mut docs: HashMap<String, String> = HashMap::new();
    let mut shutdown_requested = false;

    while let Some(payload) = read_lsp_frame(reader)? {
        let msg = match JsonParser::parse(&payload) {
            Ok(v) => v,
            Err(_) => {
                let err_resp = r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}"#;
                write_lsp_frame(writer, err_resp)?;
                continue;
            }
        };

        if !matches!(msg, JsonValue::Object(_)) {
            let err_resp = r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32600,"message":"Invalid Request"}}"#;
            write_lsp_frame(writer, err_resp)?;
            continue;
        }

        let id = msg.get("id").and_then(JsonValue::as_raw_json_id);
        let Some(method) = msg.get("method").and_then(JsonValue::as_str) else {
            if msg.get("result").is_none() && msg.get("error").is_none() {
                let req_id = id.as_deref().unwrap_or("null");
                let err_resp = format!(
                    r#"{{"jsonrpc":"2.0","id":{req_id},"error":{{"code":-32600,"message":"Invalid Request"}}}}"#
                );
                write_lsp_frame(writer, &err_resp)?;
            }
            continue;
        };

        let params = msg.get("params");

        if shutdown_requested && !matches!(method, "exit") {
            if let Some(req_id) = id {
                let err_resp = format!(
                    r#"{{"jsonrpc":"2.0","id":{req_id},"error":{{"code":-32600,"message":"Invalid Request after shutdown"}}}}"#
                );
                write_lsp_frame(writer, &err_resp)?;
            }
            continue;
        }

        match method {
            "initialize" => {
                if let Some(req_id) = id {
                    let version = env!("CARGO_PKG_VERSION");
                    let result = format!(
                        r#"{{"capabilities":{{"textDocumentSync":{{"openClose":true,"change":1,"save":true}},"documentFormattingProvider":true,"hoverProvider":true,"definitionProvider":true,"documentSymbolProvider":true,"referencesProvider":true,"renameProvider":true,"codeActionProvider":true,"signatureHelpProvider":{{"triggerCharacters":["(",","]}},"completionProvider":{{"triggerCharacters":[".",":"]}}}},"serverInfo":{{"name":"simplerust-lsp","version":"{version}"}}}}"#
                    );
                    let resp = format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":{result}}}"#);
                    write_lsp_frame(writer, &resp)?;
                }
            }
            "initialized" | "$/cancelRequest" | "workspace/didChangeConfiguration" => {}
            "textDocument/didOpen" => {
                if let Some(td) = params.and_then(|p| p.get("textDocument")) {
                    if let (Some(uri), Some(text)) = (
                        td.get("uri").and_then(JsonValue::as_str),
                        td.get("text").and_then(JsonValue::as_str),
                    ) {
                        if docs.contains_key(uri) || docs.len() < MAX_OPEN_DOCS {
                            docs.insert(uri.to_string(), text.to_string());
                        }
                        publish_diagnostics(writer, uri, text)?;
                    }
                }
            }
            "textDocument/didChange" => {
                if let Some(uri) = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|td| td.get("uri"))
                    .and_then(JsonValue::as_str)
                {
                    let mut updated = false;
                    if let Some(changes) = params
                        .and_then(|p| p.get("contentChanges"))
                        .and_then(JsonValue::as_array)
                    {
                        for change in changes {
                            if let Some(text) = change.get("text").and_then(JsonValue::as_str) {
                                if let Some(range) = change.get("range") {
                                    if let Some(existing) = docs.get(uri).cloned() {
                                        if let Some(next_doc) =
                                            apply_utf16_range_edit(&existing, range, text)
                                        {
                                            docs.insert(uri.to_string(), next_doc);
                                            updated = true;
                                        }
                                    }
                                } else if docs.contains_key(uri) || docs.len() < MAX_OPEN_DOCS {
                                    docs.insert(uri.to_string(), text.to_string());
                                    updated = true;
                                }
                            }
                        }
                    } else if let Some(text) = params
                        .and_then(|p| p.get("text"))
                        .and_then(JsonValue::as_str)
                    {
                        if docs.contains_key(uri) || docs.len() < MAX_OPEN_DOCS {
                            docs.insert(uri.to_string(), text.to_string());
                            updated = true;
                        }
                    }
                    if updated {
                        if let Some(src) = docs.get(uri) {
                            publish_diagnostics(writer, uri, src)?;
                        }
                    }
                }
            }
            "textDocument/didSave" => {
                if let Some(uri) = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|td| td.get("uri"))
                    .and_then(JsonValue::as_str)
                {
                    if let Some(text) = params
                        .and_then(|p| p.get("text"))
                        .and_then(JsonValue::as_str)
                    {
                        if docs.contains_key(uri) || docs.len() < MAX_OPEN_DOCS {
                            docs.insert(uri.to_string(), text.to_string());
                        }
                        publish_save_diagnostics(writer, uri, text)?;
                    } else if let Some(src) = docs.get(uri) {
                        publish_save_diagnostics(writer, uri, src)?;
                    }
                }
            }
            "textDocument/didClose" => {
                if let Some(uri) = params
                    .and_then(|p| p.get("textDocument"))
                    .and_then(|td| td.get("uri"))
                    .and_then(JsonValue::as_str)
                {
                    docs.remove(uri);
                    publish_empty_diagnostics(writer, uri)?;
                }
            }
            "textDocument/documentSymbol" => {
                if let Some(req_id) = id {
                    let uri = params
                        .and_then(|p| p.get("textDocument"))
                        .and_then(|td| td.get("uri"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("");
                    let result = if let Some(src) = docs.get(uri) {
                        format_document_symbols(&build_symbol_index(src))
                    } else {
                        "[]".to_string()
                    };
                    let resp = format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":{result}}}"#);
                    write_lsp_frame(writer, &resp)?;
                }
            }
            "textDocument/hover" => {
                if let Some(req_id) = id {
                    let result = handle_hover(&docs, params);
                    let resp = format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":{result}}}"#);
                    write_lsp_frame(writer, &resp)?;
                }
            }
            "textDocument/definition" => {
                if let Some(req_id) = id {
                    let result = handle_definition(&docs, params);
                    let resp = format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":{result}}}"#);
                    write_lsp_frame(writer, &resp)?;
                }
            }
            "textDocument/completion" => {
                if let Some(req_id) = id {
                    let result = handle_completion(&docs, params);
                    let resp = format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":{result}}}"#);
                    write_lsp_frame(writer, &resp)?;
                }
            }
            "textDocument/signatureHelp" => {
                if let Some(req_id) = id {
                    let result = handle_signature_help(&docs, params);
                    let resp = format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":{result}}}"#);
                    write_lsp_frame(writer, &resp)?;
                }
            }
            "textDocument/references" => {
                if let Some(req_id) = id {
                    let result = handle_references(&docs, params);
                    let resp = format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":{result}}}"#);
                    write_lsp_frame(writer, &resp)?;
                }
            }
            "textDocument/rename" => {
                if let Some(req_id) = id {
                    let resp = match handle_rename(&docs, params) {
                        Ok(result) => {
                            format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":{result}}}"#)
                        }
                        Err((code, msg)) => format!(
                            r#"{{"jsonrpc":"2.0","id":{req_id},"error":{{"code":{code},"message":"{}"}}}}"#,
                            json_escape(msg)
                        ),
                    };
                    write_lsp_frame(writer, &resp)?;
                }
            }
            "textDocument/codeAction" => {
                if let Some(req_id) = id {
                    let result = handle_code_action(&docs, params);
                    let resp = format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":{result}}}"#);
                    write_lsp_frame(writer, &resp)?;
                }
            }
            "textDocument/formatting" => {
                if let Some(req_id) = id {
                    let uri = params
                        .and_then(|p| p.get("textDocument"))
                        .and_then(|td| td.get("uri"))
                        .and_then(JsonValue::as_str)
                        .unwrap_or("");
                    let edit_json = if let Some(src) = docs.get(uri) {
                        match format_source(src) {
                            Ok(formatted) if formatted != *src => {
                                let (end_line, end_char) = document_end_utf16(src);
                                let escaped = json_escape(&formatted);
                                format!(
                                    r#"[{{"range":{{"start":{{"line":0,"character":0}},"end":{{"line":{end_line},"character":{end_char}}}}},"newText":"{escaped}"}}]"#
                                )
                            }
                            _ => "[]".to_string(),
                        }
                    } else {
                        "[]".to_string()
                    };
                    let resp = format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":{edit_json}}}"#);
                    write_lsp_frame(writer, &resp)?;
                }
            }
            "shutdown" => {
                shutdown_requested = true;
                if let Some(req_id) = id {
                    let resp = format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":null}}"#);
                    write_lsp_frame(writer, &resp)?;
                }
            }
            "exit" => {
                break;
            }
            _ => {
                if let Some(req_id) = id {
                    let resp = format!(
                        r#"{{"jsonrpc":"2.0","id":{req_id},"error":{{"code":-32601,"message":"Method not found"}}}}"#
                    );
                    write_lsp_frame(writer, &resp)?;
                }
            }
        }
    }
    Ok(shutdown_requested)
}

fn build_symbol_index(src: &str) -> Vec<SymbolEntry> {
    let Ok(tokens) = lex(src) else {
        return Vec::new();
    };
    let Ok(program) = parse(&tokens) else {
        return Vec::new();
    };
    collect_program_symbols(src, &program)
}

fn format_lsp_type(ty: &Type) -> String {
    match &ty.kind {
        TypeKind::Named {
            path,
            args,
            assoc_args,
        } => {
            let base = path.join(".");
            let mut rendered: Vec<String> = args.iter().map(format_lsp_type).collect();
            for (n, t) in assoc_args {
                rendered.push(format!("{n} = {}", format_lsp_type(t)));
            }
            if rendered.is_empty() {
                base
            } else {
                format!("{base}[{}]", rendered.join(", "))
            }
        }
        TypeKind::Borrow {
            lifetime,
            is_mutable,
            inner,
        } => {
            let mut s = "borrow ".to_string();
            if let Some(lt) = lifetime {
                s.push_str(&format!("lifetime {lt} "));
            }
            if *is_mutable {
                s.push_str("mutable ");
            }
            s.push_str(&format_lsp_type(inner));
            s
        }
        TypeKind::Dynamic(inner) => format!("dynamic {}", format_lsp_type(inner)),
        TypeKind::Lifetime(lt) => format!("lifetime {lt}"),
        TypeKind::Slice(inner) => format!("[{}]", format_lsp_type(inner)),
        TypeKind::Array { elem, .. } => format!("[{}; N]", format_lsp_type(elem)),
        TypeKind::Tuple(items) => {
            let parts: Vec<String> = items.iter().map(format_lsp_type).collect();
            format!("({})", parts.join(", "))
        }
        TypeKind::FnTrait { name, params, ret } => {
            let ps: Vec<String> = params.iter().map(format_lsp_type).collect();
            match ret {
                Some(rt) => format!("{name}({}) -> {}", ps.join(", "), format_lsp_type(rt)),
                None => format!("{name}({})", ps.join(", ")),
            }
        }
        TypeKind::ConstExpr(_) => "const".to_string(),
        TypeKind::Unit => "()".to_string(),
    }
}

fn format_lsp_param(p: &Param) -> String {
    match p {
        Param::SelfParam {
            lifetime,
            is_borrow,
            is_mutable,
            ..
        } => {
            let mut s = String::new();
            if *is_borrow {
                s.push_str("borrow ");
            }
            if let Some(lt) = lifetime {
                s.push_str(&format!("lifetime {lt} "));
            }
            if *is_mutable {
                s.push_str("mutable ");
            }
            s.push_str("self");
            s
        }
        Param::Typed {
            is_mutable,
            name,
            ty,
            ..
        } => {
            if *is_mutable {
                format!("mutable {name}: {}", format_lsp_type(ty))
            } else {
                format!("{name}: {}", format_lsp_type(ty))
            }
        }
    }
}

fn format_fn_sig(
    name: &str,
    params: &[Param],
    return_type: Option<&Type>,
    kw: &str,
) -> (String, Vec<String>) {
    let param_strs: Vec<String> = params.iter().map(format_lsp_param).collect();
    let ret = return_type
        .map(|t| format!(" -> {}", format_lsp_type(t)))
        .unwrap_or_default();
    let sig = format!("{kw} {name}({}){ret}", param_strs.join(", "));
    (sig, param_strs)
}

fn collect_program_symbols(src: &str, program: &Program) -> Vec<SymbolEntry> {
    let mut syms = Vec::new();
    for item in &program.items {
        let docs = item.doc_comments.join("\n");
        let (sl, sc) = byte_offset_to_utf16_pos(src, item.span.start);
        let (el, ec) = byte_offset_to_utf16_pos(src, item.span.end);
        match &item.kind {
            ItemKind::Function(f) => {
                let (sig, param_strs) =
                    format_fn_sig(&f.name, &f.params, f.return_type.as_ref(), "function");
                syms.push(
                    SymbolEntry::new(f.name.clone(), 12, sig, docs, sl, sc, el, ec)
                        .with_params(param_strs),
                );
                collect_param_and_stmt_symbols(src, &f.params, &f.body, &mut syms);
            }
            ItemKind::Struct(s) => {
                let field_preview: Vec<String> = s
                    .fields
                    .iter()
                    .map(|f| format!("{}: {}", f.name, format_lsp_type(&f.ty)))
                    .collect();
                let detail = if s.is_tuple {
                    let tf: Vec<String> = s
                        .tuple_fields
                        .iter()
                        .map(|t| format_lsp_type(&t.ty))
                        .collect();
                    format!("struct {}({})", s.name, tf.join(", "))
                } else if field_preview.is_empty() {
                    format!("struct {}", s.name)
                } else {
                    format!("struct {} {{ {} }}", s.name, field_preview.join(", "))
                };
                syms.push(SymbolEntry::new(
                    s.name.clone(),
                    23,
                    detail,
                    docs,
                    sl,
                    sc,
                    el,
                    ec,
                ));
                for field in &s.fields {
                    let (fl, fc) = byte_offset_to_utf16_pos(src, field.span.start);
                    let (fel, fec) = byte_offset_to_utf16_pos(src, field.span.end);
                    syms.push(SymbolEntry::new(
                        field.name.clone(),
                        8,
                        format!("{}.{}: {}", s.name, field.name, format_lsp_type(&field.ty)),
                        field.doc_comments.join("\n"),
                        fl,
                        fc,
                        fel,
                        fec,
                    ));
                }
            }
            ItemKind::Enum(e) => {
                syms.push(SymbolEntry::new(
                    e.name.clone(),
                    10,
                    format!("enum {}", e.name),
                    docs,
                    sl,
                    sc,
                    el,
                    ec,
                ));
                for var in &e.variants {
                    let (vl, vc) = byte_offset_to_utf16_pos(src, var.span.start);
                    let (vel, vec) = byte_offset_to_utf16_pos(src, var.span.end);
                    syms.push(SymbolEntry::new(
                        var.name.clone(),
                        22,
                        format!("{}.{}", e.name, var.name),
                        var.doc_comments.join("\n"),
                        vl,
                        vc,
                        vel,
                        vec,
                    ));
                }
            }
            ItemKind::Trait(t) => {
                syms.push(SymbolEntry::new(
                    t.name.clone(),
                    11,
                    format!("trait {}", t.name),
                    docs,
                    sl,
                    sc,
                    el,
                    ec,
                ));
                for m in &t.methods {
                    let (ml, mc) = byte_offset_to_utf16_pos(src, m.span.start);
                    let (mel, mec) = byte_offset_to_utf16_pos(src, m.span.end);
                    let (sig, pstrs) =
                        format_fn_sig(&m.name, &m.params, m.return_type.as_ref(), "function");
                    syms.push(
                        SymbolEntry::new(
                            m.name.clone(),
                            6,
                            format!("{}: {sig}", t.name),
                            m.doc_comments.join("\n"),
                            ml,
                            mc,
                            mel,
                            mec,
                        )
                        .with_params(pstrs),
                    );
                }
            }
            ItemKind::Impl(im) => {
                for m_item in &im.methods {
                    if let ItemKind::Function(f) = &m_item.kind {
                        let (ml, mc) = byte_offset_to_utf16_pos(src, f.span.start);
                        let (mel, mec) = byte_offset_to_utf16_pos(src, f.span.end);
                        let (sig, pstrs) =
                            format_fn_sig(&f.name, &f.params, f.return_type.as_ref(), "method");
                        syms.push(
                            SymbolEntry::new(
                                f.name.clone(),
                                6,
                                sig,
                                m_item.doc_comments.join("\n"),
                                ml,
                                mc,
                                mel,
                                mec,
                            )
                            .with_params(pstrs),
                        );
                        collect_param_and_stmt_symbols(src, &f.params, &f.body, &mut syms);
                    }
                }
            }
            ItemKind::Const(c) => {
                syms.push(SymbolEntry::new(
                    c.name.clone(),
                    14,
                    format!("const {}: {}", c.name, format_lsp_type(&c.ty)),
                    docs,
                    sl,
                    sc,
                    el,
                    ec,
                ));
            }
            ItemKind::Static(s) => {
                syms.push(SymbolEntry::new(
                    s.name.clone(),
                    13,
                    format!("static {}: {}", s.name, format_lsp_type(&s.ty)),
                    docs,
                    sl,
                    sc,
                    el,
                    ec,
                ));
            }
            ItemKind::Module(m) => {
                syms.push(SymbolEntry::new(
                    m.name.clone(),
                    2,
                    format!("module {}", m.name),
                    docs,
                    sl,
                    sc,
                    el,
                    ec,
                ));
            }
            ItemKind::MacroDef(md) => {
                syms.push(SymbolEntry::new(
                    md.name.clone(),
                    12,
                    format!("macro {}", md.name),
                    docs,
                    sl,
                    sc,
                    el,
                    ec,
                ));
            }
            ItemKind::Import(_)
            | ItemKind::ExternBlock(_)
            | ItemKind::MacroCall { .. }
            | ItemKind::RawRust(_) => {}
        }
    }
    syms
}

fn collect_param_and_stmt_symbols(
    src: &str,
    params: &[Param],
    body: &[Stmt],
    syms: &mut Vec<SymbolEntry>,
) {
    for p in params {
        if let Param::Typed { name, ty, span, .. } = p {
            let (sl, sc) = byte_offset_to_utf16_pos(src, span.start);
            let (el, ec) = byte_offset_to_utf16_pos(src, span.end);
            syms.push(SymbolEntry::new(
                name.clone(),
                13,
                format!("parameter {name}: {}", format_lsp_type(ty)),
                String::new(),
                sl,
                sc,
                el,
                ec,
            ));
        }
    }
    for stmt in body {
        match &stmt.kind {
            StmtKind::Let { pattern, .. } | StmtKind::LetElse { pattern, .. } => {
                collect_pattern_vars(src, pattern, syms);
            }
            StmtKind::If {
                branches,
                else_branch,
            } => {
                for (_, b) in branches {
                    collect_param_and_stmt_symbols(src, &[], b, syms);
                }
                if let Some(eb) = else_branch {
                    collect_param_and_stmt_symbols(src, &[], eb, syms);
                }
            }
            StmtKind::IfLet {
                pattern,
                body,
                else_branch,
                ..
            } => {
                collect_pattern_vars(src, pattern, syms);
                collect_param_and_stmt_symbols(src, &[], body, syms);
                if let Some(eb) = else_branch {
                    collect_param_and_stmt_symbols(src, &[], eb, syms);
                }
            }
            StmtKind::WhileLet { pattern, body, .. } | StmtKind::For { pattern, body, .. } => {
                collect_pattern_vars(src, pattern, syms);
                collect_param_and_stmt_symbols(src, &[], body, syms);
            }
            StmtKind::While { body, .. } | StmtKind::Loop { body } | StmtKind::Unsafe { body } => {
                collect_param_and_stmt_symbols(src, &[], body, syms);
            }
            StmtKind::Match { arms, .. } => {
                for arm in arms {
                    collect_pattern_vars(src, &arm.pattern, syms);
                    collect_param_and_stmt_symbols(src, &[], &arm.body, syms);
                }
            }
            _ => {}
        }
    }
}

fn collect_pattern_vars(src: &str, pat: &Pattern, syms: &mut Vec<SymbolEntry>) {
    let (sl, sc) = byte_offset_to_utf16_pos(src, pat.span.start);
    let (el, ec) = byte_offset_to_utf16_pos(src, pat.span.end);
    match &pat.kind {
        PatternKind::Ident { name, .. } => {
            syms.push(SymbolEntry::new(
                name.clone(),
                13,
                format!("let {name}"),
                String::new(),
                sl,
                sc,
                el,
                ec,
            ));
        }
        PatternKind::Tuple(items) | PatternKind::Or(items) => {
            for p in items {
                collect_pattern_vars(src, p, syms);
            }
        }
        PatternKind::Variant { args, .. } => {
            for p in args {
                collect_pattern_vars(src, p, syms);
            }
        }
        PatternKind::Struct { fields, .. } => {
            for (name, sub) in fields {
                match sub {
                    Some(p) => collect_pattern_vars(src, p, syms),
                    None => syms.push(SymbolEntry::new(
                        name.clone(),
                        13,
                        format!("let {name}"),
                        String::new(),
                        sl,
                        sc,
                        el,
                        ec,
                    )),
                }
            }
        }
        PatternKind::Wildcard | PatternKind::Literal(_) => {}
    }
}

fn format_document_symbols(syms: &[SymbolEntry]) -> String {
    let top: Vec<String> = syms
        .iter()
        .filter(|s| matches!(s.kind, 2 | 6 | 10 | 11 | 12 | 14 | 23))
        .map(|s| {
            format!(
                r#"{{"name":"{}","detail":"{}","kind":{},"range":{{"start":{{"line":{},"character":{}}},"end":{{"line":{},"character":{}}}}},"selectionRange":{{"start":{{"line":{},"character":{}}},"end":{{"line":{},"character":{}}}}}}}"#,
                json_escape(&s.name),
                json_escape(&s.detail),
                s.kind,
                s.line,
                s.col,
                s.end_line,
                s.end_col,
                s.line,
                s.col,
                s.line,
                s.col + s.name.encode_utf16().count()
            )
        })
        .collect();
    format!("[{}]", top.join(","))
}

fn extract_uri_and_pos(params: Option<&JsonValue>) -> Option<(&str, usize, usize)> {
    let p = params?;
    let uri = p.get("textDocument")?.get("uri")?.as_str()?;
    let pos = p.get("position")?;
    let line = pos.get("line")?.as_usize()?;
    let ch = pos.get("character")?.as_usize()?;
    Some((uri, line, ch))
}

fn word_at_utf16_pos(src: &str, line: usize, character: usize) -> Option<String> {
    let byte = utf16_pos_to_byte(src, line, character)?;
    let bytes = src.as_bytes();
    let mut start = byte.min(bytes.len());
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    let mut end = byte.min(bytes.len());
    while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
        end += 1;
    }
    if start < end {
        Some(src[start..end].to_string())
    } else {
        None
    }
}

fn handle_hover(docs: &HashMap<String, String>, params: Option<&JsonValue>) -> String {
    let Some((uri, line, ch)) = extract_uri_and_pos(params) else {
        return "null".to_string();
    };
    let Some(src) = docs.get(uri) else {
        return "null".to_string();
    };
    let Some(word) = word_at_utf16_pos(src, line, ch) else {
        return "null".to_string();
    };
    let syms = build_symbol_index(src);
    if let Some(sym) = syms.iter().find(|s| s.name == word) {
        let mut md = format!("```simplerust\n{}\n```", sym.detail);
        if !sym.docs.is_empty() {
            md.push_str("\n\n");
            md.push_str(&sym.docs);
        }
        return format!(
            r#"{{"contents":{{"kind":"markdown","value":"{}"}}}}"#,
            json_escape(&md)
        );
    }
    if let Some(doc) = builtin_keyword_hover(&word) {
        return format!(
            r#"{{"contents":{{"kind":"markdown","value":"{}"}}}}"#,
            json_escape(doc)
        );
    }
    "null".to_string()
}

fn builtin_keyword_hover(word: &str) -> Option<&'static str> {
    match word {
        "borrow" => Some("`borrow T` lowers to Rust `&T` (shared reference, zero copy/clone)."),
        "mutable" => Some("`mutable` lowers to Rust `mut`."),
        "lifetime" => Some("`lifetime a` lowers to Rust lifetime `'a`."),
        "function" => Some("`function` lowers to Rust `fn`."),
        "where" => {
            Some("`where` introduces explicit trait/lifetime bounds identically to Rust `where`.")
        }
        "rust" => {
            Some("`rust:` raw block passes indented Rust syntax verbatim to the output `.rs` file.")
        }
        "Vector" => Some("`Vector[T]` lowers to Rust `Vec<T>`."),
        "HashMap" => Some("`HashMap[K, V]` lowers to `std::collections::HashMap<K, V>`."),
        _ => None,
    }
}

fn handle_definition(docs: &HashMap<String, String>, params: Option<&JsonValue>) -> String {
    let Some((uri, line, ch)) = extract_uri_and_pos(params) else {
        return "null".to_string();
    };
    let Some(src) = docs.get(uri) else {
        return "null".to_string();
    };
    let Some(word) = word_at_utf16_pos(src, line, ch) else {
        return "null".to_string();
    };

    let syms = build_symbol_index(src);
    if let Some(sym) = syms.iter().find(|s| s.kind != 2 && s.name == word) {
        return format!(
            r#"{{"uri":"{}","range":{{"start":{{"line":{},"character":{}}},"end":{{"line":{},"character":{}}}}}}}"#,
            json_escape(uri),
            sym.line,
            sym.col,
            sym.end_line,
            sym.end_col
        );
    }

    // Search sibling `.sr` module files if `uri` is a `file://` path.
    if let Some(file_path) = uri_to_path(uri) {
        if let Some(parent) = file_path.parent() {
            if syms.iter().any(|s| s.kind == 2 && s.name == word) {
                for cand in [
                    parent.join(format!("{word}.sr")),
                    parent.join(&word).join("mod.sr"),
                ] {
                    if cand.is_file() {
                        let target_uri = path_to_uri(&cand);
                        return format!(
                            r#"{{"uri":"{}","range":{{"start":{{"line":0,"character":0}},"end":{{"line":0,"character":0}}}}}}"#,
                            json_escape(&target_uri)
                        );
                    }
                }
            }
            for sym in syms.iter().filter(|s| s.kind == 2) {
                for cand in [
                    parent.join(format!("{}.sr", sym.name)),
                    parent.join(&sym.name).join("mod.sr"),
                ] {
                    if let Ok(mod_src) = fs::read_to_string(&cand) {
                        let mod_syms = build_symbol_index(&mod_src);
                        if let Some(found) = mod_syms.iter().find(|s| s.name == word) {
                            let target_uri = path_to_uri(&cand);
                            return format!(
                                r#"{{"uri":"{}","range":{{"start":{{"line":{},"character":{}}},"end":{{"line":{},"character":{}}}}}}}"#,
                                json_escape(&target_uri),
                                found.line,
                                found.col,
                                found.end_line,
                                found.end_col
                            );
                        }
                    }
                }
            }
        }
    }

    if let Some(sym) = syms.iter().find(|s| s.name == word) {
        return format!(
            r#"{{"uri":"{}","range":{{"start":{{"line":{},"character":{}}},"end":{{"line":{},"character":{}}}}}}}"#,
            json_escape(uri),
            sym.line,
            sym.col,
            sym.end_line,
            sym.end_col
        );
    }

    "null".to_string()
}

fn handle_completion(docs: &HashMap<String, String>, params: Option<&JsonValue>) -> String {
    let uri = params
        .and_then(|p| p.get("textDocument"))
        .and_then(|td| td.get("uri"))
        .and_then(JsonValue::as_str)
        .unwrap_or("");
    let mut items = Vec::new();
    let mut seen = std::collections::HashSet::new();

    if let Some(src) = docs.get(uri) {
        for sym in build_symbol_index(src) {
            if seen.insert(sym.name.clone()) {
                let comp_kind = match sym.kind {
                    12 | 6 => 3, // Function/Method
                    23 => 22,    // Struct
                    10 => 13,    // Enum
                    11 => 8,     // Trait/Interface
                    _ => 6,      // Variable/Const
                };
                items.push(format!(
                    r#"{{"label":"{}","kind":{comp_kind},"detail":"{}"}}"#,
                    json_escape(&sym.name),
                    json_escape(&sym.detail)
                ));
            }
        }
    }
    for kw in [
        "function",
        "public",
        "let",
        "mutable",
        "borrow",
        "lifetime",
        "struct",
        "enum",
        "trait",
        "implement",
        "where",
        "const",
        "static",
        "if",
        "elif",
        "else",
        "while",
        "for",
        "match",
        "case",
        "try",
        "async",
        "await",
        "unsafe",
        "rust",
        "Vector",
        "HashMap",
        "Option",
        "Result",
    ] {
        if seen.insert(kw.to_string()) {
            items.push(format!(r#"{{"label":"{kw}","kind":14}}"#));
        }
    }
    format!("[{}]", items.join(","))
}

fn find_enclosing_call_and_param(src: &str, byte_pos: usize) -> Option<(String, usize)> {
    let prefix = src.get(..byte_pos.min(src.len()))?;
    let bytes = prefix.as_bytes();
    let mut depth = 0i32;
    let mut active_param = 0usize;
    let mut open_paren_idx: Option<usize> = None;

    let mut i = bytes.len();
    while i > 0 {
        i -= 1;
        match bytes[i] {
            b')' | b']' => depth += 1,
            b'(' => {
                if depth == 0 {
                    open_paren_idx = Some(i);
                    break;
                }
                depth -= 1;
            }
            b'[' => depth -= 1,
            b',' if depth == 0 => active_param += 1,
            _ => {}
        }
    }
    let paren = open_paren_idx?;
    let mut end = paren;
    while end > 0 && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let mut start = end;
    while start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_') {
        start -= 1;
    }
    if start < end {
        Some((prefix[start..end].to_string(), active_param))
    } else {
        None
    }
}

fn handle_signature_help(docs: &HashMap<String, String>, params: Option<&JsonValue>) -> String {
    let Some((uri, line, ch)) = extract_uri_and_pos(params) else {
        return "null".to_string();
    };
    let Some(src) = docs.get(uri) else {
        return "null".to_string();
    };
    let Some(byte_pos) = utf16_pos_to_byte(src, line, ch) else {
        return "null".to_string();
    };
    let Some((callee, active_param)) = find_enclosing_call_and_param(src, byte_pos) else {
        return "null".to_string();
    };
    let syms = build_symbol_index(src);
    let found = syms
        .into_iter()
        .find(|s| s.name == callee && matches!(s.kind, 12 | 6));
    let Some(sym) = found else {
        return "null".to_string();
    };
    let param_objs: Vec<String> = sym
        .params
        .iter()
        .map(|p| format!(r#"{{"label":"{}"}}"#, json_escape(p)))
        .collect();
    let clamped_param = if sym.params.is_empty() {
        0
    } else {
        active_param.min(sym.params.len() - 1)
    };
    format!(
        r#"{{"signatures":[{{"label":"{}","parameters":[{}]}}],"activeSignature":0,"activeParameter":{clamped_param}}}"#,
        json_escape(&sym.detail),
        param_objs.join(",")
    )
}

fn find_word_occurrences_utf16(src: &str, word: &str) -> Vec<(usize, usize, usize, usize)> {
    if word.is_empty() {
        return Vec::new();
    }
    let bytes = src.as_bytes();
    let mut ranges = Vec::new();
    let mut i = 0usize;
    let mut in_str = false;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if bytes[i] == b'#' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            if &src[start..i] == word {
                let (sl, sc) = byte_offset_to_utf16_pos(src, start);
                let (el, ec) = byte_offset_to_utf16_pos(src, i);
                ranges.push((sl, sc, el, ec));
            }
            continue;
        }
        i += 1;
    }
    ranges
}

fn collect_workspace_sr_files(uri: &str, src: &str) -> Vec<(String, String)> {
    let mut files = vec![(uri.to_string(), src.to_string())];
    let syms = build_symbol_index(src);
    if let Some(file_path) = uri_to_path(uri) {
        if let Some(parent) = file_path.parent() {
            for sym in syms.iter().filter(|s| s.kind == 2) {
                for cand in [
                    parent.join(format!("{}.sr", sym.name)),
                    parent.join(&sym.name).join("mod.sr"),
                ] {
                    if let Ok(mod_src) = fs::read_to_string(&cand) {
                        files.push((path_to_uri(&cand), mod_src));
                    }
                }
            }
        }
    }
    files
}

fn handle_references(docs: &HashMap<String, String>, params: Option<&JsonValue>) -> String {
    let Some((uri, line, ch)) = extract_uri_and_pos(params) else {
        return "[]".to_string();
    };
    let Some(src) = docs.get(uri) else {
        return "[]".to_string();
    };
    let Some(word) = word_at_utf16_pos(src, line, ch) else {
        return "[]".to_string();
    };
    let mut locs = Vec::new();
    for (f_uri, f_src) in collect_workspace_sr_files(uri, src) {
        let u_esc = json_escape(&f_uri);
        for (sl, sc, el, ec) in find_word_occurrences_utf16(&f_src, &word) {
            locs.push(format!(
                r#"{{"uri":"{u_esc}","range":{{"start":{{"line":{sl},"character":{sc}}},"end":{{"line":{el},"character":{ec}}}}}}}"#
            ));
        }
    }
    format!("[{}]", locs.join(","))
}

fn is_valid_sr_ident(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    !matches!(
        name,
        "public"
            | "function"
            | "let"
            | "mutable"
            | "borrow"
            | "lifetime"
            | "import"
            | "module"
            | "as"
            | "struct"
            | "enum"
            | "implement"
            | "trait"
            | "type"
            | "return"
            | "if"
            | "elif"
            | "else"
            | "while"
            | "for"
            | "in"
            | "loop"
            | "break"
            | "continue"
            | "match"
            | "case"
            | "try"
            | "dynamic"
            | "lambda"
            | "move"
            | "async"
            | "await"
            | "unsafe"
            | "const"
            | "extern"
            | "static"
            | "where"
            | "macro"
            | "and"
            | "or"
            | "not"
            | "true"
            | "false"
            | "pass"
    )
}

fn handle_rename(
    docs: &HashMap<String, String>,
    params: Option<&JsonValue>,
) -> Result<String, (i32, &'static str)> {
    let Some((uri, line, ch)) = extract_uri_and_pos(params) else {
        return Ok("null".to_string());
    };
    let Some(new_name) = params
        .and_then(|p| p.get("newName"))
        .and_then(JsonValue::as_str)
    else {
        return Err((-32602, "missing newName parameter"));
    };
    if !is_valid_sr_ident(new_name) {
        return Err((-32602, "newName must be a valid non-keyword identifier"));
    }
    let Some(src) = docs.get(uri) else {
        return Ok("null".to_string());
    };
    let Some(word) = word_at_utf16_pos(src, line, ch) else {
        return Ok("null".to_string());
    };
    let new_esc = json_escape(new_name);
    let mut changes_entries = Vec::new();
    for (f_uri, f_src) in collect_workspace_sr_files(uri, src) {
        let edits: Vec<String> = find_word_occurrences_utf16(&f_src, &word)
            .into_iter()
            .map(|(sl, sc, el, ec)| {
                format!(
                    r#"{{"range":{{"start":{{"line":{sl},"character":{sc}}},"end":{{"line":{el},"character":{ec}}}}},"newText":"{new_esc}"}}"#
                )
            })
            .collect();
        if !edits.is_empty() {
            changes_entries.push(format!(
                r#""{}":[{}]"#,
                json_escape(&f_uri),
                edits.join(",")
            ));
        }
    }
    Ok(format!(
        r#"{{"changes":{{{}}}}}"#,
        changes_entries.join(",")
    ))
}

fn handle_code_action(docs: &HashMap<String, String>, params: Option<&JsonValue>) -> String {
    let Some(uri) = params
        .and_then(|p| p.get("textDocument"))
        .and_then(|td| td.get("uri"))
        .and_then(JsonValue::as_str)
    else {
        return "[]".to_string();
    };
    let Some(src) = docs.get(uri) else {
        return "[]".to_string();
    };
    let Ok(formatted) = format_source(src) else {
        return "[]".to_string();
    };
    if formatted == *src {
        return "[]".to_string();
    }
    let (end_line, end_char) = document_end_utf16(src);
    format!(
        r#"[{{"title":"Format SimpleRust document","kind":"source.fixAll","edit":{{"changes":{{"{}":[{{"range":{{"start":{{"line":0,"character":0}},"end":{{"line":{end_line},"character":{end_char}}}}},"newText":"{}"}}]}}}}}}]"#,
        json_escape(uri),
        json_escape(&formatted)
    )
}

fn uri_to_path(uri: &str) -> Option<PathBuf> {
    uri.strip_prefix("file://").map(PathBuf::from)
}

fn path_to_uri(path: &Path) -> String {
    format!("file://{}", path.display())
}

fn document_end_utf16(src: &str) -> (usize, usize) {
    if src.is_empty() {
        return (0, 0);
    }
    let line = src.bytes().filter(|&b| b == b'\n').count();
    let last_line = src.rsplit('\n').next().unwrap_or("").trim_end_matches('\r');
    let character = last_line.encode_utf16().count();
    (line, character)
}

fn apply_utf16_range_edit(doc: &str, range: &JsonValue, replacement: &str) -> Option<String> {
    let start = range.get("start")?;
    let end = range.get("end")?;
    let s_line = start.get("line")?.as_usize()?;
    let s_char = start.get("character")?.as_usize()?;
    let e_line = end.get("line")?.as_usize()?;
    let e_char = end.get("character")?.as_usize()?;
    let s_byte = utf16_pos_to_byte(doc, s_line, s_char)?;
    let e_byte = utf16_pos_to_byte(doc, e_line, e_char)?;
    if s_byte > e_byte {
        return None;
    }
    let mut out = String::with_capacity(doc.len() - (e_byte - s_byte) + replacement.len());
    out.push_str(&doc[..s_byte]);
    out.push_str(replacement);
    out.push_str(&doc[e_byte..]);
    Some(out)
}

fn utf16_pos_to_byte(doc: &str, target_line: usize, target_utf16_col: usize) -> Option<usize> {
    let mut cur_line = 0usize;
    let mut line_start = 0usize;
    for (idx, b) in doc.bytes().enumerate() {
        if cur_line == target_line {
            break;
        }
        if b == b'\n' {
            cur_line += 1;
            line_start = idx + 1;
        }
    }
    if cur_line != target_line {
        return Some(doc.len());
    }
    let rest = &doc[line_start..];
    let line_end = rest.find('\n').map_or(doc.len(), |rel| line_start + rel);
    let line_slice = doc[line_start..line_end].trim_end_matches('\r');
    let mut utf16_seen = 0usize;
    for (rel_byte, ch) in line_slice.char_indices() {
        if utf16_seen >= target_utf16_col {
            return Some(line_start + rel_byte);
        }
        utf16_seen += ch.len_utf16();
    }
    Some(line_start + line_slice.len())
}

fn byte_offset_to_utf16_pos(src: &str, byte_offset: usize) -> (usize, usize) {
    let clamped = byte_offset.min(src.len());
    let mut safe_end = clamped;
    while safe_end > 0 && !src.is_char_boundary(safe_end) {
        safe_end -= 1;
    }
    let prefix = &src[..safe_end];
    let line = prefix.bytes().filter(|&b| b == b'\n').count();
    let line_start = prefix.rfind('\n').map_or(0, |p| p + 1);
    let col_utf16 = prefix[line_start..]
        .trim_end_matches('\r')
        .encode_utf16()
        .count();
    (line, col_utf16)
}

fn publish_empty_diagnostics(writer: &mut dyn Write, uri: &str) -> io::Result<()> {
    let uri_esc = json_escape(uri);
    let notif = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":"{uri_esc}","diagnostics":[]}}}}"#
    );
    write_lsp_frame(writer, &notif)
}

fn diagnostic_to_json(src: &str, err: &Diagnostic) -> String {
    let (s_line, s_col) = byte_offset_to_utf16_pos(src, err.span.start);
    let (e_line, e_col) =
        byte_offset_to_utf16_pos(src, err.span.end.max(err.span.start.saturating_add(1)));
    let severity = match err.severity {
        Severity::Error => 1,
        Severity::Warning => 2,
        Severity::Note => 3,
    };
    let msg = match &err.hint {
        Some(hint) => format!("{} (hint: {})", err.message, hint),
        None => err.message.clone(),
    };
    format!(
        r#"{{"range":{{"start":{{"line":{s_line},"character":{s_col}}},"end":{{"line":{e_line},"character":{e_col}}}}},"severity":{severity},"code":"{}","source":"simplerust","message":"{}"}}"#,
        json_escape(err.code),
        json_escape(&msg)
    )
}

fn publish_diagnostics(writer: &mut dyn Write, uri: &str, text: &str) -> io::Result<()> {
    let diags = collect_frontend_diags(uri, text);
    let uri_esc = json_escape(uri);
    let notif = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":"{uri_esc}","diagnostics":[{}]}}}}"#,
        diags.join(",")
    );
    write_lsp_frame(writer, &notif)
}

fn publish_save_diagnostics(writer: &mut dyn Write, uri: &str, text: &str) -> io::Result<()> {
    let mut diags = collect_frontend_diags(uri, text);
    if diags.is_empty() {
        if let Some(path) = uri_to_path(uri).filter(|p| p.is_file()) {
            if let Err(rustc_err) = crate::check_file(&path) {
                for line in rustc_err.lines() {
                    if let Some(msg) = line.strip_prefix("error") {
                        let (l, c) = extract_diag_line_col(&rustc_err).unwrap_or((0, 0));
                        diags.push(format!(
                            r#"{{"range":{{"start":{{"line":{l},"character":{c}}},"end":{{"line":{l},"character":{}}}}},"severity":1,"source":"simplerust (rustc)","message":"{}"}}"#,
                            c + 1,
                            json_escape(&format!("error{msg}"))
                        ));
                        break;
                    }
                }
                if diags.is_empty() {
                    diags.push(format!(
                        r#"{{"range":{{"start":{{"line":0,"character":0}},"end":{{"line":0,"character":1}}}},"severity":1,"source":"simplerust (rustc)","message":"{}"}}"#,
                        json_escape(rustc_err.lines().next().unwrap_or(&rustc_err))
                    ));
                }
            }
        }
    }
    let uri_esc = json_escape(uri);
    let notif = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":"{uri_esc}","diagnostics":[{}]}}}}"#,
        diags.join(",")
    );
    write_lsp_frame(writer, &notif)
}

fn extract_diag_line_col(stderr: &str) -> Option<(usize, usize)> {
    for line in stderr.lines() {
        if let Some(after_arrow) = line.trim().strip_prefix("--> ") {
            let mut parts = after_arrow.rsplitn(3, ':');
            let col_s = parts.next()?;
            let line_s = parts.next()?;
            if let (Ok(l), Ok(c)) = (line_s.parse::<usize>(), col_s.parse::<usize>()) {
                return Some((l.saturating_sub(1), c.saturating_sub(1)));
            }
        }
    }
    None
}

fn collect_frontend_diags(uri: &str, text: &str) -> Vec<String> {
    let _ = SourceFile::new(uri.to_string(), text.to_string());
    let mut diags = Vec::new();
    match lex(text) {
        Err(errs) => {
            for err in &errs {
                diags.push(diagnostic_to_json(text, err));
            }
        }
        Ok(tokens) => {
            if let Err(errs) = parse(&tokens) {
                for err in &errs {
                    diags.push(diagnostic_to_json(text, err));
                }
            }
        }
    }
    diags
}

fn read_bounded_header_line(reader: &mut dyn BufRead) -> io::Result<Option<String>> {
    let mut raw = Vec::new();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if raw.is_empty() {
                return Ok(None);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "unterminated LSP header line",
            ));
        }
        let nl_pos = available.iter().position(|&b| b == b'\n');
        let take = nl_pos.map_or(available.len(), |p| p + 1);
        if raw.len().saturating_add(take) > MAX_LSP_HEADER_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "LSP header line exceeds maximum length",
            ));
        }
        raw.extend_from_slice(&available[..take]);
        reader.consume(take);
        if nl_pos.is_some() {
            let line = String::from_utf8(raw)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
            return Ok(Some(line));
        }
    }
}

/// Reads a single `Content-Length` framed LSP payload.
pub fn read_lsp_frame(reader: &mut dyn BufRead) -> io::Result<Option<String>> {
    let mut content_len: Option<usize> = None;
    let mut saw_header_line = false;

    for header_idx in 0..=MAX_LSP_HEADERS {
        let Some(line) = read_bounded_header_line(reader)? else {
            if !saw_header_line {
                return Ok(None);
            }
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "EOF inside LSP headers",
            ));
        };
        saw_header_line = true;
        if header_idx == MAX_LSP_HEADERS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "too many LSP headers",
            ));
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, val)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                if content_len.is_some() {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "duplicate Content-Length header",
                    ));
                }
                let parsed = val.trim().parse::<usize>().map_err(|_| {
                    io::Error::new(io::ErrorKind::InvalidData, "invalid Content-Length header")
                })?;
                content_len = Some(parsed);
            }
        }
    }

    let len = match content_len {
        Some(n) if n <= MAX_LSP_FRAME_BYTES => n,
        Some(_) => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "LSP frame exceeds maximum size",
            ))
        }
        None => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "missing Content-Length header",
            ))
        }
    };

    let mut buf = Vec::new();
    let mut limited = reader.take(len as u64);
    limited.read_to_end(&mut buf)?;
    if buf.len() != len {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "truncated LSP frame payload",
        ));
    }
    String::from_utf8(buf)
        .map(Some)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

/// Writes a single `Content-Length` framed LSP payload.
pub fn write_lsp_frame(writer: &mut dyn Write, body: &str) -> io::Result<()> {
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    writer.flush()
}

pub(crate) fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                use std::fmt::Write;
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufReader, Cursor};

    #[test]
    fn json_parser_handles_surrogates_escapes_and_depth_limit() {
        let parsed =
            JsonParser::parse(r#"{"rocket":"\uD83D\uDE80","n":1e2,"b":true}"#).expect("valid json");
        assert_eq!(parsed.get("rocket").and_then(JsonValue::as_str), Some("🚀"));

        assert!(JsonParser::parse(r#"{"a":"\u+041"}"#).is_err());
        assert!(JsonParser::parse(r#"{"a":"\uD800"}"#).is_err());
        assert!(JsonParser::parse(r#"{"a":"\uDC00"}"#).is_err());
        assert!(JsonParser::parse(r#"{"a":01}"#).is_err());

        let depth_64 = format!("{}0{}", "[".repeat(64), "]".repeat(64));
        assert!(JsonParser::parse(&depth_64).is_ok());
        let depth_65 = format!("{}0{}", "[".repeat(65), "]".repeat(65));
        assert!(JsonParser::parse(&depth_65).is_err());
    }

    #[test]
    fn read_lsp_frame_enforces_header_and_size_bounds() {
        let mut r = BufReader::new(Cursor::new(b"Content-Length: 16777217\r\n\r\n"));
        assert!(read_lsp_frame(&mut r).is_err());

        let mut missing_cl =
            BufReader::new(Cursor::new(b"Content-Type: application/json\r\n\r\n{}"));
        assert!(read_lsp_frame(&mut missing_cl).is_err());

        let mut truncated = BufReader::new(Cursor::new(b"Content-Length: 100\r\n\r\nabc"));
        assert!(read_lsp_frame(&mut truncated).is_err());

        let mut dup = BufReader::new(Cursor::new(
            b"Content-Length: 2\r\nContent-Length: 2\r\n\r\n{}",
        ));
        assert!(read_lsp_frame(&mut dup).is_err());
    }
}
