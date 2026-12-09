use std::collections::HashMap;
use std::io::{self, BufRead, Write};

use simplerust_diagnostics::SourceFile;
use simplerust_format::format_source;
use simplerust_lexer::lex;
use simplerust_parser::parse;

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
        let method = extract_json_string(&payload, "method").unwrap_or_default();
        let id = extract_json_raw_id(&payload);

        match method.as_str() {
            "initialize" => {
                if let Some(req_id) = id {
                    let result = r#"{"capabilities":{"textDocumentSync":1,"documentFormattingProvider":true},"serverInfo":{"name":"simplerust-lsp","version":"0.2.0"}}"#;
                    let resp = format!(r#"{{"jsonrpc":"2.0","id":{req_id},"result":{result}}}"#);
                    write_lsp_frame(writer, &resp)?;
                }
            }
            "initialized" => {}
            "textDocument/didOpen" | "textDocument/didChange" => {
                if let Some(uri) = extract_json_string(&payload, "uri") {
                    if let Some(text) = extract_json_string(&payload, "text") {
                        docs.insert(uri.clone(), text.clone());
                        publish_diagnostics(writer, &uri, &text)?;
                    }
                }
            }
            "textDocument/formatting" => {
                if let Some(req_id) = id {
                    let uri = extract_json_string(&payload, "uri").unwrap_or_default();
                    let edit_json = if let Some(src) = docs.get(&uri) {
                        match format_source(src) {
                            Ok(formatted) => {
                                let lines = src.lines().count().max(1);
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

fn publish_diagnostics(writer: &mut dyn Write, uri: &str, text: &str) -> io::Result<()> {
    let sf = SourceFile::new(uri, text);
    let diags = match lex(text) {
        Ok(tokens) => match parse(&tokens) {
            Ok(_) => Vec::new(),
            Err(d) => d,
        },
        Err(d) => d,
    };

    let diag_items: Vec<String> = diags
        .iter()
        .map(|d| {
            let start = sf.line_col(d.span.start);
            let end = sf.line_col(d.span.end.max(d.span.start));
            let s_line = start.line.saturating_sub(1);
            let s_char = start.col.saturating_sub(1);
            let e_line = end.line.saturating_sub(1);
            let e_char = end.col.saturating_sub(1).max(s_char + usize::from(s_line == e_line));
            let msg = json_escape(&format!("[{}] {}", d.code, d.message));
            format!(
                r#"{{"range":{{"start":{{"line":{s_line},"character":{s_char}}},"end":{{"line":{e_line},"character":{e_char}}}}},"severity":1,"source":"simplerust","message":"{msg}"}}"#
            )
        })
        .collect();

    let uri_esc = json_escape(uri);
    let note = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/publishDiagnostics","params":{{"uri":"{uri_esc}","diagnostics":[{}]}}}}"#,
        diag_items.join(",")
    );
    write_lsp_frame(writer, &note)
}

pub fn read_lsp_frame(reader: &mut dyn BufRead) -> io::Result<Option<String>> {
    let mut content_length: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = reader.read_line(&mut line)?;
        if n == 0 {
            return Ok(None);
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((k, v)) = trimmed.split_once(':') {
            if k.eq_ignore_ascii_case("Content-Length") {
                content_length = v.trim().parse::<usize>().ok();
            }
        }
    }
    let len = content_length.unwrap_or(0);
    if len == 0 || len > 16 * 1024 * 1024 {
        return Ok(None);
    }
    let mut buf = vec![0u8; len];
    reader.read_exact(&mut buf)?;
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

pub fn write_lsp_frame(writer: &mut dyn Write, body: &str) -> io::Result<()> {
    write!(writer, "Content-Length: {}\r\n\r\n{}", body.len(), body)?;
    writer.flush()
}

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn extract_json_raw_id(json: &str) -> Option<String> {
    let needle = "\"id\":";
    let idx = json.find(needle)?;
    let rest = json[idx + needle.len()..].trim_start();
    if let Some(after_quote) = rest.strip_prefix('"') {
        let end = after_quote.find('"')?;
        return Some(format!("\"{}\"", &after_quote[..end]));
    }
    let token: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    if token.is_empty() {
        None
    } else {
        Some(token)
    }
}

fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{key}\":");
    let idx = json.find(&pattern)?;
    let rest = json[idx + pattern.len()..].trim_start();
    let after_open = rest.strip_prefix('"')?;
    let mut out = String::new();
    let mut chars = after_open.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                other => out.push(other),
            },
            other => out.push(other),
        }
    }
    None
}
