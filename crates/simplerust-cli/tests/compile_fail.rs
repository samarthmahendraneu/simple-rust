use std::fs;
use std::path::PathBuf;

use simplerust_cli::{check_file, compile_source, new_project, run_file};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("crates dir")
        .parent()
        .expect("workspace root")
        .to_path_buf()
}

#[test]
fn frontend_compile_fail_fixtures_emit_diagnostics() {
    let dir = workspace_root().join("tests/compile-fail/frontend");
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("read compile-fail/frontend")
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("sr"))
        .collect();
    files.sort();
    assert!(files.len() >= 4);

    for path in files {
        let src = fs::read_to_string(&path).expect("read fixture");
        let name = path.display().to_string();
        let err = compile_source(&name, &src)
            .expect_err(&format!("expected frontend failure for {}", path.display()));
        assert!(
            err.contains("error[E"),
            "expected structured error code for {}, got:\n{err}",
            path.display()
        );
    }
}

#[test]
fn borrowck_compile_fail_fixtures_are_rejected_by_rustc_with_remapped_lines() {
    let dir = workspace_root().join("tests/compile-fail/borrowck");
    let mut files: Vec<PathBuf> = fs::read_dir(&dir)
        .expect("read compile-fail/borrowck")
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("sr"))
        .collect();
    files.sort();
    assert!(files.len() >= 4);

    for path in files {
        let src = fs::read_to_string(&path).expect("read fixture");
        let name = path.display().to_string();
        // Frontend must lower faithfully without hiding ownership errors.
        compile_source(&name, &src).unwrap_or_else(|e| {
            panic!(
                "borrowck fixture {} failed in frontend:\n{e}",
                path.display()
            );
        });

        // rustc must reject the lowered code, and check_file must remap to .sr path.
        let err = check_file(&path).expect_err(&format!(
            "expected rustc borrow-check rejection for {}",
            path.display()
        ));
        assert!(
            err.contains(&name),
            "expected remapped '{}' path in rustc diagnostic, got:\n{err}",
            name
        );
    }
}

#[test]
fn regression_suite_passes() {
    let path = workspace_root().join("tests/regression/shadow_precedence_pass.sr");
    let out = run_file(&path, false, &[]).expect("regression fixture should run");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "true 5\n");
}

#[test]
fn new_project_rejects_path_traversal() {
    let tmp = std::env::temp_dir();
    assert!(new_project(&tmp, "../escape").is_err());
    assert!(new_project(&tmp, "a/b").is_err());
    assert!(new_project(&tmp, "").is_err());
}
