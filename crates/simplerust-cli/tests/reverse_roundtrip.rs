use std::fs;
use std::path::PathBuf;
use std::process::Command;

use simplerust_cli::{compile_source, migrate_dir, TempDir, TempFile};
use simplerust_reverse::convert_rust_to_simplerust;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

fn verify_roundtrip(rust_path: &std::path::Path) {
    let rust_src = fs::read_to_string(rust_path).expect("read rust fixture");
    let sr_src = convert_rust_to_simplerust(&rust_src).expect("reverse conversion succeeds");
    let compiled = compile_source("roundtrip.sr", &sr_src)
        .unwrap_or_else(|e| panic!("roundtrip SimpleRust failed:\n{sr_src}\n\n{e}"));

    let orig_bin = TempFile::new("rt_orig", "out");
    let round_rs = TempFile::new("rt_gen", "rs");
    let round_bin = TempFile::new("rt_gen", "out");

    fs::write(&round_rs.path, &compiled.rust_code).expect("write generated rust");

    let orig_build = Command::new("rustc")
        .arg("--edition=2021")
        .arg(rust_path)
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

#[test]
fn rust_to_simplerust_to_rust_roundtrip_preserves_behavior() {
    verify_roundtrip(&workspace_root().join("tests/fixtures/roundtrip_basic.rs"));
    verify_roundtrip(&workspace_root().join("tests/fixtures/roundtrip_structs_match.rs"));
}

#[test]
fn migrate_directory_converts_fixtures() {
    let src_dir = TempDir::new("mig_src").expect("src dir");
    let dst_dir = TempDir::new("mig_dst").expect("dst dir");
    fs::copy(
        workspace_root().join("tests/fixtures/roundtrip_basic.rs"),
        src_dir.path.join("basic.rs"),
    )
    .expect("copy basic");
    fs::copy(
        workspace_root().join("tests/fixtures/roundtrip_structs_match.rs"),
        src_dir.path.join("structs.rs"),
    )
    .expect("copy structs");

    let report = migrate_dir(&src_dir.path, &dst_dir.path).expect("migrate_dir succeeds");
    assert_eq!(report.converted, 2);
    assert!(report.failed.is_empty());
    assert!(dst_dir.path.join("basic.sr").exists());
    assert!(dst_dir.path.join("structs.sr").exists());
}

#[test]
fn corpus_roundtrip_achieves_100_percent_behavioral_parity() {
    let corpus_dir = workspace_root().join("tests/corpus");
    let mut rs_files: Vec<PathBuf> = fs::read_dir(&corpus_dir)
        .expect("read tests/corpus")
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("rs"))
        .collect();
    rs_files.sort();
    assert!(
        rs_files.len() >= 25,
        "expected at least 25 corpus programs, found {}",
        rs_files.len()
    );
    for rs_path in &rs_files {
        verify_roundtrip(rs_path);
    }
}
