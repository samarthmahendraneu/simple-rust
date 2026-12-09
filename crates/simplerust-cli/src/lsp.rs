use std::collections::HashMap;
use std::io::{self, BufRead, Read, Write};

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
enum JsonValue {
    Null,
    Bool(bool),
    Number(String),
    Str(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    fn as_str(&self) -> Option<&str> {
        match self {
            JsonValue::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            JsonValue::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    fn as_usize(&self) -> Option<usize> {
        match self {
            JsonValue::Number(raw) => raw.parse::<usize>().ok(),
            _ => None,
        }
    }

    fn get(&self, key: &str) -> Option<&JsonValue> {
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

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn parse(input: &'a str) -> Result<JsonValue, &'static str> {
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
            // Ignore client responses carrying `result` or `error` without `method`.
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
                        r#"{{"capabilities":{{"textDocumentSync":{{"openClose":true,"change":1,"save":true}},"documentFormattingProvider":true}},"serverInfo":{{"name":"simplerust-lsp","version":"{version}"}}}}"#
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
                        publish_diagnostics(writer, uri, text)?;
                    } else if let Some(src) = docs.get(uri) {
                        publish_diagnostics(writer, uri, src)?;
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

    let uri_esc = json_escape(uri);
    let notif = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":"{uri_esc}","diagnostics":[{}]}}}}"#,
        diags.join(",")
    );
    write_lsp_frame(writer, &notif)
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

fn json_escape(s: &str) -> String {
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
