use std::fs;
use std::path::PathBuf;
use std::process::Command;

use simplerust_cli::{compile_source, TempFile};
use simplerust_reverse::convert_rust_to_simplerust;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn rust_to_simplerust_to_rust_roundtrip_preserves_behavior() {
    let rust_path = workspace_root().join("tests/fixtures/roundtrip_basic.rs");
    let rust_src = fs::read_to_string(&rust_path).expect("read roundtrip_basic.rs");

    let sr_src = convert_rust_to_simplerust(&rust_src).expect("reverse conversion succeeds");
    let compiled = compile_source("roundtrip_basic.sr", &sr_src)
        .unwrap_or_else(|e| panic!("roundtrip SimpleRust failed to compile:\n{sr_src}\n\n{e}"));

    let orig_bin = TempFile::new("rt_orig", "out");
    let round_rs = TempFile::new("rt_gen", "rs");
    let round_bin = TempFile::new("rt_gen", "out");

    fs::write(&round_rs.path, &compiled.rust_code).expect("write generated rust");

    let orig_build = Command::new("rustc")
        .arg("--edition=2021")
        .arg(&rust_path)
        .arg("-o")
        .arg(&orig_bin.path)
        .output()
        .expect("compile orig rust");
    assert!(orig_build.status.success());

    let gen_build = Command::new("rustc")
        .arg("--edition=2021")
        .arg(&round_rs.path)
        .arg("-o")
        .arg(&round_bin.path)
        .output()
        .expect("compile roundtrip rust");
    assert!(
        gen_build.status.success(),
        "roundtrip rustc compile failed:\n{}\n{}",
        compiled.rust_code,
        String::from_utf8_lossy(&gen_build.stderr)
    );

    let orig_run = Command::new(&orig_bin.path).output().expect("run orig");
    let gen_run = Command::new(&round_bin.path).output().expect("run gen");
    assert_eq!(orig_run.status.code(), gen_run.status.code());
    assert_eq!(orig_run.stdout, gen_run.stdout);
}
