use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use simplerust_codegen::{generate, CodegenOutput, SourceMap};
use simplerust_diagnostics::SourceFile;
use simplerust_lexer::lex;
use simplerust_parser::parse;
use simplerust_reverse::convert_rust_to_simplerust;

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

/// Compiles SimpleRust source code into Rust code + a line-level SourceMap.
pub fn compile_source(name: &str, source: &str) -> Result<CodegenOutput, String> {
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
    Ok(generate(&program))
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
    let gitignore = "/target\n*.out\n";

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
