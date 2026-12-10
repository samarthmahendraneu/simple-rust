use std::io::{BufReader, Cursor};
use std::path::PathBuf;
use std::process::Command;

use simplerust_cli::lsp::{handle_lsp_io, read_lsp_frame, write_lsp_frame};
use simplerust_cli::{
    benchmark_pair, build_cargo_project, build_file_with_debug_map, convert_file, eject_project,
    format_file, new_project, resolve_sr_breakpoint, review_files, review_git,
    review_git_with_format, roundtrip_check_file, symbolize_text, transpile_file_with_sourcemap,
    TempDir, TempFile,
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
    let unknown_req = r#"{"jsonrpc":"2.0","id":9,"method":"workspace/executeCommand","params":{}}"#;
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

    assert!(vscode_pkg.contains("\"version\": \"0.8.0\""));
    for tm in [&vscode_tm, &jb_tm] {
        assert!(tm.contains("\"scopeName\": \"source.simplerust\""));
        assert!(tm.contains("variable.language.self.simplerust"));
        assert!(tm.contains("string.quoted.single.simplerust"));
        assert!(tm.contains("BTreeMap"));
        assert!(
            tm.contains("where")
                && tm.contains("static")
                && tm.contains("rust")
                && tm.contains("macro")
        );
    }
    assert!(jb_tm.contains("\"fileTypes\": [\"sr\"]"));
    assert!(jb_plist.contains("<plist") && jb_plist.contains("</plist>"));
    assert!(jb_prefs.contains("TM_COMMENT_START") && jb_prefs.contains("# "));
}

#[test]
fn mixed_cargo_workspace_builds_ejects_tests_and_preserves_safety_comments() {
    let work = TempDir::new("ws_mixed_test").expect("temp dir");
    let ws = work.path.join("tier0_ws");
    let sr_core = ws.join("sr_core/src");
    let rs_helper = ws.join("rs_helper/src");
    let sr_app = ws.join("sr_app/src");
    let sr_app_tests = ws.join("sr_app/tests");
    std::fs::create_dir_all(&sr_core).expect("sr_core dir");
    std::fs::create_dir_all(&rs_helper).expect("rs_helper dir");
    std::fs::create_dir_all(&sr_app).expect("sr_app dir");
    std::fs::create_dir_all(&sr_app_tests).expect("sr_app tests dir");

    std::fs::write(
        ws.join("simplerust.toml"),
        "[workspace]\nresolver = \"2\"\nmembers = [\"sr_core\", \"rs_helper\", \"sr_app\"]\n",
    )
    .expect("write root simplerust.toml");

    std::fs::write(
        ws.join("sr_core/simplerust.toml"),
        "[package]\nname = \"sr_core\"\nversion = \"0.4.0\"\nedition = \"2021\"\nlicense = \"MIT\"\n",
    )
    .expect("write sr_core simplerust.toml");
    std::fs::write(
        sr_core.join("lib.sr"),
        "# SAFETY: pure arithmetic helper invariant\npublic function add_base(x: Int32) -> Int32:\n    return x + 100\n",
    )
    .expect("write sr_core lib.sr");

    std::fs::write(
        ws.join("rs_helper/Cargo.toml"),
        "[package]\nname = \"rs_helper\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .expect("write rs_helper Cargo.toml");
    std::fs::write(
        rs_helper.join("lib.rs"),
        "pub fn double(n: i32) -> i32 { n * 2 }\n",
    )
    .expect("write rs_helper lib.rs");

    std::fs::write(
        ws.join("sr_app/simplerust.toml"),
        "[package]\nname = \"sr_app\"\nversion = \"0.4.0\"\nedition = \"2021\"\n\n[dependencies]\nsr_core = { path = \"../sr_core\" }\nrs_helper = { path = \"../rs_helper\" }\n",
    )
    .expect("write sr_app simplerust.toml");
    std::fs::write(
        sr_app.join("main.sr"),
        "import sr_core\nimport rs_helper\n\npublic function main():\n    let a = sr_core.add_base(5)\n    let b = rs_helper.double(a)\n    print(\"ws_out={}\", b)\n",
    )
    .expect("write sr_app main.sr");
    std::fs::write(
        sr_app_tests.join("smoke.sr"),
        "import sr_core\nimport rs_helper\n\n@test\nfunction check_ws_math():\n    let v1 = sr_core.add_base(1)\n    let v2 = rs_helper.double(7)\n    assert(v1 == 101)\n    assert(v2 == 14)\n",
    )
    .expect("write sr_app tests/smoke.sr");

    let built_bin = build_cargo_project(&ws, false).expect("workspace build_cargo_project");
    let run_out = Command::new(&built_bin)
        .output()
        .expect("run built workspace bin");
    assert!(
        run_out.status.success(),
        "workspace bin failed: {}",
        String::from_utf8_lossy(&run_out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&run_out.stdout), "ws_out=210\n");

    let ejected = work.path.join("ejected_ws");
    let report = eject_project(&ws, &ejected, false).expect("eject workspace");
    assert!(report.transpiled >= 3);
    assert!(ejected.join(".simplerust-sourcemap.json").is_file());
    let core_rs = std::fs::read_to_string(ejected.join("sr_core/src/lib.rs")).expect("core lib.rs");
    assert!(
        core_rs.contains("// SAFETY: pure arithmetic helper invariant"),
        "expected preserved SAFETY comment in:\n{core_rs}"
    );
    let core_toml =
        std::fs::read_to_string(ejected.join("sr_core/Cargo.toml")).expect("core Cargo.toml");
    assert!(core_toml.contains("license = \"MIT\""));
    assert!(!core_toml.contains("[workspace]"));

    let test_out = Command::new("cargo")
        .args(["test", "--offline", "--workspace", "--manifest-path"])
        .arg(ejected.join("Cargo.toml"))
        .output()
        .expect("run cargo test on ejected workspace");
    assert!(
        test_out.status.success(),
        "ejected workspace cargo test failed:\n{}",
        String::from_utf8_lossy(&test_out.stderr)
    );
}

#[test]
fn sourcemap_and_symbolize_map_rust_backtraces_to_sr() {
    let work = TempDir::new("symbolize_test").expect("temp dir");
    let sr_path = work.path.join("service.sr");
    let rs_path = work.path.join("service.rs");
    let map_path = work.path.join("service.sourcemap.json");

    std::fs::write(
        &sr_path,
        "public function main():\n    let x = 40\n    let y = x + 2\n    print(\"{}\", y)\n",
    )
    .expect("write service.sr");

    let rs_code = transpile_file_with_sourcemap(&sr_path, Some(&rs_path), Some(&map_path))
        .expect("transpile with sourcemap");
    let map_json = std::fs::read_to_string(&map_path).expect("read sourcemap json");
    assert!(map_json.contains("\"version\":2"));
    assert!(map_json.contains("\"rs_col\":"));

    let print_rs_line = rs_code
        .lines()
        .enumerate()
        .find(|(_, line)| line.contains("println!"))
        .map(|(i, _)| i + 1)
        .expect("find println line");

    let fake_backtrace = format!(
        "thread 'worker' panicked at {}:{}:5:\n   0: service::main\n             at {}:{}:5\n",
        rs_path.display(),
        print_rs_line,
        rs_path.display(),
        print_rs_line
    );
    let symbolized = symbolize_text(&fake_backtrace, &map_json).expect("symbolize");
    assert!(
        symbolized.contains("service.sr:4:"),
        "expected sr line 4 in:\n{symbolized}"
    );
}

#[test]
fn lsp_provides_document_symbols_hover_definition_and_completion() {
    let work = TempDir::new("lsp_semantic").expect("temp dir");
    let helper_sr = work.path.join("helper.sr");
    let main_sr = work.path.join("main.sr");
    std::fs::write(
        &helper_sr,
        "public function compute(n: Int32) -> Int32:\n    return n * 2\n",
    )
    .expect("write helper.sr");
    let main_text = "module helper\n\nstruct Config:\n    port: UInt16\n\nfunction greet(cfg: Config) -> Int32:\n    return 1\n";
    std::fs::write(&main_sr, main_text).expect("write main.sr");

    let main_uri = format!("file://{}", main_sr.display());
    let mut input = Vec::new();
    let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
    let did_open = format!(
        r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{main_uri}","text":"module helper\n\nstruct Config:\n    port: UInt16\n\nfunction greet(cfg: Config) -> Int32:\n    return 1\n"}}}}}}"#
    );
    let doc_sym = format!(
        r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/documentSymbol","params":{{"textDocument":{{"uri":"{main_uri}"}}}}}}"#
    );
    let hover = format!(
        r#"{{"jsonrpc":"2.0","id":3,"method":"textDocument/hover","params":{{"textDocument":{{"uri":"{main_uri}"}},"position":{{"line":5,"character":10}}}}}}"#
    );
    let def_same = format!(
        r#"{{"jsonrpc":"2.0","id":4,"method":"textDocument/definition","params":{{"textDocument":{{"uri":"{main_uri}"}},"position":{{"line":5,"character":21}}}}}}"#
    );
    let def_mod = format!(
        r#"{{"jsonrpc":"2.0","id":5,"method":"textDocument/definition","params":{{"textDocument":{{"uri":"{main_uri}"}},"position":{{"line":0,"character":8}}}}}}"#
    );
    let comp = format!(
        r#"{{"jsonrpc":"2.0","id":6,"method":"textDocument/completion","params":{{"textDocument":{{"uri":"{main_uri}"}},"position":{{"line":5,"character":0}}}}}}"#
    );
    let shutdown = r#"{"jsonrpc":"2.0","id":7,"method":"shutdown"}"#;
    let exit = r#"{"jsonrpc":"2.0","method":"exit"}"#;

    for msg in [
        init, &did_open, &doc_sym, &hover, &def_same, &def_mod, &comp, shutdown, exit,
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

    let joined = frames.join("\n");
    assert!(joined.contains("\"documentSymbolProvider\":true"));
    assert!(joined.contains("\"hoverProvider\":true"));
    assert!(joined.contains("\"definitionProvider\":true"));
    assert!(joined.contains("\"completionProvider\""));
    assert!(joined.contains("\"name\":\"Config\"") && joined.contains("\"name\":\"greet\""));
    assert!(joined.contains("function greet("));
    assert!(joined.contains("\"line\":2"));
    assert!(joined.contains("helper.sr"));
    assert!(joined.contains("\"label\":\"function\"") && joined.contains("\"label\":\"Config\""));
}

#[test]
fn reverse_transpiler_tier0_constructs_and_roundtrip_check_succeed() {
    let work = TempDir::new("reverse_tier0").expect("temp dir");
    let rs_path = work.path.join("sample.rs");
    let rs_src = "\
/* leading service invariants
 * multi-line block comment */
const LIMIT: usize = 8;
static ENABLED: bool = true;

pub struct Wrapper(pub i32);

pub fn check_val<T>(
    value: T,
    opt: Option<i32>,
) -> i32
where
    T: Clone,
{
    let _ = value.clone();
    if let Some(v) = opt {
        return v;
    }
    let Some(fallback) = Some(1) else {
        return 0;
    };
    return fallback;
}
";
    std::fs::write(&rs_path, rs_src).expect("write sample.rs");

    let converted = convert_file(&rs_path, None).expect("convert sample.rs");
    assert!(converted.contains("# leading service invariants"));
    assert!(converted.contains("const LIMIT: USize = 8"));
    assert!(converted.contains("static ENABLED: Bool = true"));
    assert!(converted.contains("public struct Wrapper(public Int32)"));
    assert!(converted.contains("where T: Clone:"));
    assert!(converted.contains("if let Some(v) = opt:"));
    assert!(converted.contains("let Some(fallback) = Some(1) else:"));

    roundtrip_check_file(&rs_path).expect("roundtrip_check_file should pass rustc metadata");
}

#[test]
fn review_git_renders_commit_diff_in_simplerust() {
    let work = TempDir::new("review_git_test").expect("temp dir");
    let repo = work.path.join("repo");
    std::fs::create_dir_all(&repo).expect("create repo");
    let run_git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&repo)
            .args(args)
            .output()
            .expect("invoke git");
        assert!(
            out.status.success(),
            "git {:?} failed: {}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
    };

    run_git(&["init"]);
    run_git(&["config", "user.email", "ci@simplerust.dev"]);
    run_git(&["config", "user.name", "SimpleRust CI"]);

    let rs_file = repo.join("handler.rs");
    std::fs::write(
        &rs_file,
        "pub fn score(x: &i32) -> i32 {\n    return *x + 1;\n}\n",
    )
    .expect("write v1");
    run_git(&["add", "handler.rs"]);
    run_git(&["commit", "-m", "initial"]);

    std::fs::write(
        &rs_file,
        "pub fn score(x: &i32) -> i32 {\n    return *x + 42;\n}\n",
    )
    .expect("write v2");
    run_git(&["add", "handler.rs"]);
    run_git(&["commit", "-m", "update score"]);

    let rendered = review_git(&repo, Some("HEAD~1..HEAD")).expect("review_git");
    assert!(rendered.contains("public function score(x: borrow Int32) -> Int32:"));
    assert!(rendered.contains("-    return *x + 1"));
    assert!(rendered.contains("+    return *x + 42"));

    let md =
        review_git_with_format(&repo, Some("HEAD~1..HEAD"), "markdown").expect("review_git md");
    assert!(md.contains("## SimpleRust PR Review"));
    assert!(md.contains("`handler.rs` → `handler.sr`"));
    assert!(md.contains("```diff"));

    let sarif =
        review_git_with_format(&repo, Some("HEAD~1..HEAD"), "sarif").expect("review_git sarif");
    assert!(sarif.contains("\"version\":\"2.1.0\""));
    assert!(sarif.contains("\"ruleId\":\"SR-REVIEW-001\""));
    assert!(sarif.contains("\"uri\":\"handler.rs\""));
}

#[test]
fn proc_macro_workspace_derive_attr_and_bang_work_offline() {
    let work = TempDir::new("proc_macro_ws").expect("temp dir");
    let ws = work.path.join("pm_ws");
    let pm_src = ws.join("sr_macros/src");
    let app_src = ws.join("sr_app/src");
    std::fs::create_dir_all(&pm_src).expect("pm src");
    std::fs::create_dir_all(&app_src).expect("app src");

    std::fs::write(
        ws.join("simplerust.toml"),
        "[workspace]\nresolver = \"2\"\nmembers = [\"sr_macros\", \"sr_app\"]\n",
    )
    .expect("ws manifest");
    std::fs::write(
        ws.join("sr_macros/Cargo.toml"),
        "[package]\nname = \"sr_macros\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[lib]\nproc-macro = true\n",
    )
    .expect("pm Cargo.toml");
    std::fs::write(
        pm_src.join("lib.rs"),
        "\
extern crate proc_macro;
use proc_macro::TokenStream;

#[proc_macro_derive(HelloMacro)]
pub fn derive_hello(input: TokenStream) -> TokenStream {
    let text = input.to_string();
    let name = text
        .split_whitespace()
        .skip_while(|t| *t != \"struct\")
        .nth(1)
        .expect(\"struct name\")
        .trim_end_matches('{');
    format!(\"impl {name} {{ pub fn hello_macro() -> &'static str {{ \\\"hello_pm\\\" }} }}\")
        .parse()
        .unwrap()
}

#[proc_macro_attribute]
pub fn tag_fn(_attr: TokenStream, item: TokenStream) -> TokenStream {
    item
}

#[proc_macro]
pub fn make_const(_input: TokenStream) -> TokenStream {
    \"99\".parse().unwrap()
}
",
    )
    .expect("pm lib.rs");

    std::fs::write(
        ws.join("sr_app/simplerust.toml"),
        "[package]\nname = \"sr_app\"\nversion = \"0.5.0\"\nedition = \"2021\"\n\n[dependencies]\nsr_macros = { path = \"../sr_macros\" }\n",
    )
    .expect("app manifest");
    std::fs::write(
        app_src.join("main.sr"),
        "\
import sr_macros: HelloMacro, make_const, tag_fn

@derive(HelloMacro)
struct Service:
    id: Int32

@tag_fn
function compute() -> Int32:
    return make_const!(seed) + 1

public function main():
    let s = Service { id: 7 }
    print(\"{} {} {}\", s.id, Service.hello_macro(), compute())
",
    )
    .expect("app main.sr");

    let bin = build_cargo_project(&ws, false).expect("proc-macro workspace build");
    let out = Command::new(&bin).output().expect("run proc-macro bin");
    assert!(
        out.status.success(),
        "proc-macro bin failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "7 hello_pm 100\n");

    let ejected = work.path.join("ejected_pm");
    eject_project(&ws, &ejected, false).expect("eject proc-macro ws");
    let check_out = Command::new("cargo")
        .args(["check", "--offline", "--workspace", "--manifest-path"])
        .arg(ejected.join("Cargo.toml"))
        .output()
        .expect("cargo check ejected proc-macro ws");
    assert!(
        check_out.status.success(),
        "ejected proc-macro check failed:\n{}",
        String::from_utf8_lossy(&check_out.stderr)
    );
}

#[test]
fn cfg_feature_gated_workspace_compiles_default_and_extra_features() {
    let work = TempDir::new("cfg_feature_ws").expect("temp dir");
    let proj = work.path.join("cfg_app");
    let src = proj.join("src");
    std::fs::create_dir_all(&src).expect("src dir");

    std::fs::write(
        proj.join("simplerust.toml"),
        "[package]\nname = \"cfg_app\"\nversion = \"0.6.0\"\nedition = \"2021\"\n\n[features]\ndefault = []\nextra = []\n",
    )
    .expect("simplerust.toml");
    std::fs::write(
        src.join("main.sr"),
        "\
@cfg(feature = \"extra\")
function feature_val() -> Int32:
    return 77

@cfg(not(feature = \"extra\"))
function feature_val() -> Int32:
    return 11

public function main():
    print(\"feat={}\", feature_val())
",
    )
    .expect("main.sr");

    let bin = build_cargo_project(&proj, false).expect("build default feature");
    let out_default = Command::new(&bin).output().expect("run default bin");
    assert_eq!(String::from_utf8_lossy(&out_default.stdout), "feat=11\n");

    let ejected = work.path.join("ejected_cfg");
    eject_project(&proj, &ejected, false).expect("eject cfg_app");
    let run_extra = Command::new("cargo")
        .args(["run", "--offline", "--features", "extra", "--manifest-path"])
        .arg(ejected.join("Cargo.toml"))
        .output()
        .expect("run cargo extra feature");
    assert!(run_extra.status.success());
    assert_eq!(String::from_utf8_lossy(&run_extra.stdout), "feat=77\n");
}

#[test]
fn lsp_v07_signature_help_references_rename_code_action_and_rustc_didsave() {
    let work = TempDir::new("lsp_v07").expect("temp dir");
    let lib_sr = work.path.join("mathlib.sr");
    let main_sr = work.path.join("app.sr");
    let err_sr = work.path.join("bad_types.sr");

    std::fs::write(
        &lib_sr,
        "public function scale(val: Int32, factor: Int32) -> Int32:\n    return val * factor\n",
    )
    .expect("write mathlib");
    let app_src = "module mathlib\n\nfunction compute(x: Int32, y: Int32) -> Int32:\n    return scale(x, y)\n\npublic function main():\n  print(\"{}\", compute(2, 3))\n";
    std::fs::write(&main_sr, app_src).expect("write app");
    let bad_src = "public function main():\n    let n: Int32 = \"not_an_int\"\n";
    std::fs::write(&err_sr, bad_src).expect("write bad_types");

    let app_uri = format!("file://{}", main_sr.display());
    let err_uri = format!("file://{}", err_sr.display());
    let app_json = serde_escape_for_test(app_src);
    let bad_json = serde_escape_for_test(bad_src);

    let mut input = Vec::new();
    let msgs = vec![
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#.to_string(),
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{{"textDocument":{{"uri":"{app_uri}","text":"{app_json}"}}}}}}"#
        ),
        format!(
            r#"{{"jsonrpc":"2.0","id":2,"method":"textDocument/signatureHelp","params":{{"textDocument":{{"uri":"{app_uri}"}},"position":{{"line":6,"character":25}}}}}}"#
        ),
        format!(
            r#"{{"jsonrpc":"2.0","id":3,"method":"textDocument/references","params":{{"textDocument":{{"uri":"{app_uri}"}},"position":{{"line":2,"character":11}}}}}}"#
        ),
        format!(
            r#"{{"jsonrpc":"2.0","id":4,"method":"textDocument/rename","params":{{"textDocument":{{"uri":"{app_uri}"}},"position":{{"line":2,"character":11}},"newName":"eval_score"}}}}"#
        ),
        format!(
            r#"{{"jsonrpc":"2.0","id":5,"method":"textDocument/rename","params":{{"textDocument":{{"uri":"{app_uri}"}},"position":{{"line":2,"character":11}},"newName":"function"}}}}"#
        ),
        format!(
            r#"{{"jsonrpc":"2.0","id":6,"method":"textDocument/codeAction","params":{{"textDocument":{{"uri":"{app_uri}"}}}}}}"#
        ),
        format!(
            r#"{{"jsonrpc":"2.0","method":"textDocument/didSave","params":{{"textDocument":{{"uri":"{err_uri}"}},"text":"{bad_json}"}}}}"#
        ),
        r#"{"jsonrpc":"2.0","id":7,"method":"shutdown"}"#.to_string(),
        r#"{"jsonrpc":"2.0","method":"exit"}"#.to_string(),
    ];

    for m in &msgs {
        write_lsp_frame(&mut input, m).expect("write frame");
    }

    let mut reader = BufReader::new(Cursor::new(input));
    let mut output = Vec::new();
    handle_lsp_io(&mut reader, &mut output).expect("handle lsp");

    let mut out_reader = BufReader::new(Cursor::new(output));
    let mut frames = Vec::new();
    while let Some(frame) = read_lsp_frame(&mut out_reader).expect("read frame") {
        frames.push(frame);
    }

    let joined = frames.join("\n");
    assert!(joined.contains("\"signatureHelpProvider\""));
    assert!(joined.contains("\"referencesProvider\":true"));
    assert!(joined.contains("\"renameProvider\":true"));
    assert!(joined.contains("\"codeActionProvider\":true"));
    // signatureHelp at compute(2, 3) activeParameter 1
    assert!(joined.contains("function compute(x: Int32, y: Int32) -> Int32"));
    assert!(joined.contains("\"activeParameter\":1"));
    // rename ok + keyword rename rejected with -32602
    assert!(joined.contains("\"newText\":\"eval_score\""));
    assert!(joined.contains("-32602"));
    // codeAction quick-fix format
    assert!(joined.contains("Format SimpleRust document"));
    // didSave triggers rustc diagnostic on bad_types.sr
    assert!(joined.contains("simplerust (rustc)"));
}

#[test]
fn debug_build_breakpoint_resolution_and_column_symbolize() {
    let work = TempDir::new("debug_v08").expect("temp dir");
    let sr_path = work.path.join("svc.sr");
    let rs_path = work.path.join("svc.rs");
    let bin_path = work.path.join("svc.out");
    let map_path = work.path.join("svc.sourcemap.json");

    std::fs::write(
        &sr_path,
        "public function main():\n    let a = 15\n    let b = a * 2\n    print(\"dbg={}\", b)\n",
    )
    .expect("write svc.sr");

    build_file_with_debug_map(&sr_path, &bin_path, false, &rs_path, &map_path)
        .expect("build_file_with_debug_map");
    assert!(rs_path.is_file());
    assert!(map_path.is_file());
    assert!(bin_path.is_file());

    let run = Command::new(&bin_path).output().expect("run debug bin");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout), "dbg=30\n");

    let sm_json = std::fs::read_to_string(&map_path).expect("read sourcemap");
    let (bp_rs_file, bp_rs_line) =
        resolve_sr_breakpoint(&sm_json, "svc.sr", 4).expect("resolve breakpoint");
    assert!(bp_rs_file.ends_with("svc.rs"));
    assert!(bp_rs_line >= 5);

    let bin = env!("CARGO_BIN_EXE_simplerust");
    let bp_cli = Command::new(bin)
        .args(["bp"])
        .arg(&map_path)
        .arg("svc.sr:4")
        .output()
        .expect("run simplerust bp");
    assert!(bp_cli.status.success());
    let bp_stdout = String::from_utf8_lossy(&bp_cli.stdout);
    assert!(bp_stdout.contains("breakpoint set --file"));

    // Backward-compatible v1 JSON still symbolizes accurately.
    let v1_json = format!(
        r#"{{"version":1,"rs_file":"{}","sr_file":"svc.sr","mappings":[{{"rs_line":{bp_rs_line},"sr_line":4,"sr_col":5}}]}}"#,
        rs_path.display()
    );
    let log = format!("at {}:{bp_rs_line}:8\n", rs_path.display());
    let sym_v1 = symbolize_text(&log, &v1_json).expect("symbolize v1");
    assert!(sym_v1.contains("svc.sr:4:5"));
    let sym_v2 = symbolize_text(&log, &sm_json).expect("symbolize v2");
    assert!(sym_v2.contains("svc.sr:4:"));
}

fn serde_escape_for_test(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out
}
