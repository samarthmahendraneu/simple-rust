use std::fs;
use std::path::PathBuf;

use simplerust_cli::{build_cargo_project, check_file, new_project, run_file, test_file, TempDir};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn conformance_suite_matches_expected_outputs() {
    let dir = workspace_root().join("tests/conformance");
    let mut entries: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("read tests/conformance")
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("sr"))
        .collect();
    entries.sort();
    assert!(
        entries.len() >= 8,
        "expected at least 8 conformance fixtures, found {}",
        entries.len()
    );

    for sr_path in entries {
        let expected_path = sr_path.with_extension("expected");
        let expected = fs::read_to_string(&expected_path).unwrap_or_else(|e| {
            panic!("missing expected file {}: {e}", expected_path.display());
        });

        let output = run_file(&sr_path, false, &[]).unwrap_or_else(|e| {
            panic!(
                "conformance test {} failed to build/run:\n{e}",
                sr_path.display()
            );
        });
        assert!(
            output.status.success(),
            "conformance test {} exited non-zero: {}",
            sr_path.display(),
            String::from_utf8_lossy(&output.stderr)
        );
        let actual = String::from_utf8_lossy(&output.stdout);
        assert_eq!(
            actual,
            expected,
            "stdout mismatch for {}",
            sr_path.display()
        );
    }
}

#[test]
fn all_examples_compile_and_run_cleanly() {
    let dir = workspace_root().join("examples");
    let mut examples: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("read examples dir")
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("sr"))
        .collect();
    examples.sort();
    assert!(!examples.is_empty());

    for sr_path in examples {
        let output = run_file(&sr_path, false, &[]).unwrap_or_else(|e| {
            panic!("example {} failed:\n{e}", sr_path.display());
        });
        assert!(
            output.status.success(),
            "example {} exited with failure: {}",
            sr_path.display(),
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn multi_file_modules_compile_check_and_run() {
    let main_sr = workspace_root().join("tests/fixtures/modules/main.sr");
    check_file(&main_sr).expect("multi-file check_file should pass");
    let output = run_file(&main_sr, false, &[]).expect("multi-file run_file should pass");
    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "42 21\n");
}

#[test]
fn test_runner_async_check_and_cargo_bridge_work() {
    let unit_sr = workspace_root().join("tests/fixtures/unit_tests.sr");
    let test_out = test_file(&unit_sr).expect("test_file should pass");
    assert!(
        test_out.status.success(),
        "unit_tests.sr failed:\n{}",
        String::from_utf8_lossy(&test_out.stderr)
    );
    let stdout = String::from_utf8_lossy(&test_out.stdout);
    assert!(stdout.contains("test_addition ... ok"), "got:\n{stdout}");

    let async_sr = workspace_root().join("tests/fixtures/async_check.sr");
    check_file(&async_sr).expect("async_check.sr should type-check via rustc");

    let tmp = TempDir::new("cargo_bridge").expect("temp dir");
    let proj = new_project(&tmp.path, "demo_cargo").expect("new_project");
    let bin = build_cargo_project(&proj, false).expect("build_cargo_project should succeed");
    assert!(bin.exists(), "expected built binary at {}", bin.display());
    let run_out = std::process::Command::new(&bin)
        .output()
        .expect("run cargo-built binary");
    assert!(run_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&run_out.stdout),
        "Hello from SimpleRust!\n"
    );
}
