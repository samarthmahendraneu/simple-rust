pub mod lsp;

use std::collections::HashSet;
use std::fs;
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

/// RAII guard for unique temporary files in `std::env::temp_dir()`.
pub struct TempFile {
    pub path: PathBuf,
}

impl TempFile {
    pub fn new(prefix: &str, ext: &str) -> Self {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let filename = format!("simplerust_{prefix}_{pid}_{id}.{ext}");
        Self {
            path: std::env::temp_dir().join(filename),
        }
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

/// RAII guard for unique temporary directories in `std::env::temp_dir()`.
pub struct TempDir {
    pub path: PathBuf,
}

impl TempDir {
    pub fn new(prefix: &str) -> Result<Self, String> {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let dir = std::env::temp_dir().join(format!("simplerust_{prefix}_{pid}_{id}"));
        fs::create_dir_all(&dir)
            .map_err(|e| format!("failed to create temp directory '{}': {e}", dir.display()))?;
        Ok(Self { path: dir })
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
    let is_mod_rs = sr_path.file_stem().and_then(|s| s.to_str()) == Some("mod");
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
            let mut candidates = vec![
                (
                    sr_parent.join(format!("{}.sr", m.name)),
                    rs_parent.join(format!("{}.rs", m.name)),
                ),
                (
                    sr_parent.join(&m.name).join("mod.sr"),
                    rs_parent.join(&m.name).join("mod.rs"),
                ),
            ];
            if !is_mod_rs {
                if let (Some(sd), Some(rd)) = (&stem_dir, &rs_sub_dir) {
                    candidates.push((
                        sd.join(format!("{}.sr", m.name)),
                        rd.join(format!("{}.rs", m.name)),
                    ));
                    candidates.push((
                        sd.join(&m.name).join("mod.sr"),
                        rd.join(&m.name).join("mod.rs"),
                    ));
                }
            }
            if let Some((child_sr, child_rs)) = candidates.into_iter().find(|(p, _)| p.exists()) {
                transpile_module_tree(&child_sr, &child_rs, visited, mappings)?;
            } else {
                return Err(format!(
                    "module '{}' declared in '{}' not found (expected '{}.sr' or '{}/mod.sr')",
                    m.name,
                    sr_path.display(),
                    sr_parent.join(&m.name).display(),
                    sr_parent.join(&m.name).display()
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
    let temp_str = temp_rs.to_string_lossy();
    let mut remapped = Vec::new();

    for line in stderr.lines() {
        if let Some(idx) = line.find(temp_str.as_ref()) {
            let after = &line[idx + temp_str.len()..];
            if let Some(rest) = after.strip_prefix(':') {
                let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                if let Ok(rust_line) = digits.parse::<usize>() {
                    if let Some(span) = source_map.lookup_rust_line(rust_line) {
                        let lc = sr_file.line_col(span.start);
                        let tail = &rest[digits.len()..];
                        let replaced = format!("{}{sr_name}:{}{tail}", &line[..idx], lc.line);
                        remapped.push(replaced);
                        continue;
                    }
                }
            }
        }
        remapped.push(line.to_string());
    }

    remapped.join("\n")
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
        transpile_module_tree(input, &root_rs, &mut visited, &mut mappings)?;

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
        transpile_module_tree(input, &root_rs, &mut visited, &mut mappings)?;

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
        transpile_module_tree(input, &root_rs, &mut visited, &mut mappings)?;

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
/// and `src/main.sr` and builds it via `cargo build --offline`.
pub fn build_cargo_project(project_dir: &Path, release: bool) -> Result<PathBuf, String> {
    let manifest_path = project_dir.join("simplerust.toml");
    let manifest_src = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("failed to read '{}': {e}", manifest_path.display()))?;
    let main_sr = project_dir.join("src").join("main.sr");
    if !main_sr.exists() {
        return Err(format!("missing entry file '{}'", main_sr.display()));
    }

    let pkg_name =
        parse_toml_field(&manifest_src, "name").unwrap_or_else(|| "simplerust_app".to_string());
    let pkg_version =
        parse_toml_field(&manifest_src, "version").unwrap_or_else(|| "0.1.0".to_string());
    let pkg_edition =
        parse_toml_field(&manifest_src, "edition").unwrap_or_else(|| "2021".to_string());
    let deps_block = extract_toml_section(&manifest_src, "[dependencies]");

    let cargo_root = project_dir.join(".simplerust");
    let src_dir = cargo_root.join("src");
    fs::create_dir_all(&src_dir)
        .map_err(|e| format!("failed to create '{}': {e}", src_dir.display()))?;

    let mut cargo_toml = format!(
        "[package]\nname = \"{pkg_name}\"\nversion = \"{pkg_version}\"\nedition = \"{pkg_edition}\"\n\n[workspace]\n"
    );
    if !deps_block.is_empty() {
        cargo_toml.push('\n');
        cargo_toml.push_str(&deps_block);
        cargo_toml.push('\n');
    }
    fs::write(cargo_root.join("Cargo.toml"), cargo_toml)
        .map_err(|e| format!("failed to write Cargo.toml: {e}"))?;

    let mut visited = HashSet::new();
    let mut mappings = Vec::new();
    let root_rs = src_dir.join("main.rs");
    transpile_module_tree(&main_sr, &root_rs, &mut visited, &mut mappings)?;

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
    Ok(cargo_root.join("target").join(profile).join(pkg_name))
}

fn parse_toml_field(src: &str, key: &str) -> Option<String> {
    for line in src.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(key) {
            let rest = rest.trim_start();
            if let Some(val) = rest.strip_prefix('=') {
                let val = val.trim().trim_matches('"');
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
    }
    None
}

fn extract_toml_section(src: &str, header: &str) -> String {
    let mut collecting = false;
    let mut lines = Vec::new();
    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            if trimmed == header {
                collecting = true;
                lines.push(trimmed.to_string());
            } else if collecting {
                break;
            }
        } else if collecting {
            lines.push(line.to_string());
        }
    }
    lines.join("\n")
}

/// Creates a new SimpleRust project directory with safe path-traversal validation.
pub fn new_project(parent: &Path, name: &str) -> Result<PathBuf, String> {
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("invalid project name: use only ASCII letters, digits, '-' or '_'".to_string());
    }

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
    let gitignore = "/target\n/.simplerust\n*.out\n";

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
    fs::create_dir_all(dst_dir)
        .map_err(|e| format!("failed to create '{}': {e}", dst_dir.display()))?;

    let canonical_dst = fs::canonicalize(dst_dir).ok();
    let manifest_path = src_dir.join("simplerust.toml");
    if manifest_path.is_file() {
        let manifest_src = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("failed to read '{}': {e}", manifest_path.display()))?;
        let pkg_name = parse_toml_field(&manifest_src, "name")
            .unwrap_or_else(|| "simplerust_ejected".to_string());
        let pkg_version =
            parse_toml_field(&manifest_src, "version").unwrap_or_else(|| "0.1.0".to_string());
        let pkg_edition =
            parse_toml_field(&manifest_src, "edition").unwrap_or_else(|| "2021".to_string());

        let mut cargo_toml = format!(
            "[package]\nname = \"{pkg_name}\"\nversion = \"{pkg_version}\"\nedition = \"{pkg_edition}\"\n"
        );
        for header in ["[dependencies]", "[dev-dependencies]", "[features]"] {
            let section = extract_toml_section(&manifest_src, header);
            if !section.is_empty() {
                cargo_toml.push('\n');
                cargo_toml.push_str(&section);
                cargo_toml.push('\n');
            }
        }
        fs::write(dst_dir.join("Cargo.toml"), cargo_toml)
            .map_err(|e| format!("failed to write Cargo.toml: {e}"))?;
    }

    let mut report = EjectReport {
        transpiled: 0,
        files: Vec::new(),
        formatted_with_rustfmt: false,
    };
    eject_walk(
        src_dir,
        src_dir,
        dst_dir,
        canonical_dst.as_deref(),
        &mut report,
    )?;

    if run_rustfmt && !report.files.is_empty() {
        if let Ok(output) = Command::new("rustfmt")
            .arg("--edition=2021")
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

fn eject_walk(
    root: &Path,
    current: &Path,
    dst_root: &Path,
    canonical_dst: Option<&Path>,
    report: &mut EjectReport,
) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(current)
        .map_err(|e| format!("failed to read '{}': {e}", current.display()))?
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();

    for path in entries {
        if path.is_dir() {
            let dir_name = path.file_name().and_then(|s| s.to_str());
            if matches!(dir_name, Some("target" | ".simplerust" | ".git")) {
                continue;
            }
            if let Some(dst_canon) = canonical_dst {
                if fs::canonicalize(&path).ok().as_deref() == Some(dst_canon) {
                    continue;
                }
            }
            eject_walk(root, &path, dst_root, canonical_dst, report)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("sr") {
            let rel = path.strip_prefix(root).unwrap_or(&path);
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
    let runs = runs.max(1);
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
