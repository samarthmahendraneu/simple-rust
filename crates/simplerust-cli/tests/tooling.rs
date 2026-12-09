use std::io::{BufReader, Cursor};
use std::path::PathBuf;
use std::process::Command;

use simplerust_cli::lsp::{handle_lsp_io, read_lsp_frame, write_lsp_frame};
use simplerust_cli::{
    benchmark_pair, eject_project, format_file, new_project, review_files, TempDir, TempFile,
};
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

#[test]
fn review_command_produces_simplerust_diff_for_rust_changes() {
    let old_rs = TempFile::new("review_old", "rs");
    let new_rs = TempFile::new("review_new", "rs");
    std::fs::write(
        &old_rs.path,
        "pub fn total(items: &Vec<i32>) -> i32 {\n    let sum = 0;\n    return sum;\n}\n",
    )
    .expect("write old rs");
    std::fs::write(
        &new_rs.path,
        "pub fn total(items: &mut Vec<i32>) -> i32 {\n    let mut sum = 1;\n    return sum;\n}\n",
    )
    .expect("write new rs");

    let single = review_files(&old_rs.path, None).expect("single review");
    assert!(single.contains("public function total(items: borrow Vector[Int32]) -> Int32:"));

    let diff = review_files(&old_rs.path, Some(&new_rs.path)).expect("diff review");
    assert!(diff.contains("--- a/"));
    assert!(diff.contains("+++ b/"));
    assert!(diff.contains("-public function total(items: borrow Vector[Int32]) -> Int32:"));
    assert!(diff.contains("+public function total(items: borrow mutable Vector[Int32]) -> Int32:"));
    assert!(diff.contains("-    let sum = 0"));
    assert!(diff.contains("+    let mutable sum = 1"));
}

#[test]
fn eject_project_exports_standalone_compilable_rust_crate() {
    let work = TempDir::new("eject_src").expect("temp work");
    let proj = new_project(&work.path, "demo_service").expect("new_project");
    let out_dir = work.path.join("ejected_rust");

    let report = eject_project(&proj, &out_dir, true).expect("eject_project");
    assert_eq!(report.transpiled, 1);
    assert!(report.formatted_with_rustfmt);
    assert_eq!(report.files.len(), 1);

    let cargo_toml = std::fs::read_to_string(out_dir.join("Cargo.toml")).expect("Cargo.toml");
    assert!(cargo_toml.contains("name = \"demo_service\""));
    assert!(cargo_toml.contains("[workspace]"));
    assert!(!cargo_toml.contains("simplerust"));

    let main_rs_path = out_dir.join("src").join("main.rs");
    let main_rs = std::fs::read_to_string(&main_rs_path).expect("ejected main.rs");
    assert!(main_rs.contains("pub fn main()"));

    let bin_out = TempFile::new("ejected_bin", "out");
    let compile = Command::new("rustc")
        .arg("--edition=2021")
        .arg(&main_rs_path)
        .arg("-o")
        .arg(&bin_out.path)
        .output()
        .expect("run rustc on ejected main.rs");
    assert!(
        compile.status.success(),
        "rustc failed: {}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let run_out = Command::new(&bin_out.path)
        .output()
        .expect("exec ejected binary");
    assert!(run_out.status.success());
    assert!(String::from_utf8_lossy(&run_out.stdout).contains("Hello from SimpleRust!"));
}

#[test]
fn eject_multi_file_project_passes_cargo_check_and_build_offline() {
    let work = TempDir::new("eject_multi").expect("temp work");
    let proj = work.path.join("multi_mod");
    let src_dir = proj.join("src");
    let nested_dir = src_dir.join("nested");
    std::fs::create_dir_all(&nested_dir).expect("mkdir src/nested");

    let fixtures = workspace_root().join("tests/fixtures/modules");
    std::fs::copy(fixtures.join("main.sr"), src_dir.join("main.sr")).expect("copy main.sr");
    std::fs::copy(fixtures.join("math.sr"), src_dir.join("math.sr")).expect("copy math.sr");
    std::fs::copy(fixtures.join("nested/mod.sr"), nested_dir.join("mod.sr"))
        .expect("copy nested/mod.sr");

    std::fs::write(
        proj.join("simplerust.toml"),
        "[package]\nname = \"multi_mod\"\nversion = \"0.3.0\"\nedition = \"2021\"\n\n[dependencies]\n\n[dev-dependencies]\n\n[features]\ndefault = []\n",
    )
    .expect("write simplerust.toml");

    let out_dir = work.path.join("ejected_multi");
    let report = eject_project(&proj, &out_dir, true).expect("eject multi-file");
    assert_eq!(report.transpiled, 3);
    assert!(report.formatted_with_rustfmt);

    let manifest = out_dir.join("Cargo.toml");
    let manifest_txt = std::fs::read_to_string(&manifest).expect("read Cargo.toml");
    assert!(manifest_txt.contains("version = \"0.3.0\""));
    assert!(manifest_txt.contains("[features]"));
    assert!(out_dir.join("src/math.rs").is_file());
    assert!(out_dir.join("src/nested/mod.rs").is_file());

    let check = Command::new("cargo")
        .arg("check")
        .arg("--offline")
        .arg("--manifest-path")
        .arg(&manifest)
        .output()
        .expect("cargo check ejected");
    assert!(
        check.status.success(),
        "cargo check failed: {}",
        String::from_utf8_lossy(&check.stderr)
    );

    let build = Command::new("cargo")
        .arg("build")
        .arg("--offline")
        .arg("--manifest-path")
        .arg(&manifest)
        .output()
        .expect("cargo build ejected");
    assert!(
        build.status.success(),
        "cargo build failed: {}",
        String::from_utf8_lossy(&build.stderr)
    );

    let exe_name = if std::env::consts::EXE_EXTENSION.is_empty() {
        "multi_mod".to_string()
    } else {
        format!("multi_mod.{}", std::env::consts::EXE_EXTENSION)
    };
    let bin = out_dir.join("target/debug").join(exe_name);
    let run = Command::new(&bin).output().expect("run ejected cargo bin");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "42 21\n");
}

#[test]
fn lsp_handles_jsonrpc_errors_incremental_edits_and_utf16_ranges() {
    let mut input = Vec::new();
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    let bad_json = "{not valid json";
    let unknown_req = r#"{"jsonrpc":"2.0","id":9,"method":"textDocument/hover","params":{}}"#;
    let did_open = r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///u.sr","text":"function main():\n  print(\"🚀\")\n"}}}"#;
    let did_change_inc = r#"{"jsonrpc":"2.0","method":"textDocument/didChange","params":{"textDocument":{"uri":"file:///u.sr"},"contentChanges":[{"range":{"start":{"line":1,"character":9},"end":{"line":1,"character":11}},"text":"hi"}]}}"#;
    let fmt = r#"{"jsonrpc":"2.0","id":2,"method":"textDocument/formatting","params":{"textDocument":{"uri":"file:///u.sr"}}}"#;
    let shutdown = r#"{"jsonrpc":"2.0","id":3,"method":"shutdown"}"#;
    let exit = r#"{"jsonrpc":"2.0","method":"exit"}"#;

    for msg in [
        init,
        bad_json,
        unknown_req,
        did_open,
        did_change_inc,
        fmt,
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

    assert_eq!(frames.len(), 7);
    assert!(frames[1].contains("-32700"));
    assert!(frames[2].contains("-32601") && frames[2].contains("\"id\":9"));
    assert!(frames[3].contains("\"diagnostics\":[]"));
    assert!(frames[4].contains("\"diagnostics\":[]"));
    // End of `"function main():\n  print(\"hi\")\n"` is line 2, char 0 (not line 3 past EOF).
    assert!(frames[5].contains("\"end\":{\"line\":2,\"character\":0}"));
    assert!(frames[5].contains("    print(\\\"hi\\\")"));
    assert!(frames[6].contains("\"id\":3"));
}

#[test]
fn cli_binary_validates_flags_format_review_and_eject() {
    let bin = env!("CARGO_BIN_EXE_simplerust");

    let work = TempDir::new("cli_smoke").expect("temp dir");
    let sr_path = work.path.join("sample.sr");
    std::fs::write(&sr_path, "public function main():\n  print(\"hi\")\n").expect("write sr");

    let fmt_fail = Command::new(bin)
        .args(["format", "--check"])
        .arg(&sr_path)
        .output()
        .expect("run format --check");
    assert!(!fmt_fail.status.success());

    let bad_runs = Command::new(bin)
        .args([
            "benchmark",
            workspace_root()
                .join("tests/differential/hello.sr")
                .to_str()
                .expect("utf8"),
            workspace_root()
                .join("tests/differential/hello.rs")
                .to_str()
                .expect("utf8"),
            "--runs",
            "0",
        ])
        .output()
        .expect("run benchmark --runs 0");
    assert!(!bad_runs.status.success());

    let proj = new_project(&work.path, "cli_app").expect("new_project");
    let ejected = work.path.join("ejected_cli");
    let eject_out = Command::new(bin)
        .arg("eject")
        .arg(&proj)
        .arg("-o")
        .arg(&ejected)
        .arg("--no-fmt")
        .output()
        .expect("run cli eject");
    assert!(eject_out.status.success());
    assert!(ejected.join("Cargo.toml").is_file());
    assert!(ejected.join("src/main.rs").is_file());
}

#[test]
fn editor_bundles_and_grammars_are_valid_and_synced() {
    let root = workspace_root();
    let vscode_pkg = std::fs::read_to_string(root.join("tooling/vscode-simplerust/package.json"))
        .expect("vscode package.json");
    let vscode_tm = std::fs::read_to_string(
        root.join("tooling/vscode-simplerust/syntaxes/simplerust.tmLanguage.json"),
    )
    .expect("vscode tmLanguage");
    let jb_tm = std::fs::read_to_string(root.join(
        "tooling/jetbrains-simplerust/simplerust.tmbundle/Syntaxes/SimpleRust.tmLanguage.json",
    ))
    .expect("jetbrains tmLanguage");
    let jb_plist = std::fs::read_to_string(
        root.join("tooling/jetbrains-simplerust/simplerust.tmbundle/info.plist"),
    )
    .expect("jetbrains info.plist");
    let jb_prefs = std::fs::read_to_string(root.join(
        "tooling/jetbrains-simplerust/simplerust.tmbundle/Preferences/Comments.tmPreferences",
    ))
    .expect("jetbrains Comments.tmPreferences");

    assert!(vscode_pkg.contains("\"version\": \"0.3.0\""));
    for tm in [&vscode_tm, &jb_tm] {
        assert!(tm.contains("\"scopeName\": \"source.simplerust\""));
        assert!(tm.contains("variable.language.self.simplerust"));
        assert!(tm.contains("string.quoted.single.simplerust"));
        assert!(tm.contains("BTreeMap"));
    }
    assert!(jb_tm.contains("\"fileTypes\": [\"sr\"]"));
    assert!(jb_plist.contains("<plist") && jb_plist.contains("</plist>"));
    assert!(jb_prefs.contains("TM_COMMENT_START") && jb_prefs.contains("# "));
}
