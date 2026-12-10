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
    convert_rust_to_simplerust, migrate_directory, review_git_diff, review_git_diff_markdown,
    review_git_diff_sarif, review_rust_diff, MigrationReport,
};

use crate::lsp::{json_escape, JsonParser};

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
    transpile_file_with_sourcemap(input, out_path, None)
}

/// Transpiles a `.sr` file to Rust source and optionally writes both Rust output and JSON sourcemap.
pub fn transpile_file_with_sourcemap(
    input: &Path,
    out_path: Option<&Path>,
    sourcemap_out: Option<&Path>,
) -> Result<String, String> {
    let source = fs::read_to_string(input)
        .map_err(|e| format!("failed to read '{}': {e}", input.display()))?;
    let name = input.display().to_string();
    let sr_file = SourceFile::new(&name, &source);
    let compiled = compile_source(&name, &source)?;
    if let Some(out) = out_path {
        fs::write(out, &compiled.rust_code)
            .map_err(|e| format!("failed to write '{}': {e}", out.display()))?;
    }
    if let Some(sm_out) = sourcemap_out {
        let rs_name = out_path
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| input.with_extension("rs").display().to_string());
        let json = compiled.source_map.to_json(&rs_name, &sr_file);
        fs::write(sm_out, json)
            .map_err(|e| format!("failed to write '{}': {e}", sm_out.display()))?;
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
                        let after_line = &rest[digits.len()..];
                        let rust_col = after_line.strip_prefix(':').and_then(|c_rest| {
                            let cd: String =
                                c_rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                            cd.parse::<usize>().ok()
                        });
                        let span_opt = match rust_col {
                            Some(col) => source_map.lookup_rust_line_col(rust_line, col),
                            None => source_map.lookup_rust_line(rust_line),
                        };
                        if let Some(span) = span_opt {
                            let lc = sr_file.line_col(span.start);
                            let replaced = if let Some(col_rest) = after_line.strip_prefix(':') {
                                let col_digits_len =
                                    col_rest.bytes().take_while(|b| b.is_ascii_digit()).count();
                                if col_digits_len > 0 {
                                    let tail = &col_rest[col_digits_len..];
                                    format!(
                                        "{}{sr_name}:{}:{}{tail}",
                                        &line[..idx],
                                        lc.line,
                                        lc.col
                                    )
                                } else {
                                    format!("{}{sr_name}:{}{after_line}", &line[..idx], lc.line)
                                }
                            } else {
                                format!("{}{sr_name}:{}{after_line}", &line[..idx], lc.line)
                            };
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

/// Compiles a `.sr` file with DWARF debuginfo (`rustc -g`), keeping `rs_out` and writing a v2 JSON sourcemap.
pub fn build_file_with_debug_map(
    input: &Path,
    out_bin: &Path,
    release: bool,
    rs_out: &Path,
    sourcemap_out: &Path,
) -> Result<(), String> {
    let source = fs::read_to_string(input)
        .map_err(|e| format!("failed to read '{}': {e}", input.display()))?;
    let sr_name = input.display().to_string();
    let sr_file = SourceFile::new(&sr_name, &source);
    let (program, compiled) = compile_source_with_ast(&sr_name, &source)?;
    let has_modules = program
        .items
        .iter()
        .any(|it| matches!(it.kind, ItemKind::Module(_)));

    let mut cmd = Command::new("rustc");
    cmd.arg("--edition=2021").arg("-g");
    if release {
        cmd.arg("-O");
    }

    if has_modules {
        let rs_dir = rs_out.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(rs_dir)
            .map_err(|e| format!("failed to create '{}': {e}", rs_dir.display()))?;
        let mut visited = HashSet::new();
        let mut mappings = Vec::new();
        transpile_module_tree(input, rs_out, true, &mut visited, &mut mappings)?;
        fs::write(sourcemap_out, serialize_transpiled_sourcemap(&mappings))
            .map_err(|e| format!("failed to write '{}': {e}", sourcemap_out.display()))?;

        let output = cmd
            .arg(rs_out)
            .arg("-o")
            .arg(out_bin)
            .output()
            .map_err(|e| format!("failed to invoke rustc: {e}"))?;
        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(remap_multi_file_diagnostics(&stderr, &mappings))
        }
    } else {
        if let Some(parent) = rs_out.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create '{}': {e}", parent.display()))?;
        }
        fs::write(rs_out, &compiled.rust_code)
            .map_err(|e| format!("failed to write '{}': {e}", rs_out.display()))?;
        let sm_json = compiled
            .source_map
            .to_json(&rs_out.display().to_string(), &sr_file);
        fs::write(sourcemap_out, sm_json)
            .map_err(|e| format!("failed to write '{}': {e}", sourcemap_out.display()))?;

        let output = cmd
            .arg(rs_out)
            .arg("-o")
            .arg(out_bin)
            .output()
            .map_err(|e| format!("failed to invoke rustc: {e}"))?;
        if output.status.success() {
            Ok(())
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(remap_rustc_diagnostics(
                &stderr,
                rs_out,
                &sr_name,
                &sr_file,
                &compiled.source_map,
            ))
        }
    }
}

/// Resolves a `.sr:<line>` breakpoint query to generated `(<rs_file>, <rs_line>)` from a JSON sourcemap.
pub fn resolve_sr_breakpoint(
    sourcemap_json: &str,
    sr_query: &str,
    sr_line: usize,
) -> Result<(String, usize), String> {
    let root =
        JsonParser::parse(sourcemap_json).map_err(|e| format!("invalid sourcemap JSON: {e}"))?;
    let default_rs = root.get("rs_file").and_then(|v| v.as_str());
    let default_sr = root.get("sr_file").and_then(|v| v.as_str());
    let mappings = root
        .get("mappings")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "invalid sourcemap JSON: missing 'mappings' array".to_string())?;

    let mut exact_or_next: Option<(usize, String, usize)> = None;
    let mut nearest: Option<(usize, String, usize)> = None;
    let query_fname = Path::new(sr_query)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(sr_query);

    for item in mappings {
        let Some(m_rs_line) = item.get("rs_line").and_then(|v| v.as_usize()) else {
            continue;
        };
        let Some(m_sr_line) = item.get("sr_line").and_then(|v| v.as_usize()) else {
            continue;
        };
        let Some(rs_file) = item.get("rs_file").and_then(|v| v.as_str()).or(default_rs) else {
            continue;
        };
        let Some(sr_file) = item.get("sr_file").and_then(|v| v.as_str()).or(default_sr) else {
            continue;
        };
        let sr_fname = Path::new(sr_file)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(sr_file);
        if sr_file != sr_query && !sr_file.ends_with(sr_query) && sr_fname != query_fname {
            continue;
        }
        if m_sr_line >= sr_line {
            let dist = m_sr_line - sr_line;
            if exact_or_next
                .as_ref()
                .is_none_or(|(best_d, _, _)| dist < *best_d)
            {
                exact_or_next = Some((dist, rs_file.to_string(), m_rs_line));
            }
        }
        let abs_dist = m_sr_line.abs_diff(sr_line);
        if nearest
            .as_ref()
            .is_none_or(|(best_d, _, _)| abs_dist < *best_d)
        {
            nearest = Some((abs_dist, rs_file.to_string(), m_rs_line));
        }
    }

    exact_or_next
        .or(nearest)
        .map(|(_, f, l)| (f, l))
        .ok_or_else(|| format!("no sourcemap entry matching '{sr_query}:{sr_line}'"))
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

/// Generates a Cargo package or workspace inside `<project_dir>/.simplerust` from `simplerust.toml`
/// and builds it via `cargo build` (offline by default).
pub fn build_cargo_project(project_dir: &Path, release: bool) -> Result<PathBuf, String> {
    build_cargo_project_with_opts(project_dir, release, false)
}

/// Generates a Cargo package or workspace inside `<project_dir>/.simplerust` from `simplerust.toml`
/// and builds it via `cargo build`, optionally allowing online crate resolution.
pub fn build_cargo_project_with_opts(
    project_dir: &Path,
    release: bool,
    online: bool,
) -> Result<PathBuf, String> {
    let manifest_path = project_dir.join("simplerust.toml");
    let manifest_src = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("failed to read '{}': {e}", manifest_path.display()))?;

    let workspace_members = parse_toml_string_array(&manifest_src, "workspace", "members");
    let cargo_root = project_dir.join(".simplerust");
    if cargo_root.exists() {
        let target_backup = cargo_root.join("target");
        if let Ok(entries) = fs::read_dir(&cargo_root) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p != target_backup {
                    if p.is_dir() {
                        let _ = fs::remove_dir_all(&p);
                    } else {
                        let _ = fs::remove_file(&p);
                    }
                }
            }
        }
    }
    fs::create_dir_all(&cargo_root)
        .map_err(|e| format!("failed to create '{}': {e}", cargo_root.display()))?;

    let mut visited = HashSet::new();
    let mut mappings = Vec::new();
    let canonical_project =
        fs::canonicalize(project_dir).unwrap_or_else(|_| project_dir.to_path_buf());
    let canonical_cargo_root = fs::canonicalize(&cargo_root).unwrap_or_else(|_| cargo_root.clone());

    let primary_pkg_name: String;
    if !workspace_members.is_empty() {
        let ws_sections = extract_toml_tables(&manifest_src, &["workspace", "profile", "patch"]);
        let rewritten_ws = rewrite_toml_dependency_paths(
            &ws_sections,
            project_dir,
            &canonical_project,
            &cargo_root,
            &canonical_cargo_root,
        );
        let mut root_cargo_toml = if rewritten_ws.trim().is_empty() {
            let quoted: Vec<String> = workspace_members
                .iter()
                .map(|m| format!("\"{m}\""))
                .collect();
            format!(
                "[workspace]\nresolver = \"2\"\nmembers = [{}]\n",
                quoted.join(", ")
            )
        } else {
            rewritten_ws
        };
        if !root_cargo_toml.ends_with('\n') {
            root_cargo_toml.push('\n');
        }
        fs::write(cargo_root.join("Cargo.toml"), root_cargo_toml)
            .map_err(|e| format!("failed to write workspace Cargo.toml: {e}"))?;

        let mut detected_bin: Option<String> = None;
        for member in &workspace_members {
            validate_workspace_member_path(member)?;
            let m_src = project_dir.join(member);
            let m_dst = cargo_root.join(member);
            if !m_src.is_dir() {
                return Err(format!(
                    "workspace member '{}' directory '{}' not found",
                    member,
                    m_src.display()
                ));
            }
            if m_src.join("simplerust.toml").is_file() {
                let mut member_files = Vec::new();
                let (m_name, _m_edition) = prepare_simplerust_crate_for_cargo(
                    &m_src,
                    &m_dst,
                    false,
                    project_dir,
                    &canonical_project,
                    &cargo_root,
                    &canonical_cargo_root,
                    &mut visited,
                    &mut mappings,
                    &mut member_files,
                )?;
                if detected_bin.is_none()
                    && (m_src.join("src").join("main.sr").is_file()
                        || m_src.join("src").join("main.rs").is_file())
                {
                    detected_bin = Some(m_name);
                }
            } else if m_src.join("Cargo.toml").is_file() {
                let mut copied = Vec::new();
                copy_rust_crate_dir(
                    &m_src,
                    &m_dst,
                    &m_src,
                    &canonical_project,
                    &m_dst,
                    &canonical_cargo_root,
                    &mut copied,
                )?;
                let rs_manifest = fs::read_to_string(m_src.join("Cargo.toml")).unwrap_or_default();
                if detected_bin.is_none()
                    && (m_src.join("src").join("main.rs").is_file()
                        || rs_manifest.contains("[[bin]]"))
                {
                    detected_bin = parse_package_field(&rs_manifest, "name");
                }
            } else {
                return Err(format!(
                    "workspace member '{}' has neither simplerust.toml nor Cargo.toml",
                    member
                ));
            }
        }
        primary_pkg_name = detected_bin.unwrap_or_default();
    } else {
        let mut crate_files = Vec::new();
        let (pkg_name, _pkg_edition) = prepare_simplerust_crate_for_cargo(
            project_dir,
            &cargo_root,
            true,
            project_dir,
            &canonical_project,
            &cargo_root,
            &canonical_cargo_root,
            &mut visited,
            &mut mappings,
            &mut crate_files,
        )?;
        primary_pkg_name = pkg_name;
    }

    let sourcemap_json = serialize_transpiled_sourcemap(&mappings);
    fs::write(
        cargo_root.join(".simplerust-sourcemap.json"),
        sourcemap_json,
    )
    .map_err(|e| format!("failed to write .simplerust-sourcemap.json: {e}"))?;

    let mut cmd = Command::new("cargo");
    cmd.arg("build");
    if !online {
        cmd.arg("--offline");
    }
    cmd.arg("--manifest-path")
        .arg(cargo_root.join("Cargo.toml"));
    if !workspace_members.is_empty() {
        cmd.arg("--workspace");
    }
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
    if primary_pkg_name.is_empty() {
        Ok(cargo_root.join("target").join(profile))
    } else {
        let exe_name = if std::env::consts::EXE_EXTENSION.is_empty() {
            primary_pkg_name
        } else {
            format!("{primary_pkg_name}.{}", std::env::consts::EXE_EXTENSION)
        };
        Ok(cargo_root.join("target").join(profile).join(exe_name))
    }
}

fn validate_workspace_member_path(member: &str) -> Result<(), String> {
    if member.is_empty() {
        return Err("workspace member path cannot be empty".to_string());
    }
    let p = Path::new(member);
    if p.is_absolute()
        || p.components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!(
            "unsafe workspace member path '{member}': must be relative without '..'"
        ));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn prepare_simplerust_crate_for_cargo(
    src_dir: &Path,
    dst_dir: &Path,
    include_empty_workspace: bool,
    orig_ws_root: &Path,
    canonical_orig_ws: &Path,
    dst_ws_root: &Path,
    canonical_dst_ws: &Path,
    visited: &mut HashSet<PathBuf>,
    mappings: &mut Vec<TranspiledFile>,
    emitted_rs_files: &mut Vec<PathBuf>,
) -> Result<(String, String), String> {
    let manifest_path = src_dir.join("simplerust.toml");
    let manifest_src = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("failed to read '{}': {e}", manifest_path.display()))?;
    let main_sr = src_dir.join("src").join("main.sr");
    let lib_sr = src_dir.join("src").join("lib.sr");
    if !main_sr.exists() && !lib_sr.exists() {
        return Err(format!(
            "missing entry file '{}' or '{}'",
            main_sr.display(),
            lib_sr.display()
        ));
    }

    let fallback = sanitize_crate_name(
        src_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("simplerust_app"),
    );
    let (cargo_toml, pkg_name, pkg_edition) = generate_cargo_toml(
        Some(&manifest_src),
        &fallback,
        include_empty_workspace,
        src_dir,
        canonical_orig_ws,
        dst_dir,
        canonical_dst_ws,
        false,
        false,
    )?;

    let src_out = dst_dir.join("src");
    fs::create_dir_all(&src_out)
        .map_err(|e| format!("failed to create '{}': {e}", src_out.display()))?;
    fs::write(dst_dir.join("Cargo.toml"), cargo_toml)
        .map_err(|e| format!("failed to write Cargo.toml: {e}"))?;

    let start_idx = mappings.len();
    if lib_sr.exists() {
        transpile_module_tree(&lib_sr, &src_out.join("lib.rs"), true, visited, mappings)?;
    }
    if main_sr.exists() {
        transpile_module_tree(&main_sr, &src_out.join("main.rs"), true, visited, mappings)?;
    }
    for m in &mappings[start_idx..] {
        emitted_rs_files.push(m.rs_path.clone());
    }

    // Support build scripts and Cargo integration tests inside crates.
    let build_sr = src_dir.join("build.sr");
    let build_rs = src_dir.join("build.rs");
    if build_sr.is_file() {
        let code = transpile_file(&build_sr, Some(&dst_dir.join("build.rs")))?;
        let _ = code;
        emitted_rs_files.push(dst_dir.join("build.rs"));
    } else if build_rs.is_file() {
        fs::copy(&build_rs, dst_dir.join("build.rs"))
            .map_err(|e| format!("failed to copy build.rs: {e}"))?;
    }
    let tests_dir = src_dir.join("tests");
    if tests_dir.is_dir() {
        copy_or_transpile_test_dir(
            &tests_dir,
            &dst_dir.join("tests"),
            visited,
            mappings,
            emitted_rs_files,
        )?;
    }
    let _ = (orig_ws_root, dst_ws_root);
    Ok((pkg_name, pkg_edition))
}

fn copy_or_transpile_test_dir(
    src_dir: &Path,
    dst_dir: &Path,
    visited: &mut HashSet<PathBuf>,
    mappings: &mut Vec<TranspiledFile>,
    emitted_rs_files: &mut Vec<PathBuf>,
) -> Result<(), String> {
    fs::create_dir_all(dst_dir)
        .map_err(|e| format!("failed to create '{}': {e}", dst_dir.display()))?;
    let mut entries: Vec<PathBuf> = fs::read_dir(src_dir)
        .map_err(|e| format!("failed to read '{}': {e}", src_dir.display()))?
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
        let Some(name) = path.file_name() else {
            continue;
        };
        if meta.is_dir() {
            copy_or_transpile_test_dir(
                &path,
                &dst_dir.join(name),
                visited,
                mappings,
                emitted_rs_files,
            )?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("sr") {
            let out_rs = dst_dir.join(name).with_extension("rs");
            transpile_module_tree(&path, &out_rs, true, visited, mappings)?;
            emitted_rs_files.push(out_rs);
        } else {
            let out_other = dst_dir.join(name);
            fs::copy(&path, &out_other)
                .map_err(|e| format!("failed to copy '{}': {e}", path.display()))?;
        }
    }
    Ok(())
}

fn copy_rust_crate_dir(
    root: &Path,
    dst_root: &Path,
    orig_crate_dir: &Path,
    canonical_orig_ws: &Path,
    dst_crate_dir: &Path,
    canonical_dst_ws: &Path,
    visited_dirs: &mut Vec<PathBuf>,
) -> Result<(), String> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(cur) = stack.pop() {
        if let Ok(canon) = fs::canonicalize(&cur) {
            if visited_dirs.contains(&canon) {
                continue;
            }
            visited_dirs.push(canon);
        }
        let entries: Vec<PathBuf> = fs::read_dir(&cur)
            .map_err(|e| format!("failed to read '{}': {e}", cur.display()))?
            .filter_map(|e| e.ok().map(|entry| entry.path()))
            .collect();
        for p in entries {
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                if matches!(
                    p.file_name().and_then(|s| s.to_str()),
                    Some("target" | ".simplerust" | ".git")
                ) {
                    continue;
                }
                stack.push(p);
            } else {
                let rel = p
                    .strip_prefix(root)
                    .map_err(|_| format!("path '{}' escaped '{}'", p.display(), root.display()))?;
                let out_path = dst_root.join(rel);
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| format!("failed to create '{}': {e}", parent.display()))?;
                }
                if rel == Path::new("Cargo.toml") {
                    let raw = fs::read_to_string(&p)
                        .map_err(|e| format!("failed to read '{}': {e}", p.display()))?;
                    let rewritten = rewrite_toml_dependency_paths(
                        &raw,
                        orig_crate_dir,
                        canonical_orig_ws,
                        dst_crate_dir,
                        canonical_dst_ws,
                    );
                    fs::write(&out_path, rewritten)
                        .map_err(|e| format!("failed to write '{}': {e}", out_path.display()))?;
                } else {
                    fs::copy(&p, &out_path)
                        .map_err(|e| format!("failed to copy '{}': {e}", p.display()))?;
                }
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn generate_cargo_toml(
    manifest_src: Option<&str>,
    fallback_name: &str,
    include_empty_workspace: bool,
    orig_crate_dir: &Path,
    canonical_orig_ws: &Path,
    dst_crate_dir: &Path,
    canonical_dst_ws: &Path,
    root_level_main: bool,
    root_level_lib: bool,
) -> Result<(String, String, String), String> {
    let (pkg_name, pkg_version, pkg_edition, pkg_extras, extra_sections) = if let Some(src) =
        manifest_src
    {
        let name = parse_package_field(src, "name").unwrap_or_else(|| fallback_name.to_string());
        let has_ws_version = has_package_key(src, "version.workspace");
        let has_ws_edition = has_package_key(src, "edition.workspace");
        let version = if has_ws_version {
            String::new()
        } else {
            parse_package_field(src, "version").unwrap_or_else(|| "0.1.0".to_string())
        };
        let edition = if has_ws_edition {
            String::new()
        } else {
            parse_package_field(src, "edition").unwrap_or_else(|| "2021".to_string())
        };
        validate_cargo_name(&name)?;
        if !version.is_empty()
            && !version
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
        {
            return Err(format!("invalid Cargo package version '{version}'"));
        }
        if !edition.is_empty() && !matches!(edition.as_str(), "2015" | "2018" | "2021" | "2024") {
            return Err(format!(
                "unsupported Rust edition '{edition}' (expected 2015, 2018, 2021, or 2024)"
            ));
        }
        let pkg_extras = extract_package_extra_lines(src, &["name", "version", "edition"]);
        let extra = extract_toml_tables(
            src,
            &[
                "lib",
                "[bin]",
                "dependencies",
                "dev-dependencies",
                "build-dependencies",
                "features",
                "profile",
                "target",
                "lints",
            ],
        );
        let rewritten_extra = rewrite_toml_dependency_paths(
            &extra,
            orig_crate_dir,
            canonical_orig_ws,
            dst_crate_dir,
            canonical_dst_ws,
        );
        (
            name,
            version,
            if edition.is_empty() {
                "2021".to_string()
            } else {
                edition
            },
            pkg_extras,
            rewritten_extra,
        )
    } else {
        (
            fallback_name.to_string(),
            "0.1.0".to_string(),
            "2021".to_string(),
            String::new(),
            String::new(),
        )
    };

    let mut cargo_toml = format!("[package]\nname = \"{pkg_name}\"\n");
    if !pkg_version.is_empty() {
        cargo_toml.push_str(&format!("version = \"{pkg_version}\"\n"));
    }
    if manifest_src
        .map(|s| !has_package_key(s, "edition.workspace"))
        .unwrap_or(true)
    {
        cargo_toml.push_str(&format!("edition = \"{pkg_edition}\"\n"));
    }
    if !pkg_extras.is_empty() {
        cargo_toml.push_str(&pkg_extras);
        if !pkg_extras.ends_with('\n') {
            cargo_toml.push('\n');
        }
    }
    if include_empty_workspace {
        cargo_toml.push_str("\n[workspace]\n");
    }
    if root_level_main {
        cargo_toml.push_str(&format!(
            "\n[[bin]]\nname = \"{pkg_name}\"\npath = \"main.rs\"\n"
        ));
    }
    if root_level_lib {
        cargo_toml.push_str("\n[lib]\npath = \"lib.rs\"\n");
    }
    if !extra_sections.is_empty() {
        cargo_toml.push('\n');
        cargo_toml.push_str(&extra_sections);
        if !cargo_toml.ends_with('\n') {
            cargo_toml.push('\n');
        }
    }
    Ok((cargo_toml, pkg_name, pkg_edition))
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

fn has_package_key(src: &str, key: &str) -> bool {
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
            if let Some((lhs, _)) = trimmed.split_once('=') {
                if lhs.trim() == key {
                    return true;
                }
            }
        }
    }
    false
}

fn extract_package_extra_lines(src: &str, exclude_keys: &[&str]) -> String {
    let mut current_section = "";
    let mut bracket_depth = 0usize;
    let mut lines = Vec::new();
    for raw_line in src.split('\n') {
        let line = raw_line.trim_end_matches('\r');
        let trimmed = strip_toml_comment(line).trim();
        if bracket_depth == 0 {
            if trimmed.is_empty() {
                continue;
            }
            if let Some(hdr) = parse_toml_table_header(trimmed) {
                current_section = hdr;
                continue;
            }
            if current_section == "package" {
                if let Some((lhs, _)) = trimmed.split_once('=') {
                    let key = lhs.trim();
                    if exclude_keys.contains(&key) {
                        bracket_depth = update_toml_bracket_depth(0, trimmed);
                        continue;
                    }
                    bracket_depth = update_toml_bracket_depth(0, trimmed);
                    lines.push(line.to_string());
                }
            }
        } else if current_section == "package" {
            bracket_depth = update_toml_bracket_depth(bracket_depth, trimmed);
            lines.push(line.to_string());
        }
    }
    if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    }
}

fn parse_toml_string_array(src: &str, section: &str, key: &str) -> Vec<String> {
    let mut current_section = "";
    let mut collecting = false;
    let mut depth = 0usize;
    let mut buf = String::new();
    for raw_line in src.split('\n') {
        let trimmed = strip_toml_comment(raw_line.trim_end_matches('\r')).trim();
        if trimmed.is_empty() {
            continue;
        }
        if !collecting {
            if let Some(hdr) = parse_toml_table_header(trimmed) {
                current_section = hdr;
                continue;
            }
            if current_section == section {
                if let Some((lhs, rhs)) = trimmed.split_once('=') {
                    if lhs.trim() == key {
                        buf.push_str(rhs.trim());
                        depth = update_toml_bracket_depth(0, rhs);
                        if depth == 0 {
                            break;
                        }
                        collecting = true;
                    }
                }
            }
        } else {
            buf.push(' ');
            buf.push_str(trimmed);
            depth = update_toml_bracket_depth(depth, trimmed);
            if depth == 0 {
                break;
            }
        }
    }
    let Some(inner) = buf
        .trim()
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in inner.split(',') {
        if let Some(s) = parse_toml_string_literal(item) {
            if !s.is_empty() {
                out.push(s);
            }
        }
    }
    out
}

fn rewrite_toml_dependency_paths(
    toml_src: &str,
    orig_crate_dir: &Path,
    canonical_orig_ws: &Path,
    _dst_crate_dir: &Path,
    _canonical_dst_ws: &Path,
) -> String {
    let mut out = Vec::new();
    for raw_line in toml_src.split('\n') {
        let line = raw_line.trim_end_matches('\r');
        out.push(rewrite_path_attr_in_line(
            line,
            orig_crate_dir,
            canonical_orig_ws,
        ));
    }
    out.join("\n")
}

fn rewrite_path_attr_in_line(
    line: &str,
    orig_crate_dir: &Path,
    canonical_orig_ws: &Path,
) -> String {
    let mut result = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(pos) = rest.find("path") {
        let before_ok = pos == 0
            || !rest[..pos]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        result.push_str(&rest[..pos]);
        let after_key = &rest[pos + 4..];
        let trimmed_eq = after_key.trim_start();
        if before_ok && trimmed_eq.starts_with('=') {
            let ws_before_eq = after_key.len() - trimmed_eq.len();
            let after_eq = &trimmed_eq[1..];
            let trimmed_val = after_eq.trim_start();
            let ws_after_eq = after_eq.len() - trimmed_val.len();
            if let Some(quote) = trimmed_val
                .chars()
                .next()
                .filter(|&c| c == '"' || c == '\'')
            {
                if let Some(end_q) = trimmed_val[1..].find(quote) {
                    let raw_rel = &trimmed_val[1..1 + end_q];
                    let resolved =
                        resolve_external_path(raw_rel, orig_crate_dir, canonical_orig_ws);
                    result.push_str("path");
                    result.push_str(&after_key[..ws_before_eq]);
                    result.push('=');
                    result.push_str(&after_eq[..ws_after_eq]);
                    result.push('"');
                    result.push_str(&resolved);
                    result.push('"');
                    rest = &trimmed_val[1 + end_q + 1..];
                    continue;
                }
            }
        }
        result.push_str("path");
        rest = after_key;
    }
    result.push_str(rest);
    result
}

fn resolve_external_path(raw_rel: &str, orig_crate_dir: &Path, canonical_orig_ws: &Path) -> String {
    let candidate = Path::new(raw_rel);
    if candidate.is_absolute() {
        return raw_rel.to_string();
    }
    let joined = orig_crate_dir.join(candidate);
    if let Ok(canon) = fs::canonicalize(&joined) {
        if canon.starts_with(canonical_orig_ws) {
            return raw_rel.to_string();
        }
        return canon.to_string_lossy().replace('\\', "/");
    }
    raw_rel.to_string()
}

fn serialize_transpiled_sourcemap(mappings: &[TranspiledFile]) -> String {
    let mut entries = Vec::new();
    for m in mappings {
        let rs_esc = json_escape(&m.rs_path.display().to_string());
        let sr_esc = json_escape(&m.sr_name);
        for rs_line in 1..=m.source_map.line_count() {
            if let Some(span) = m.source_map.lookup_rust_line(rs_line) {
                let lc = m.sr_file.line_col(span.start);
                entries.push(format!(
                    "{{\"rs_file\":\"{rs_esc}\",\"sr_file\":\"{sr_esc}\",\"rs_line\":{rs_line},\"sr_line\":{},\"sr_col\":{}}}",
                    lc.line, lc.col
                ));
            }
        }
    }
    format!("{{\"version\":1,\"mappings\":[{}]}}", entries.join(","))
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

/// Renders a Git commit or diff range inside `repo_dir` as readable SimpleRust.
pub fn review_git(repo_dir: &Path, rev_range: Option<&str>) -> Result<String, String> {
    review_git_diff(repo_dir, rev_range)
}

/// Renders a Git commit or diff range inside `repo_dir` in `diff`, `markdown`, or `sarif` format.
pub fn review_git_with_format(
    repo_dir: &Path,
    rev_range: Option<&str>,
    format: &str,
) -> Result<String, String> {
    match format {
        "diff" => review_git_diff(repo_dir, rev_range),
        "markdown" => review_git_diff_markdown(repo_dir, rev_range),
        "sarif" => review_git_diff_sarif(repo_dir, rev_range),
        other => Err(format!(
            "unsupported review format '{other}' (expected 'diff', 'markdown', or 'sarif')"
        )),
    }
}

/// Symbolizes Rust panic/backtrace/diagnostic lines back to `.sr` locations using a JSON sourcemap.
pub fn symbolize_text(log_text: &str, sourcemap_json: &str) -> Result<String, String> {
    let root =
        JsonParser::parse(sourcemap_json).map_err(|e| format!("invalid sourcemap JSON: {e}"))?;
    let default_rs = root.get("rs_file").and_then(|v| v.as_str());
    let default_sr = root.get("sr_file").and_then(|v| v.as_str());
    let mappings_arr = root
        .get("mappings")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "invalid sourcemap JSON: missing 'mappings' array".to_string())?;

    struct MapEntry {
        rs_needles: Vec<String>,
        rs_line: usize,
        rs_col: Option<usize>,
        rs_end_col: Option<usize>,
        sr_file: String,
        sr_line: usize,
        sr_col: usize,
    }

    let mut entries: Vec<MapEntry> = Vec::with_capacity(mappings_arr.len());
    for item in mappings_arr {
        let Some(rs_line) = item.get("rs_line").and_then(|v| v.as_usize()) else {
            continue;
        };
        let Some(sr_line) = item.get("sr_line").and_then(|v| v.as_usize()) else {
            continue;
        };
        let rs_col = item.get("rs_col").and_then(|v| v.as_usize());
        let rs_end_col = item.get("rs_end_col").and_then(|v| v.as_usize());
        let sr_col = item.get("sr_col").and_then(|v| v.as_usize()).unwrap_or(1);
        let rs_file = item
            .get("rs_file")
            .and_then(|v| v.as_str())
            .or(default_rs)
            .ok_or_else(|| "invalid sourcemap entry: missing 'rs_file'".to_string())?;
        let sr_file = item
            .get("sr_file")
            .and_then(|v| v.as_str())
            .or(default_sr)
            .ok_or_else(|| "invalid sourcemap entry: missing 'sr_file'".to_string())?;

        let mut needles = vec![rs_file.to_string()];
        if let Some(pos) = rs_file
            .find("/.simplerust/")
            .or_else(|| rs_file.find("\\.simplerust\\"))
        {
            needles.push(rs_file[pos + 13..].to_string());
        }
        if let Some(pos) = rs_file.find("/src/").or_else(|| rs_file.find("\\src\\")) {
            let tail = &rs_file[pos + 1..];
            if !needles.iter().any(|n| n == tail) {
                needles.push(tail.to_string());
            }
        }
        if let Some(fname) = Path::new(rs_file).file_name().and_then(|s| s.to_str()) {
            if !needles.iter().any(|n| n == fname) {
                needles.push(fname.to_string());
            }
        }
        // Prefer longest/most specific needles first.
        needles.sort_by_key(|b| std::cmp::Reverse(b.len()));
        entries.push(MapEntry {
            rs_needles: needles,
            rs_line,
            rs_col,
            rs_end_col,
            sr_file: sr_file.to_string(),
            sr_line,
            sr_col,
        });
    }

    let mut out_lines = Vec::new();
    for line in log_text.lines() {
        let mut current = line.to_string();
        let mut matched_span: Option<(usize, usize, String, usize, usize, &str)> = None;
        for e in &entries {
            for needle in &e.rs_needles {
                if let Some(idx) = find_path_with_boundary(&current, needle) {
                    let after = &current[idx + needle.len()..];
                    if let Some(rest) = after.strip_prefix(':') {
                        let digits: String =
                            rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                        if let Ok(parsed_line) = digits.parse::<usize>() {
                            if parsed_line == e.rs_line {
                                let after_line = &rest[digits.len()..];
                                let mut parsed_col: Option<usize> = None;
                                let mut tail = after_line;
                                if let Some(after_col_colon) = tail.strip_prefix(':') {
                                    let col_digits: String = after_col_colon
                                        .chars()
                                        .take_while(|c| c.is_ascii_digit())
                                        .collect();
                                    if !col_digits.is_empty() {
                                        parsed_col = col_digits.parse::<usize>().ok();
                                        tail = &after_col_colon[col_digits.len()..];
                                    }
                                }
                                let col_ok = match (parsed_col, e.rs_col, e.rs_end_col) {
                                    (Some(pc), Some(sc), Some(ec)) => pc >= sc && pc <= ec,
                                    _ => true,
                                };
                                if col_ok || matched_span.is_none() {
                                    matched_span = Some((
                                        idx,
                                        0,
                                        e.sr_file.clone(),
                                        e.sr_line,
                                        e.sr_col,
                                        tail,
                                    ));
                                    if col_ok && parsed_col.is_some() && e.rs_col.is_some() {
                                        current = format!(
                                            "{}{}:{}:{}{tail}",
                                            &current[..idx],
                                            e.sr_file,
                                            e.sr_line,
                                            e.sr_col
                                        );
                                        matched_span = None;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if matched_span.is_none() && current != line {
                break;
            }
        }
        if let Some((idx, _, sr_file, sr_line, sr_col, tail)) = matched_span {
            current = format!(
                "{}{}:{}:{}{tail}",
                &current[..idx],
                sr_file,
                sr_line,
                sr_col
            );
        }
        out_lines.push(current);
    }
    let mut joined = out_lines.join("\n");
    if log_text.ends_with('\n') && !joined.ends_with('\n') {
        joined.push('\n');
    }
    Ok(joined)
}

/// Checks a `.rs` file through `rs -> sr -> rs -> rustc --emit=metadata`.
pub fn roundtrip_check_file(rs_path: &Path) -> Result<(), String> {
    let rust_src = fs::read_to_string(rs_path)
        .map_err(|e| format!("failed to read '{}': {e}", rs_path.display()))?;
    let sr_code = convert_rust_to_simplerust(&rust_src)?;
    let sr_name = rs_path.with_extension("sr").display().to_string();
    let sr_file = SourceFile::new(&sr_name, &sr_code);
    let compiled = compile_source(&sr_name, &sr_code)?;

    let temp_rs = TempFile::new("roundtrip_src", "rs");
    let temp_rmeta = TempFile::new("roundtrip_meta", "rmeta");
    fs::write(&temp_rs.path, &compiled.rust_code)
        .map_err(|e| format!("failed to write temp Rust roundtrip file: {e}"))?;

    let mut cmd = Command::new("rustc");
    cmd.arg("--edition=2021");
    if !compiled.rust_code.contains("fn main(") {
        cmd.arg("--crate-type=lib");
    }
    cmd.arg("--emit=metadata")
        .arg(&temp_rs.path)
        .arg("-o")
        .arg(&temp_rmeta.path);

    let output = cmd
        .output()
        .map_err(|e| format!("failed to invoke rustc for roundtrip-check: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(remap_rustc_diagnostics(
            &stderr,
            &temp_rs.path,
            &sr_name,
            &sr_file,
            &compiled.source_map,
        ));
    }
    Ok(())
}

/// Result of exporting a SimpleRust project into a standalone Cargo/Rust crate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EjectReport {
    pub transpiled: usize,
    pub files: Vec<PathBuf>,
    pub formatted_with_rustfmt: bool,
}

/// Ejects a SimpleRust project into a zero-lock-in, standalone Rust/Cargo crate (emits sourcemap).
pub fn eject_project(
    src_dir: &Path,
    dst_dir: &Path,
    run_rustfmt: bool,
) -> Result<EjectReport, String> {
    eject_project_with_opts(src_dir, dst_dir, run_rustfmt, true)
}

/// Ejects a SimpleRust project or workspace into a zero-lock-in, standalone Rust/Cargo project.
pub fn eject_project_with_opts(
    src_dir: &Path,
    dst_dir: &Path,
    run_rustfmt: bool,
    emit_sourcemap: bool,
) -> Result<EjectReport, String> {
    if !src_dir.is_dir() {
        return Err(format!("'{}' is not a directory", src_dir.display()));
    }
    let canonical_src = fs::canonicalize(src_dir)
        .map_err(|e| format!("failed to resolve '{}': {e}", src_dir.display()))?;
    fs::create_dir_all(dst_dir)
        .map_err(|e| format!("failed to create '{}': {e}", dst_dir.display()))?;
    let canonical_dst = fs::canonicalize(dst_dir)
        .map_err(|e| format!("failed to resolve '{}': {e}", dst_dir.display()))?;
    if canonical_dst == canonical_src {
        return Err("destination directory cannot be the same as source directory".to_string());
    }

    let fallback_name = sanitize_crate_name(
        src_dir
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("simplerust_ejected"),
    );

    let manifest_path = src_dir.join("simplerust.toml");
    let manifest_src = if manifest_path.is_file() {
        Some(
            fs::read_to_string(&manifest_path)
                .map_err(|e| format!("failed to read '{}': {e}", manifest_path.display()))?,
        )
    } else {
        None
    };

    let workspace_members = manifest_src
        .as_deref()
        .map(|s| parse_toml_string_array(s, "workspace", "members"))
        .unwrap_or_default();

    let mut report = EjectReport {
        transpiled: 0,
        files: Vec::new(),
        formatted_with_rustfmt: false,
    };
    let mut mappings = Vec::new();
    let mut fmt_edition = "2021".to_string();

    if !workspace_members.is_empty() {
        let ws_raw = manifest_src.as_deref().unwrap_or("");
        let ws_sections = extract_toml_tables(ws_raw, &["workspace", "profile", "patch"]);
        let rewritten_ws = rewrite_toml_dependency_paths(
            &ws_sections,
            src_dir,
            &canonical_src,
            dst_dir,
            &canonical_dst,
        );
        let mut root_cargo_toml = if rewritten_ws.trim().is_empty() {
            let quoted: Vec<String> = workspace_members
                .iter()
                .map(|m| format!("\"{m}\""))
                .collect();
            format!(
                "[workspace]\nresolver = \"2\"\nmembers = [{}]\n",
                quoted.join(", ")
            )
        } else {
            rewritten_ws
        };
        if !root_cargo_toml.ends_with('\n') {
            root_cargo_toml.push('\n');
        }
        fs::write(dst_dir.join("Cargo.toml"), root_cargo_toml)
            .map_err(|e| format!("failed to write workspace Cargo.toml: {e}"))?;

        for member in &workspace_members {
            validate_workspace_member_path(member)?;
            let m_src = src_dir.join(member);
            let m_dst = dst_dir.join(member);
            if !m_src.is_dir() {
                return Err(format!(
                    "workspace member '{}' directory '{}' not found",
                    member,
                    m_src.display()
                ));
            }
            if m_src.join("simplerust.toml").is_file() {
                let m_manifest = fs::read_to_string(m_src.join("simplerust.toml"))
                    .map_err(|e| format!("failed to read member manifest: {e}"))?;
                let mut visited_dirs = HashSet::new();
                eject_walk(
                    &m_src,
                    &m_src,
                    &m_dst,
                    Some(&canonical_dst),
                    &mut visited_dirs,
                    &mut report,
                    &mut mappings,
                )?;
                let m_fallback = sanitize_crate_name(
                    m_src
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("simplerust_member"),
                );
                let root_main =
                    !m_dst.join("src").join("main.rs").exists() && m_dst.join("main.rs").exists();
                let root_lib =
                    !m_dst.join("src").join("lib.rs").exists() && m_dst.join("lib.rs").exists();
                let (m_toml, _name, m_ed) = generate_cargo_toml(
                    Some(&m_manifest),
                    &m_fallback,
                    false,
                    &m_src,
                    &canonical_src,
                    &m_dst,
                    &canonical_dst,
                    root_main,
                    root_lib,
                )?;
                fmt_edition = m_ed;
                fs::write(m_dst.join("Cargo.toml"), m_toml)
                    .map_err(|e| format!("failed to write member Cargo.toml: {e}"))?;
            } else if m_src.join("Cargo.toml").is_file() {
                let mut copied_dirs = Vec::new();
                copy_rust_crate_dir(
                    &m_src,
                    &m_dst,
                    &m_src,
                    &canonical_src,
                    &m_dst,
                    &canonical_dst,
                    &mut copied_dirs,
                )?;
            } else {
                return Err(format!(
                    "workspace member '{}' has neither simplerust.toml nor Cargo.toml",
                    member
                ));
            }
        }
    } else {
        let mut visited_dirs = HashSet::new();
        eject_walk(
            src_dir,
            src_dir,
            dst_dir,
            Some(&canonical_dst),
            &mut visited_dirs,
            &mut report,
            &mut mappings,
        )?;
        let root_main =
            !dst_dir.join("src").join("main.rs").exists() && dst_dir.join("main.rs").exists();
        let root_lib =
            !dst_dir.join("src").join("lib.rs").exists() && dst_dir.join("lib.rs").exists();
        let (cargo_toml, _pkg_name, pkg_edition) = generate_cargo_toml(
            manifest_src.as_deref(),
            &fallback_name,
            true,
            src_dir,
            &canonical_src,
            dst_dir,
            &canonical_dst,
            root_main,
            root_lib,
        )?;
        fmt_edition = pkg_edition;
        fs::write(dst_dir.join("Cargo.toml"), cargo_toml)
            .map_err(|e| format!("failed to write Cargo.toml: {e}"))?;
    }

    if emit_sourcemap && !mappings.is_empty() {
        let sm_json = serialize_transpiled_sourcemap(&mappings);
        fs::write(dst_dir.join(".simplerust-sourcemap.json"), sm_json)
            .map_err(|e| format!("failed to write .simplerust-sourcemap.json: {e}"))?;
    }

    let gitignore_dst = dst_dir.join(".gitignore");
    if !gitignore_dst.exists() {
        fs::write(&gitignore_dst, "/target\n**/*.rs.bk\n")
            .map_err(|e| format!("failed to write .gitignore: {e}"))?;
    }

    if run_rustfmt && !report.files.is_empty() {
        if let Ok(output) = Command::new("rustfmt")
            .arg(format!("--edition={fmt_edition}"))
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
    mappings: &mut Vec<TranspiledFile>,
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
            eject_walk(
                root,
                &path,
                dst_root,
                canonical_dst,
                visited_dirs,
                report,
                mappings,
            )?;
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
                let sr_name = path.display().to_string();
                let sr_file = SourceFile::new(&sr_name, &src);
                let compiled = compile_source(&sr_name, &src)?;
                fs::write(&dst_path, &compiled.rust_code)
                    .map_err(|e| format!("failed to write '{}': {e}", dst_path.display()))?;
                mappings.push(TranspiledFile {
                    rs_path: dst_path.clone(),
                    sr_name,
                    sr_file,
                    source_map: compiled.source_map,
                });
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
