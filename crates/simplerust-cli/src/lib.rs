pub mod lsp;

use std::collections::HashSet;
use std::fs::{self, DirBuilder};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use simplerust_ast::{ItemKind, Program};
use simplerust_codegen::{generate, CodegenOutput, SourceMap};
use simplerust_diagnostics::SourceFile;
use simplerust_format::format_source;
use simplerust_lexer::lex;
use simplerust_parser::parse;
use simplerust_reverse::{
    convert_rust_to_simplerust, migrate_directory, review_rust_diff, MigrationReport,
};

static TEMP_COUNTER: AtomicUsize = AtomicUsize::new(0);

/// RAII guard for unique temporary files stored inside an exclusively-created temp directory.
pub struct TempFile {
    _dir: Option<TempDir>,
    pub path: PathBuf,
}

impl TempFile {
    pub fn new(prefix: &str, ext: &str) -> Self {
        if let Ok(dir) = TempDir::new(prefix) {
            let path = dir.path.join(format!("{prefix}.{ext}"));
            return Self {
                _dir: Some(dir),
                path,
            };
        }
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let filename = format!("simplerust_{prefix}_{pid}_{id}.{ext}");
        Self {
            _dir: None,
            path: std::env::temp_dir().join(filename),
        }
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        if self._dir.is_none() {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// RAII guard for unique exclusively-created temporary directories in `std::env::temp_dir()`.
pub struct TempDir {
    pub path: PathBuf,
}

impl TempDir {
    pub fn new(prefix: &str) -> Result<Self, String> {
        let base = std::env::temp_dir();
        let pid = std::process::id();
        for _ in 0..64 {
            let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = base.join(format!("simplerust_{prefix}_{pid}_{id}"));
            let mut builder = DirBuilder::new();
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            match builder.create(&dir) {
                Ok(()) => return Ok(Self { path: dir }),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(e) => {
                    return Err(format!(
                        "failed to create temp directory '{}': {e}",
                        dir.display()
                    ))
                }
            }
        }
        Err("failed to allocate unique temp directory after retries".to_string())
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Parses and lowers SimpleRust source code, returning both AST and CodegenOutput.
pub fn compile_source_with_ast(
    name: &str,
    source: &str,
) -> Result<(Program, CodegenOutput), String> {
    let source_file = SourceFile::new(name, source);
    let tokens = lex(source).map_err(|diags| {
        diags
            .into_iter()
            .map(|d| d.render(&source_file))
            .collect::<Vec<_>>()
            .join("\n\n")
    })?;
    let program = parse(&tokens).map_err(|diags| {
        diags
            .into_iter()
            .map(|d| d.render(&source_file))
            .collect::<Vec<_>>()
            .join("\n\n")
    })?;
    let codegen = generate(&program);
    Ok((program, codegen))
}

/// Compiles SimpleRust source code into Rust code + a line-level SourceMap.
pub fn compile_source(name: &str, source: &str) -> Result<CodegenOutput, String> {
    compile_source_with_ast(name, source).map(|(_, out)| out)
}

struct TranspiledFile {
    rs_path: PathBuf,
    sr_name: String,
    sr_file: SourceFile,
    source_map: SourceMap,
}

fn transpile_module_tree(
    sr_path: &Path,
    rs_out: &Path,
    is_root_or_mod_rs: bool,
    visited: &mut HashSet<PathBuf>,
    mappings: &mut Vec<TranspiledFile>,
) -> Result<(), String> {
    let canonical = fs::canonicalize(sr_path).unwrap_or_else(|_| sr_path.to_path_buf());
    if !visited.insert(canonical) {
        return Err(format!(
            "circular module dependency detected at '{}'",
            sr_path.display()
        ));
    }
    let source = fs::read_to_string(sr_path)
        .map_err(|e| format!("failed to read '{}': {e}", sr_path.display()))?;
    let sr_name = sr_path.display().to_string();
    let sr_file = SourceFile::new(&sr_name, &source);
    let (program, compiled) = compile_source_with_ast(&sr_name, &source)?;

    if let Some(parent) = rs_out.parent() {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "failed to create output directory '{}': {e}",
                parent.display()
            )
        })?;
    }
    fs::write(rs_out, &compiled.rust_code)
        .map_err(|e| format!("failed to write '{}': {e}", rs_out.display()))?;
    mappings.push(TranspiledFile {
        rs_path: rs_out.to_path_buf(),
        sr_name,
        sr_file,
        source_map: compiled.source_map,
    });

    let sr_parent = sr_path.parent().unwrap_or_else(|| Path::new("."));
    let rs_parent = rs_out.parent().unwrap_or_else(|| Path::new("."));
    let stem_dir = sr_path
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| sr_parent.join(s));
    let rs_sub_dir = rs_out
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| rs_parent.join(s));

    for item in &program.items {
        if let ItemKind::Module(m) = &item.kind {
            let candidates = if is_root_or_mod_rs {
                vec![
                    (
                        sr_parent.join(format!("{}.sr", m.name)),
                        rs_parent.join(format!("{}.rs", m.name)),
                    ),
                    (
                        sr_parent.join(&m.name).join("mod.sr"),
                        rs_parent.join(&m.name).join("mod.rs"),
                    ),
                ]
            } else if let (Some(sd), Some(rd)) = (&stem_dir, &rs_sub_dir) {
                vec![
                    (
                        sd.join(format!("{}.sr", m.name)),
                        rd.join(format!("{}.rs", m.name)),
                    ),
                    (
                        sd.join(&m.name).join("mod.sr"),
                        rd.join(&m.name).join("mod.rs"),
                    ),
                ]
            } else {
                Vec::new()
            };

            if let Some((child_sr, child_rs)) = candidates.into_iter().find(|(p, _)| p.exists()) {
                let child_is_mod = child_sr.file_stem().and_then(|s| s.to_str()) == Some("mod");
                transpile_module_tree(&child_sr, &child_rs, child_is_mod, visited, mappings)?;
            } else {
                let expected_base = if is_root_or_mod_rs {
                    sr_parent.join(&m.name)
                } else {
                    stem_dir.as_deref().unwrap_or(sr_parent).join(&m.name)
                };
                return Err(format!(
                    "module '{}' declared in '{}' not found (expected '{}.sr' or '{}/mod.sr')",
                    m.name,
                    sr_path.display(),
                    expected_base.display(),
                    expected_base.display()
                ));
            }
        }
    }
    Ok(())
}

fn remap_multi_file_diagnostics(stderr: &str, mappings: &[TranspiledFile]) -> String {
    let mut current = stderr.to_string();
    for m in mappings {
        current =
            remap_rustc_diagnostics(&current, &m.rs_path, &m.sr_name, &m.sr_file, &m.source_map);
    }
    current
}

/// Transpiles a `.sr` file to Rust source, optionally writing to `out_path`.
pub fn transpile_file(input: &Path, out_path: Option<&Path>) -> Result<String, String> {
    let source = fs::read_to_string(input)
        .map_err(|e| format!("failed to read '{}': {e}", input.display()))?;
    let name = input.display().to_string();
    let compiled = compile_source(&name, &source)?;
    if let Some(out) = out_path {
        fs::write(out, &compiled.rust_code)
            .map_err(|e| format!("failed to write '{}': {e}", out.display()))?;
    }
    Ok(compiled.rust_code)
}

/// Remaps `rustc` stderr lines referencing `temp_rs` back to the originating `.sr` line.
pub fn remap_rustc_diagnostics(
    stderr: &str,
    temp_rs: &Path,
    sr_name: &str,
    sr_file: &SourceFile,
    source_map: &SourceMap,
) -> String {
    let full_str = temp_rs.to_string_lossy().into_owned();
    let mut needles = vec![full_str.clone()];
    // Also match Cargo manifest-relative paths like `src/main.rs` or `src/math.rs`.
    if let Some(pos) = full_str.find("/src/").or_else(|| full_str.find("\\src\\")) {
        needles.push(full_str[pos + 1..].to_string());
    }
    let mut remapped = Vec::new();

    for line in stderr.lines() {
        let mut matched = false;
        for needle in &needles {
            if let Some(idx) = find_path_with_boundary(line, needle) {
                let after = &line[idx + needle.len()..];
                if let Some(rest) = after.strip_prefix(':') {
                    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if let Ok(rust_line) = digits.parse::<usize>() {
                        if let Some(span) = source_map.lookup_rust_line(rust_line) {
                            let lc = sr_file.line_col(span.start);
                            let tail = &rest[digits.len()..];
                            let replaced = format!("{}{sr_name}:{}{tail}", &line[..idx], lc.line);
                            remapped.push(replaced);
                            matched = true;
                            break;
                        }
                    }
                }
            }
        }
        if !matched {
            remapped.push(line.to_string());
        }
    }

    remapped.join("\n")
}

fn find_path_with_boundary(line: &str, needle: &str) -> Option<usize> {
    let mut offset = 0usize;
    while let Some(rel) = line[offset..].find(needle) {
        let idx = offset + rel;
        let boundary_ok = idx == 0
            || line[..idx]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_whitespace());
        if boundary_ok {
            return Some(idx);
        }
        offset = idx + needle.len();
    }
    None
}

/// Runs `rustc --emit=metadata` on the lowered Rust output and remaps any errors.
pub fn check_file(input: &Path) -> Result<(), String> {
    let source = fs::read_to_string(input)
        .map_err(|e| format!("failed to read '{}': {e}", input.display()))?;
    let sr_name = input.display().to_string();
    let (program, _) = compile_source_with_ast(&sr_name, &source)?;
    let has_modules = program
        .items
        .iter()
        .any(|it| matches!(it.kind, ItemKind::Module(_)));

    if has_modules {
        let temp_dir = TempDir::new("check_mod")?;
        let root_rs = temp_dir.path.join("main.rs");
        let temp_meta = TempFile::new("meta", "rmeta");
        let mut visited = HashSet::new();
        let mut mappings = Vec::new();
        transpile_module_tree(input, &root_rs, true, &mut visited, &mut mappings)?;

        let output = Command::new("rustc")
            .arg("--edition=2021")
            .arg("--emit=metadata")
            .arg(&root_rs)
            .arg("-o")
            .arg(&temp_meta.path)
            .output()
            .map_err(|e| format!("failed to invoke rustc: {e}"))?;

        if output.status.success() {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(remap_multi_file_diagnostics(&stderr, &mappings));
    }

    let sr_file = SourceFile::new(&sr_name, &source);
    let compiled = compile_source(&sr_name, &source)?;

    let temp_rs = TempFile::new("check", "rs");
    let temp_meta = TempFile::new("meta", "rmeta");
    fs::write(&temp_rs.path, &compiled.rust_code)
        .map_err(|e| format!("failed to write temp Rust file: {e}"))?;

    let output = Command::new("rustc")
        .arg("--edition=2021")
        .arg("--emit=metadata")
        .arg(&temp_rs.path)
        .arg("-o")
        .arg(&temp_meta.path)
        .output()
        .map_err(|e| format!("failed to invoke rustc: {e}"))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(remap_rustc_diagnostics(
            &stderr,
            &temp_rs.path,
            &sr_name,
            &sr_file,
            &compiled.source_map,
        ))
    }
}

/// Compiles a `.sr` file to a native executable using `rustc`.
pub fn build_file(input: &Path, out_bin: &Path, release: bool) -> Result<(), String> {
    let source = fs::read_to_string(input)
        .map_err(|e| format!("failed to read '{}': {e}", input.display()))?;
    let sr_name = input.display().to_string();
    let (program, _) = compile_source_with_ast(&sr_name, &source)?;
    let has_modules = program
        .items
        .iter()
        .any(|it| matches!(it.kind, ItemKind::Module(_)));

    if has_modules {
        let temp_dir = TempDir::new("build_mod")?;
        let root_rs = temp_dir.path.join("main.rs");
        let mut visited = HashSet::new();
        let mut mappings = Vec::new();
        transpile_module_tree(input, &root_rs, true, &mut visited, &mut mappings)?;

        let mut cmd = Command::new("rustc");
        cmd.arg("--edition=2021");
        if release {
            cmd.arg("-O");
        }
        cmd.arg(&root_rs).arg("-o").arg(out_bin);

        let output = cmd
            .output()
            .map_err(|e| format!("failed to invoke rustc: {e}"))?;
        if output.status.success() {
            return Ok(());
        }
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(remap_multi_file_diagnostics(&stderr, &mappings));
    }

    let sr_file = SourceFile::new(&sr_name, &source);
    let compiled = compile_source(&sr_name, &source)?;

    let temp_rs = TempFile::new("build", "rs");
    fs::write(&temp_rs.path, &compiled.rust_code)
        .map_err(|e| format!("failed to write temp Rust file: {e}"))?;

    let mut cmd = Command::new("rustc");
    cmd.arg("--edition=2021");
    if release {
        cmd.arg("-O");
    }
    cmd.arg(&temp_rs.path).arg("-o").arg(out_bin);

    let output = cmd
        .output()
        .map_err(|e| format!("failed to invoke rustc: {e}"))?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(remap_rustc_diagnostics(
            &stderr,
            &temp_rs.path,
            &sr_name,
            &sr_file,
            &compiled.source_map,
        ))
    }
}

/// Compiles and executes a `.sr` file, returning its process output.
pub fn run_file(input: &Path, release: bool, args: &[String]) -> Result<Output, String> {
    let temp_bin = TempFile::new("run", "out");
    build_file(input, &temp_bin.path, release)?;
    Command::new(&temp_bin.path)
        .args(args)
        .output()
        .map_err(|e| format!("failed to execute compiled binary: {e}"))
}

/// Compiles and executes `@test` functions in a `.sr` file using `rustc --test`.
pub fn test_file(input: &Path) -> Result<Output, String> {
    let source = fs::read_to_string(input)
        .map_err(|e| format!("failed to read '{}': {e}", input.display()))?;
    let sr_name = input.display().to_string();
    let (program, _) = compile_source_with_ast(&sr_name, &source)?;
    let has_modules = program
        .items
        .iter()
        .any(|it| matches!(it.kind, ItemKind::Module(_)));

    let temp_bin = TempFile::new("test_bin", "out");
    if has_modules {
        let temp_dir = TempDir::new("test_mod")?;
        let root_rs = temp_dir.path.join("main.rs");
        let mut visited = HashSet::new();
        let mut mappings = Vec::new();
        transpile_module_tree(input, &root_rs, true, &mut visited, &mut mappings)?;

        let compile = Command::new("rustc")
            .arg("--edition=2021")
            .arg("--test")
            .arg(&root_rs)
            .arg("-o")
            .arg(&temp_bin.path)
            .output()
            .map_err(|e| format!("failed to invoke rustc --test: {e}"))?;
        if !compile.status.success() {
            let stderr = String::from_utf8_lossy(&compile.stderr);
            return Err(remap_multi_file_diagnostics(&stderr, &mappings));
        }
    } else {
        let sr_file = SourceFile::new(&sr_name, &source);
        let compiled = compile_source(&sr_name, &source)?;
        let temp_rs = TempFile::new("test_src", "rs");
        fs::write(&temp_rs.path, &compiled.rust_code)
            .map_err(|e| format!("failed to write temp Rust test file: {e}"))?;

        let compile = Command::new("rustc")
            .arg("--edition=2021")
            .arg("--test")
            .arg(&temp_rs.path)
            .arg("-o")
            .arg(&temp_bin.path)
            .output()
            .map_err(|e| format!("failed to invoke rustc --test: {e}"))?;
        if !compile.status.success() {
            let stderr = String::from_utf8_lossy(&compile.stderr);
            return Err(remap_rustc_diagnostics(
                &stderr,
                &temp_rs.path,
                &sr_name,
                &sr_file,
                &compiled.source_map,
            ));
        }
    }

    Command::new(&temp_bin.path)
        .output()
        .map_err(|e| format!("failed to execute test binary: {e}"))
}

/// Generates a Cargo package inside `<project_dir>/.simplerust` from `simplerust.toml`
/// and `src/{lib,main}.sr` and builds it via `cargo build --offline`.
pub fn build_cargo_project(project_dir: &Path, release: bool) -> Result<PathBuf, String> {
    let manifest_path = project_dir.join("simplerust.toml");
    let manifest_src = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("failed to read '{}': {e}", manifest_path.display()))?;
    let main_sr = project_dir.join("src").join("main.sr");
    let lib_sr = project_dir.join("src").join("lib.sr");
    if !main_sr.exists() && !lib_sr.exists() {
        return Err(format!(
            "missing entry file '{}' or '{}'",
            main_sr.display(),
            lib_sr.display()
        ));
    }

    let pkg_name =
        parse_package_field(&manifest_src, "name").unwrap_or_else(|| "simplerust_app".to_string());
    let pkg_version =
        parse_package_field(&manifest_src, "version").unwrap_or_else(|| "0.1.0".to_string());
    let pkg_edition =
        parse_package_field(&manifest_src, "edition").unwrap_or_else(|| "2021".to_string());
    validate_cargo_package_meta(&pkg_name, &pkg_version, &pkg_edition)?;

    let extra_sections = extract_toml_tables(
        &manifest_src,
        &[
            "lib",
            "[bin]",
            "dependencies",
            "dev-dependencies",
            "build-dependencies",
            "features",
            "profile",
            "target",
        ],
    );

    let cargo_root = project_dir.join(".simplerust");
    let src_dir = cargo_root.join("src");
    if src_dir.exists() {
        let _ = fs::remove_dir_all(&src_dir);
    }
    fs::create_dir_all(&src_dir)
        .map_err(|e| format!("failed to create '{}': {e}", src_dir.display()))?;

    let mut cargo_toml = format!(
        "[package]\nname = \"{pkg_name}\"\nversion = \"{pkg_version}\"\nedition = \"{pkg_edition}\"\n\n[workspace]\n"
    );
    if !extra_sections.is_empty() {
        cargo_toml.push('\n');
        cargo_toml.push_str(&extra_sections);
        if !cargo_toml.ends_with('\n') {
            cargo_toml.push('\n');
        }
    }
    fs::write(cargo_root.join("Cargo.toml"), cargo_toml)
        .map_err(|e| format!("failed to write Cargo.toml: {e}"))?;

    let mut visited = HashSet::new();
    let mut mappings = Vec::new();
    if lib_sr.exists() {
        transpile_module_tree(
            &lib_sr,
            &src_dir.join("lib.rs"),
            true,
            &mut visited,
            &mut mappings,
        )?;
    }
    if main_sr.exists() {
        transpile_module_tree(
            &main_sr,
            &src_dir.join("main.rs"),
            true,
            &mut visited,
            &mut mappings,
        )?;
    }

    let mut cmd = Command::new("cargo");
    cmd.arg("build")
        .arg("--offline")
        .arg("--manifest-path")
        .arg(cargo_root.join("Cargo.toml"));
    if release {
        cmd.arg("--release");
    }
    let output = cmd
        .output()
        .map_err(|e| format!("failed to invoke cargo build: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(remap_multi_file_diagnostics(&stderr, &mappings));
    }

    let profile = if release { "release" } else { "debug" };
    let exe_name = if std::env::consts::EXE_EXTENSION.is_empty() {
        pkg_name
    } else {
        format!("{pkg_name}.{}", std::env::consts::EXE_EXTENSION)
    };
    Ok(cargo_root.join("target").join(profile).join(exe_name))
}

fn validate_cargo_name(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return Err("invalid package name: cannot be empty".to_string());
    };
    if !first.is_ascii_alphabetic()
        || !chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(
            "invalid project/package name: start with an ASCII letter and use only ASCII letters, digits, '-' or '_'"
                .to_string(),
        );
    }
    Ok(())
}

fn validate_cargo_package_meta(name: &str, version: &str, edition: &str) -> Result<(), String> {
    validate_cargo_name(name)?;
    if version.is_empty()
        || !version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
    {
        return Err(format!("invalid Cargo package version '{version}'"));
    }
    if !matches!(edition, "2015" | "2018" | "2021" | "2024") {
        return Err(format!(
            "unsupported Rust edition '{edition}' (expected 2015, 2018, 2021, or 2024)"
        ));
    }
    Ok(())
}

fn strip_toml_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut in_dq = false;
    let mut in_sq = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_dq {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == b'"' {
                in_dq = false;
            }
        } else if in_sq {
            if b == b'\'' {
                in_sq = false;
            }
        } else {
            match b {
                b'"' => in_dq = true,
                b'\'' => in_sq = true,
                b'#' => return &line[..i],
                _ => {}
            }
        }
        i += 1;
    }
    line
}

fn parse_toml_string_literal(raw: &str) -> Option<String> {
    let trimmed = strip_toml_comment(raw).trim();
    if let Some(inner) = trimmed.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        if inner.contains('"') || inner.contains('\\') || inner.bytes().any(|b| b < 0x20) {
            return None;
        }
        return Some(inner.to_string());
    }
    if let Some(inner) = trimmed
        .strip_prefix('\'')
        .and_then(|s| s.strip_suffix('\''))
    {
        if inner.contains('"') || inner.contains('\\') || inner.bytes().any(|b| b < 0x20) {
            return None;
        }
        return Some(inner.to_string());
    }
    None
}

fn parse_package_field(src: &str, key: &str) -> Option<String> {
    let mut current_section = "";
    for raw_line in src.split('\n') {
        let trimmed = strip_toml_comment(raw_line.trim_end_matches('\r')).trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(hdr) = parse_toml_table_header(trimmed) {
            current_section = hdr;
            continue;
        }
        if current_section == "package" {
            if let Some((lhs, rhs)) = trimmed.split_once('=') {
                if lhs.trim() == key {
                    if let Some(val) = parse_toml_string_literal(rhs) {
                        if !val.is_empty() {
                            return Some(val);
                        }
                    }
                }
            }
        }
    }
    None
}

fn parse_toml_table_header(trimmed: &str) -> Option<&str> {
    if let Some(inner) = trimmed
        .strip_prefix("[[")
        .and_then(|s| s.strip_suffix("]]"))
    {
        let name = inner.trim();
        if !name.is_empty() {
            return Some(name);
        }
    }
    if let Some(inner) = trimmed.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        let name = inner.trim();
        if !name.is_empty() && !name.contains('[') {
            return Some(name);
        }
    }
    None
}

fn extract_toml_tables(src: &str, allowed_prefixes: &[&str]) -> String {
    let mut collecting = false;
    let mut bracket_depth = 0usize;
    let mut lines = Vec::new();
    for raw_line in src.split('\n') {
        let line = raw_line.trim_end_matches('\r');
        let uncommented = strip_toml_comment(line).trim();
        if bracket_depth == 0 {
            if let Some(hdr) = parse_toml_table_header(uncommented) {
                let is_array_table = uncommented.starts_with("[[");
                collecting = allowed_prefixes.iter().any(|pat| {
                    if is_array_table && pat.starts_with('[') && pat.ends_with(']') {
                        let bare = &pat[1..pat.len() - 1];
                        hdr == bare
                    } else {
                        hdr == *pat || hdr.starts_with(&format!("{pat}."))
                    }
                });
                if collecting {
                    lines.push(uncommented.to_string());
                }
                continue;
            }
        }
        if collecting {
            bracket_depth = update_toml_bracket_depth(bracket_depth, uncommented);
            lines.push(line.to_string());
        }
    }
    lines.join("\n")
}

fn update_toml_bracket_depth(mut depth: usize, s: &str) -> usize {
    let mut in_dq = false;
    let mut in_sq = false;
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if in_dq {
            if ch == '\\' {
                chars.next();
            } else if ch == '"' {
                in_dq = false;
            }
            continue;
        }
        if in_sq {
            if ch == '\'' {
                in_sq = false;
            }
            continue;
        }
        match ch {
            '"' => in_dq = true,
            '\'' => in_sq = true,
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

/// Creates a new SimpleRust project directory with safe path-traversal validation.
pub fn new_project(parent: &Path, name: &str) -> Result<PathBuf, String> {
    validate_cargo_name(name)?;

    let root = parent.join(name);
    if root.exists() {
        return Err(format!("directory '{}' already exists", root.display()));
    }
    let src_dir = root.join("src");
    fs::create_dir_all(&src_dir).map_err(|e| format!("failed to create project directory: {e}"))?;

    let main_sr = "\
## Entry point for your SimpleRust application.
public function main():
    print(\"Hello from SimpleRust!\")
";
    let manifest =
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n");
    let gitignore = "/target\n/.simplerust\n*.out\n*.exe\n.DS_Store\n**/*.rs.bk\n";

    fs::write(src_dir.join("main.sr"), main_sr)
        .map_err(|e| format!("failed to write src/main.sr: {e}"))?;
    fs::write(root.join("simplerust.toml"), manifest)
        .map_err(|e| format!("failed to write simplerust.toml: {e}"))?;
    fs::write(root.join(".gitignore"), gitignore)
        .map_err(|e| format!("failed to write .gitignore: {e}"))?;

    Ok(root)
}

/// Converts a `.rs` file into SimpleRust using the experimental reverse transpiler.
pub fn convert_file(input: &Path, out_path: Option<&Path>) -> Result<String, String> {
    let rust_src = fs::read_to_string(input)
        .map_err(|e| format!("failed to read '{}': {e}", input.display()))?;
    let sr = convert_rust_to_simplerust(&rust_src)?;
    if let Some(out) = out_path {
        fs::write(out, &sr).map_err(|e| format!("failed to write '{}': {e}", out.display()))?;
    }
    Ok(sr)
}

/// Recursively migrates a Rust directory into SimpleRust `.sr` files.
pub fn migrate_dir(src_dir: &Path, dst_dir: &Path) -> Result<MigrationReport, String> {
    migrate_directory(src_dir, dst_dir)
}

/// Renders either a single `.rs` file in SimpleRust or a unified `.sr` diff between two `.rs` revisions.
pub fn review_files(first: &Path, second: Option<&Path>) -> Result<String, String> {
    match second {
        Some(new_path) => review_rust_diff(first, new_path),
        None => convert_file(first, None),
    }
}

/// Result of exporting a SimpleRust project into a standalone Cargo/Rust crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EjectReport {
    pub transpiled: usize,
    pub files: Vec<PathBuf>,
    pub formatted_with_rustfmt: bool,
}

/// Ejects a SimpleRust project into a zero-lock-in, standalone Rust/Cargo crate.
pub fn eject_project(
    src_dir: &Path,
    dst_dir: &Path,
    run_rustfmt: bool,
) -> Result<EjectReport, String> {
    if !src_dir.is_dir() {
        return Err(format!("'{}' is not a directory", src_dir.display()));
    }
    let canonical_src = fs::canonicalize(src_dir)
        .map_err(|e| format!("failed to resolve '{}': {e}", src_dir.display()))?;
    fs::create_dir_all(dst_dir)
        .map_err(|e| format!("failed to create '{}': {e}", dst_dir.display()))?;
    let canonical_dst = fs::canonicalize(dst_dir).ok();
    if canonical_dst.as_deref() == Some(canonical_src.as_path()) {
        return Err("destination directory cannot be the same as source directory".to_string());
    }

    let fallback_name = sanitize_crate_name(
        src_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("simplerust_ejected"),
    );

    let manifest_path = src_dir.join("simplerust.toml");
    let (pkg_name, pkg_version, pkg_edition, extra_sections) = if manifest_path.is_file() {
        let manifest_src = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("failed to read '{}': {e}", manifest_path.display()))?;
        let name =
            parse_package_field(&manifest_src, "name").unwrap_or_else(|| fallback_name.clone());
        let version =
            parse_package_field(&manifest_src, "version").unwrap_or_else(|| "0.1.0".to_string());
        let edition =
            parse_package_field(&manifest_src, "edition").unwrap_or_else(|| "2021".to_string());
        validate_cargo_package_meta(&name, &version, &edition)?;
        let extra = extract_toml_tables(
            &manifest_src,
            &[
                "lib",
                "[bin]",
                "dependencies",
                "dev-dependencies",
                "build-dependencies",
                "features",
                "profile",
                "target",
            ],
        );
        (name, version, edition, extra)
    } else {
        (
            fallback_name,
            "0.1.0".to_string(),
            "2021".to_string(),
            String::new(),
        )
    };

    let mut report = EjectReport {
        transpiled: 0,
        files: Vec::new(),
        formatted_with_rustfmt: false,
    };
    let mut visited_dirs = HashSet::new();
    eject_walk(
        src_dir,
        src_dir,
        dst_dir,
        canonical_dst.as_deref(),
        &mut visited_dirs,
        &mut report,
    )?;

    // Build standalone Cargo.toml (including [workspace] so enclosing workspaces never reject it).
    let mut cargo_toml = format!(
        "[package]\nname = \"{pkg_name}\"\nversion = \"{pkg_version}\"\nedition = \"{pkg_edition}\"\n\n[workspace]\n"
    );
    if !dst_dir.join("src").join("main.rs").exists() && dst_dir.join("main.rs").exists() {
        cargo_toml.push_str(&format!(
            "\n[[bin]]\nname = \"{pkg_name}\"\npath = \"main.rs\"\n"
        ));
    }
    if !dst_dir.join("src").join("lib.rs").exists() && dst_dir.join("lib.rs").exists() {
        cargo_toml.push_str("\n[lib]\npath = \"lib.rs\"\n");
    }
    if !extra_sections.is_empty() {
        cargo_toml.push('\n');
        cargo_toml.push_str(&extra_sections);
        if !cargo_toml.ends_with('\n') {
            cargo_toml.push('\n');
        }
    }
    fs::write(dst_dir.join("Cargo.toml"), cargo_toml)
        .map_err(|e| format!("failed to write Cargo.toml: {e}"))?;

    let gitignore_dst = dst_dir.join(".gitignore");
    if !gitignore_dst.exists() {
        fs::write(&gitignore_dst, "/target\n**/*.rs.bk\n")
            .map_err(|e| format!("failed to write .gitignore: {e}"))?;
    }

    if run_rustfmt && !report.files.is_empty() {
        if let Ok(output) = Command::new("rustfmt")
            .arg(format!("--edition={pkg_edition}"))
            .arg("--")
            .args(&report.files)
            .output()
        {
            if output.status.success() {
                report.formatted_with_rustfmt = true;
            }
        }
    }

    Ok(report)
}

fn sanitize_crate_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || !out.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
        format!("pkg_{out}")
    } else {
        out
    }
}

fn eject_walk(
    root: &Path,
    current: &Path,
    dst_root: &Path,
    canonical_dst: Option<&Path>,
    visited_dirs: &mut HashSet<PathBuf>,
    report: &mut EjectReport,
) -> Result<(), String> {
    if let Ok(canon) = fs::canonicalize(current) {
        if !visited_dirs.insert(canon) {
            return Ok(());
        }
    }

    let mut entries: Vec<PathBuf> = fs::read_dir(current)
        .map_err(|e| format!("failed to read '{}': {e}", current.display()))?
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();

    for path in entries {
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            let dir_name = path.file_name().and_then(|s| s.to_str());
            if matches!(dir_name, Some("target" | ".simplerust" | ".git")) {
                continue;
            }
            if let Some(dst_canon) = canonical_dst {
                if fs::canonicalize(&path).ok().as_deref() == Some(dst_canon) {
                    continue;
                }
            }
            eject_walk(root, &path, dst_root, canonical_dst, visited_dirs, report)?;
        } else {
            let file_name = path.file_name().and_then(|s| s.to_str());
            if matches!(file_name, Some("simplerust.toml" | ".gitignore")) {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .map_err(|_| format!("path '{}' escaped '{}'", path.display(), root.display()))?;
            if path.extension().and_then(|s| s.to_str()) == Some("sr") {
                let dst_path = dst_root.join(rel).with_extension("rs");
                if let Some(parent) = dst_path.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("failed to create '{}': {e}", parent.display()))?;
                }
                let src = fs::read_to_string(&path)
                    .map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
                let compiled = compile_source(&path.display().to_string(), &src)?;
                fs::write(&dst_path, &compiled.rust_code)
                    .map_err(|e| format!("failed to write '{}': {e}", dst_path.display()))?;
                report.transpiled += 1;
                report.files.push(dst_path);
            } else {
                let dst_path = dst_root.join(rel);
                if let Some(parent) = dst_path.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("failed to create '{}': {e}", parent.display()))?;
                }
                fs::copy(&path, &dst_path).map_err(|e| {
                    format!(
                        "failed to copy '{}' to '{}': {e}",
                        path.display(),
                        dst_path.display()
                    )
                })?;
            }
        }
    }
    Ok(())
}

/// Formats a `.sr` file in-place or verifies canonical formatting in check mode.
pub fn format_file(path: &Path, check_only: bool) -> Result<bool, String> {
    let original = fs::read_to_string(path)
        .map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
    let normalized_orig = original.replace("\r\n", "\n").replace('\r', "\n");
    let formatted = format_source(&original)?;
    let changed = normalized_orig != formatted;
    if changed && !check_only {
        fs::write(path, formatted)
            .map_err(|e| format!("failed to write '{}': {e}", path.display()))?;
    }
    Ok(changed)
}

#[derive(Debug, Clone)]
pub struct BenchmarkReport {
    pub sr_compile_ms: f64,
    pub rs_compile_ms: f64,
    pub sr_runs_ms: Vec<f64>,
    pub rs_runs_ms: Vec<f64>,
    pub sr_size_bytes: u64,
    pub rs_size_bytes: u64,
}

/// Benchmarks `sr_path` (via `build_file(..., release=true)`) against `rs_path` (`rustc -O`).
pub fn benchmark_pair(
    sr_path: &Path,
    rs_path: &Path,
    runs: usize,
) -> Result<BenchmarkReport, String> {
    let runs = runs.clamp(1, 10_000);
    let sr_bin = TempFile::new("bench_sr", "out");
    let rs_bin = TempFile::new("bench_rs", "out");

    let t0 = Instant::now();
    build_file(sr_path, &sr_bin.path, true)?;
    let sr_compile_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let t1 = Instant::now();
    let rs_build = Command::new("rustc")
        .arg("-O")
        .arg("--edition=2021")
        .arg(rs_path)
        .arg("-o")
        .arg(&rs_bin.path)
        .output()
        .map_err(|e| format!("failed to invoke rustc: {e}"))?;
    if !rs_build.status.success() {
        return Err(String::from_utf8_lossy(&rs_build.stderr).into_owned());
    }
    let rs_compile_ms = t1.elapsed().as_secs_f64() * 1000.0;

    let mut sr_runs_ms = Vec::with_capacity(runs);
    let mut rs_runs_ms = Vec::with_capacity(runs);

    for _ in 0..runs {
        let s0 = Instant::now();
        let o_sr = Command::new(&sr_bin.path)
            .output()
            .map_err(|e| format!("failed to execute sr benchmark binary: {e}"))?;
        sr_runs_ms.push(s0.elapsed().as_secs_f64() * 1000.0);

        let r0 = Instant::now();
        let o_rs = Command::new(&rs_bin.path)
            .output()
            .map_err(|e| format!("failed to execute rs benchmark binary: {e}"))?;
        rs_runs_ms.push(r0.elapsed().as_secs_f64() * 1000.0);

        if o_sr.stdout != o_rs.stdout || o_sr.status.code() != o_rs.status.code() {
            return Err("benchmark output mismatch between SimpleRust and Rust".to_string());
        }
    }

    let sr_size_bytes = fs::metadata(&sr_bin.path).map(|m| m.len()).unwrap_or(0);
    let rs_size_bytes = fs::metadata(&rs_bin.path).map(|m| m.len()).unwrap_or(0);

    Ok(BenchmarkReport {
        sr_compile_ms,
        rs_compile_ms,
        sr_runs_ms,
        rs_runs_ms,
        sr_size_bytes,
        rs_size_bytes,
    })
}
