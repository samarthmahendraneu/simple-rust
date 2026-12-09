use std::collections::HashMap;
use std::io::{self, BufRead, Write};

use simplerust_diagnostics::{Diagnostic, Severity, SourceFile};
use simplerust_format::format_source;
use simplerust_lexer::lex;
use simplerust_parser::parse;

const MAX_LSP_FRAME_BYTES: usize = 16 * 1024 * 1024;
const MAX_JSON_DEPTH: usize = 64;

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
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = io::BufReader::new(stdin.lock());
    let mut writer = io::BufWriter::new(stdout.lock());
    handle_lsp_io(&mut reader, &mut writer)
}

/// Processes LSP JSON-RPC messages from `reader` and writes responses/notifications to `writer`.
pub fn handle_lsp_io(reader: &mut dyn BufRead, writer: &mut dyn Write) -> io::Result<()> {
    let mut docs: HashMap<String, String> = HashMap::new();
    let mut shutdown_requested = false;

    while let Some(payload) = read_lsp_frame(reader)? {
        let Ok(msg) = JsonParser::parse(&payload) else {
            continue;
        };
        let method = msg.get("method").and_then(JsonValue::as_str).unwrap_or("");
        let id = msg.get("id").and_then(JsonValue::as_raw_json_id);
        let params = msg.get("params");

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
                        docs.insert(uri.to_string(), text.to_string());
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
                    let new_text = params
                        .and_then(|p| p.get("contentChanges"))
                        .and_then(JsonValue::as_array)
                        .and_then(|changes| changes.last())
                        .and_then(|entry| entry.get("text"))
                        .and_then(JsonValue::as_str)
                        .or_else(|| {
                            params
                                .and_then(|p| p.get("text"))
                                .and_then(JsonValue::as_str)
                        });
                    if let Some(text) = new_text {
                        docs.insert(uri.to_string(), text.to_string());
                        publish_diagnostics(writer, uri, text)?;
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
                        docs.insert(uri.to_string(), text.to_string());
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
                            Ok(formatted) => {
                                let lines = src.split('\n').count().max(1);
                                let escaped = json_escape(&formatted);
                                format!(
                                    r#"[{{"range":{{"start":{{"line":0,"character":0}},"end":{{"line":{lines},"character":0}}}},"newText":"{escaped}"}}]"#
                                )
                            }
                            Err(_) => "[]".to_string(),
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
                let _ = shutdown_requested;
                break;
            }
            _ => {
                if let Some(req_id) = id {
                    let resp = format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":null}}"#);
                    write_lsp_frame(writer, &resp)?;
                }
            }
        }
    }
    Ok(())
}

fn publish_empty_diagnostics(writer: &mut dyn Write, uri: &str) -> io::Result<()> {
    let uri_esc = json_escape(uri);
    let notif = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":"{uri_esc}","diagnostics":[]}}}}"#
    );
    write_lsp_frame(writer, &notif)
}

fn diagnostic_to_json(sf: &SourceFile, err: &Diagnostic) -> String {
    let start = sf.line_col(err.span.start);
    let end = sf.line_col(err.span.end.max(err.span.start + 1));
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
        r#"{{"range":{{"start":{{"line":{},"character":{}}},"end":{{"line":{},"character":{}}}}},"severity":{severity},"code":"{}","source":"simplerust","message":"{}"}}"#,
        start.line.saturating_sub(1),
        start.col.saturating_sub(1),
        end.line.saturating_sub(1),
        end.col.saturating_sub(1),
        json_escape(err.code),
        json_escape(&msg)
    )
}

fn publish_diagnostics(writer: &mut dyn Write, uri: &str, text: &str) -> io::Result<()> {
    let sf = SourceFile::new(uri.to_string(), text.to_string());
    let mut diags = Vec::new();
    match lex(text) {
        Err(errs) => {
            for err in &errs {
                diags.push(diagnostic_to_json(&sf, err));
            }
        }
        Ok(tokens) => {
            if let Err(errs) = parse(&tokens) {
                for err in &errs {
                    diags.push(diagnostic_to_json(&sf, err));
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

/// Reads a single `Content-Length` framed LSP payload.
pub fn read_lsp_frame(reader: &mut dyn BufRead) -> io::Result<Option<String>> {
    let mut content_len: Option<usize> = None;
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, val)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_len = val.trim().parse::<usize>().ok();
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
        None => return Ok(None),
    };
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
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
