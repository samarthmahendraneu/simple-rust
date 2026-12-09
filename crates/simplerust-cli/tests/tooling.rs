use std::io::{BufReader, Cursor};
use std::path::PathBuf;

use simplerust_cli::lsp::{handle_lsp_io, read_lsp_frame, write_lsp_frame};
use simplerust_cli::{benchmark_pair, format_file, TempFile};
use simplerust_format::format_source;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn formatter_normalizes_and_is_idempotent() {
    let tmp = TempFile::new("fmt_test", "sr");
    std::fs::write(
        &tmp.path,
        "public function main():  \n  print(\"ok\")  \n\n\n",
    )
    .expect("write temp sr");

    let changed = format_file(&tmp.path, false).expect("format_file");
    assert!(changed);
    let content = std::fs::read_to_string(&tmp.path).expect("read formatted");
    assert_eq!(content, "public function main():\n    print(\"ok\")\n");

    let check_changed = format_file(&tmp.path, true).expect("check formatted");
    assert!(!check_changed);

    assert_eq!(format_source(&content).expect("reformat"), content);
}

#[test]
fn lsp_handles_initialize_diagnostics_formatting_and_shutdown() {
    let mut input = Vec::new();
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    let did_open_bad = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///bad.sr","text":"function main()\n    print(\"x\")\n"}}}"#;
    let did_open_good = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///good.sr","text":"function main():\n  print(\"ok\")\n"}}}"#;
    let fmt_req = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///good.sr"}}}"#;
    let shutdown = r#"{"jsonrpc":"2.0","id":3,"method":"shutdown"}"#;
    let exit = r#"{"jsonrpc":"2.0","method":"exit"}"#;

    for msg in [init, did_open_bad, did_open_good, fmt_req, shutdown, exit] {
        write_lsp_frame(&mut input, msg).expect("write frame");
    }

    let mut reader = BufReader::new(Cursor::new(input));
    let mut output = Vec::new();
    handle_lsp_io(&mut reader, &mut output).expect("handle_lsp_io");

    let mut out_reader = BufReader::new(Cursor::new(output));
    let mut frames = Vec::new();
    while let Some(frame) = read_lsp_frame(&mut out_reader).expect("read frame") {
        frames.push(frame);
    }

    assert_eq!(frames.len(), 5);
    assert!(frames[0].contains("documentFormattingProvider"));
    assert!(frames[0].contains("\"openClose\":true"));
    assert!(frames[1].contains("publishDiagnostics") && frames[1].contains("E0101"));
    assert!(frames[2].contains("publishDiagnostics") && frames[2].contains("\"diagnostics\":[]"));
    assert!(frames[3].contains("\"id\":2") && frames[3].contains("    print"));
    assert!(frames[4].contains("\"id\":3"));
}

#[test]
fn lsp_supports_jetbrains_content_changes_did_save_did_close_and_pretty_json() {
    let mut input = Vec::new();
    let init = "{\n  \"jsonrpc\": \"2.0\",\n  \"id\": \"init-1\",\n  \"method\": \"initialize\",\n  \"params\": {}\n}";
    let initialized = r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#;
    let config_change =
        r#"{"jsonrpc":"2.0","method":"workspace/didChangeConfiguration","params":{"settings":{}}}"#;
    // Open valid file.
    let did_open = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///jb.sr","languageId":"simplerust","version":1,"text":"function main():\n    print(\"hello\")\n"}}}"#;
    // didChange with nested `"method":` / `"id":` inside SimpleRust string literals in `contentChanges`.
    let did_change = r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///jb.sr","version":2},"contentChanges":[{"text":"function main()\n    print(\"{\\\"id\\\":99,\\\"method\\\":\\\"fake\\\"}\")\n"}]}}"#;
    let cancel = r#"{"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":99}}"#;
    let did_save = r#"{"jsonrpc":"2.0","method":"textDocument/didSave","params":{"textDocument":{"uri":"file:///jb.sr"}}}"#;
    let did_close = r#"{"jsonrpc":"2.0","method":"textDocument/didClose","params":{"textDocument":{"uri":"file:///jb.sr"}}}"#;
    let shutdown = r#"{"jsonrpc":"2.0","id":4,"method":"shutdown"}"#;
    let exit = r#"{"jsonrpc":"2.0","method":"exit"}"#;

    for msg in [
        init,
        initialized,
        config_change,
        did_open,
        did_change,
        cancel,
        did_save,
        did_close,
        shutdown,
        exit,
    ] {
        write_lsp_frame(&mut input, msg).expect("write frame");
    }

    let mut reader = BufReader::new(Cursor::new(input));
    let mut output = Vec::new();
    handle_lsp_io(&mut reader, &mut output).expect("handle_lsp_io");

    let mut out_reader = BufReader::new(Cursor::new(output));
    let mut frames = Vec::new();
    while let Some(frame) = read_lsp_frame(&mut out_reader).expect("read frame") {
        frames.push(frame);
    }

    assert_eq!(frames.len(), 6);
    assert!(frames[0].contains("\"id\":\"init-1\"") && frames[0].contains("\"save\":true"));
    assert!(frames[1].contains("publishDiagnostics") && frames[1].contains("\"diagnostics\":[]"));
    assert!(frames[2].contains("publishDiagnostics") && frames[2].contains("E0101"));
    assert!(frames[3].contains("publishDiagnostics") && frames[3].contains("E0101"));
    assert!(frames[4].contains("publishDiagnostics") && frames[4].contains("\"diagnostics\":[]"));
    assert!(frames[5].contains("\"id\":4"));
}

#[test]
fn benchmark_cli_runs_and_matches_reference_output() {
    let sr = workspace_root().join("tests/differential/hello.sr");
    let rs = workspace_root().join("tests/differential/hello.rs");
    let report = benchmark_pair(&sr, &rs, 2).expect("benchmark_pair");
    assert_eq!(report.sr_runs_ms.len(), 2);
    assert_eq!(report.rs_runs_ms.len(), 2);
    assert!(report.sr_size_bytes > 0);
}
