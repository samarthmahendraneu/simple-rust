use std::fs;
use std::path::PathBuf;
use std::process::Command;

use simplerust_cli::{run_file, TempFile};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn differential_programs_match_rustc_exactly() {
    let dir = workspace_root().join("tests/differential");
    let mut sr_files: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("read tests/differential")
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("sr"))
        .collect();
    sr_files.sort();
    assert!(
        sr_files.len() >= 6,
        "expected at least 6 differential pairs, found {}",
        sr_files.len()
    );

    for sr_path in sr_files {
        let rs_path = sr_path.with_extension("rs");
        assert!(
            rs_path.exists(),
            "missing reference Rust file {}",
            rs_path.display()
        );

        let sr_out = run_file(&sr_path, false, &[]).unwrap_or_else(|e| {
            panic!(
                "SimpleRust differential failure for {}:\n{e}",
                sr_path.display()
            );
        });

        let ref_bin = TempFile::new("diff_ref", "out");
        let rustc_compile = Command::new("rustc")
            .arg("--edition=2021")
            .arg(&rs_path)
            .arg("-o")
            .arg(&ref_bin.path)
            .output()
            .expect("invoke rustc on reference");
        assert!(
            rustc_compile.status.success(),
            "reference Rust {} failed to compile:\n{}",
            rs_path.display(),
            String::from_utf8_lossy(&rustc_compile.stderr)
        );

        let rs_out = Command::new(&ref_bin.path)
            .output()
            .expect("run reference binary");

        assert_eq!(
            sr_out.status.code(),
            rs_out.status.code(),
            "exit code mismatch for {}",
            sr_path.display()
        );
        assert_eq!(
            sr_out.stdout,
            rs_out.stdout,
            "stdout mismatch for {}",
            sr_path.display()
        );
        assert_eq!(
            sr_out.stderr,
            rs_out.stderr,
            "stderr mismatch for {}",
            sr_path.display()
        );
    }
}
