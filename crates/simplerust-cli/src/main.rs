use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use simplerust_cli::{
    benchmark_pair, build_cargo_project_with_opts, build_file, build_file_with_debug_map,
    check_file, convert_file, eject_project_with_opts, format_file, lsp, migrate_dir, new_project,
    resolve_sr_breakpoint, review_files, review_git_with_format, roundtrip_check_file, run_file,
    symbolize_text, test_file, transpile_file_with_sourcemap,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_help() {
    println!(
        "\
simplerust {VERSION} — Rust's power. Python's readability.

USAGE:
    simplerust <COMMAND> [OPTIONS]

COMMANDS:
    transpile <file.sr> [-o <out.rs>] [--emit-sourcemap <map.json>]
                                                 Lower SimpleRust to Rust source
    check <file.sr>                              Type-check and borrow-check via rustc
    build <file.sr> [-o <out>] [--release] [--debug-map <map.json>]
                                                 Build native executable (with optional DWARF + sourcemap)
    bp <sourcemap.json> <file.sr>:<line>         Resolve .sr line to Rust/LLDB breakpoint
    run <file.sr> [--release] [-- <args>...]     Build and run executable
    test <file.sr>                               Compile and run @test functions
    cargo-build [dir] [--release] [--online]     Generate Cargo workspace/package and build
    new <project_name>                           Scaffold a new SimpleRust project
    convert <file.rs> [-o <out.sr>]              Convert Rust subset to SimpleRust
    migrate <src_dir> -o <dst_dir>               Recursively convert .rs files to .sr
    review <file.rs> [<new.rs>] | --git [<rev>] [--format diff|markdown|sarif]
                                                 Render .rs file/diff/commit in SimpleRust
    eject <src_dir> -o <dst_dir> [--no-fmt] [--no-sourcemap]
                                                 Export standalone Rust/Cargo project
    symbolize <sourcemap.json> [<log_file>]      Remap Rust backtraces/logs to .sr lines
    roundtrip-check <file.rs>                    Verify rs -> sr -> rs via rustc
    format [--check] <file.sr>                   Format SimpleRust source canonically
    benchmark <file.sr> <ref.rs> [--runs N]      Benchmark SimpleRust against reference Rust
    lsp                                          Start Language Server Protocol over stdio
    --help, -h                                   Show this help message
    --version, -V                                Show version"
    );
}

fn default_bin_path(input: &Path) -> PathBuf {
    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("a");
    PathBuf::from(format!("{stem}.out"))
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "--help" | "-h" | "help") {
        print_help();
        return ExitCode::SUCCESS;
    }
    if matches!(args[0].as_str(), "--version" | "-V") {
        println!("simplerust {VERSION}");
        return ExitCode::SUCCESS;
    }

    match args[0].as_str() {
        "transpile" => {
            if args.len() < 2 {
                eprintln!("error: missing input file for 'transpile'");
                return ExitCode::FAILURE;
            }
            let input = Path::new(&args[1]);
            let mut out: Option<&Path> = None;
            let mut sourcemap_out: Option<&Path> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" if i + 1 < args.len() => {
                        out = Some(Path::new(&args[i + 1]));
                        i += 2;
                    }
                    "-o" => {
                        eprintln!("error: missing output path after '-o'");
                        return ExitCode::FAILURE;
                    }
                    "--emit-sourcemap" if i + 1 < args.len() => {
                        sourcemap_out = Some(Path::new(&args[i + 1]));
                        i += 2;
                    }
                    "--emit-sourcemap" => {
                        eprintln!("error: missing output path after '--emit-sourcemap'");
                        return ExitCode::FAILURE;
                    }
                    other => {
                        eprintln!("error: unknown option '{other}'");
                        return ExitCode::FAILURE;
                    }
                }
            }
            match transpile_file_with_sourcemap(input, out, sourcemap_out) {
                Ok(rust_code) => {
                    if out.is_none() {
                        print!("{rust_code}");
                    }
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::FAILURE
                }
            }
        }
        "check" => {
            if args.len() != 2 {
                eprintln!("error: usage: simplerust check <file.sr>");
                return ExitCode::FAILURE;
            }
            match check_file(Path::new(&args[1])) {
                Ok(()) => {
                    println!("check passed: {}", args[1]);
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::FAILURE
                }
            }
        }
        "build" => {
            if args.len() < 2 {
                eprintln!("error: missing input file for 'build'");
                return ExitCode::FAILURE;
            }
            let input = Path::new(&args[1]);
            let mut out: Option<PathBuf> = None;
            let mut release = false;
            let mut debug_map: Option<PathBuf> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" if i + 1 < args.len() => {
                        out = Some(PathBuf::from(&args[i + 1]));
                        i += 2;
                    }
                    "-o" => {
                        eprintln!("error: missing output path after '-o'");
                        return ExitCode::FAILURE;
                    }
                    "--debug-map" if i + 1 < args.len() => {
                        debug_map = Some(PathBuf::from(&args[i + 1]));
                        i += 2;
                    }
                    "--debug-map" => {
                        eprintln!("error: missing sourcemap path after '--debug-map'");
                        return ExitCode::FAILURE;
                    }
                    "--release" => {
                        release = true;
                        i += 1;
                    }
                    other => {
                        eprintln!("error: unknown option '{other}'");
                        return ExitCode::FAILURE;
                    }
                }
            }
            let out_bin = out.unwrap_or_else(|| default_bin_path(input));
            let res = if let Some(ref map_path) = debug_map {
                let rs_out = out_bin.with_extension("rs");
                build_file_with_debug_map(input, &out_bin, release, &rs_out, map_path)
            } else {
                build_file(input, &out_bin, release)
            };
            match res {
                Ok(()) => {
                    println!("built: {}", out_bin.display());
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::FAILURE
                }
            }
        }
        "bp" => {
            if args.len() != 3 {
                eprintln!("error: usage: simplerust bp <sourcemap.json> <file.sr>:<line>");
                return ExitCode::FAILURE;
            }
            let Some((sr_file, line_s)) = args[2].rsplit_once(':') else {
                eprintln!("error: breakpoint target must be <file.sr>:<line>");
                return ExitCode::FAILURE;
            };
            let Ok(sr_line) = line_s.parse::<usize>() else {
                eprintln!("error: invalid line number '{line_s}'");
                return ExitCode::FAILURE;
            };
            let sm_json = match fs::read_to_string(&args[1]) {
                Ok(s) => s,
                Err(err) => {
                    eprintln!("error: failed to read '{}': {err}", args[1]);
                    return ExitCode::FAILURE;
                }
            };
            match resolve_sr_breakpoint(&sm_json, sr_file, sr_line) {
                Ok((rs_file, rs_line)) => {
                    println!("{rs_file}:{rs_line}");
                    println!("breakpoint set --file {rs_file} --line {rs_line}");
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        "run" => {
            if args.len() < 2 {
                eprintln!("error: missing input file for 'run'");
                return ExitCode::FAILURE;
            }
            let input = Path::new(&args[1]);
            let mut release = false;
            let mut passthrough = Vec::new();
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--release" => {
                        release = true;
                        i += 1;
                    }
                    "--" => {
                        passthrough.extend_from_slice(&args[i + 1..]);
                        break;
                    }
                    other => {
                        eprintln!("error: unknown option '{other}'");
                        return ExitCode::FAILURE;
                    }
                }
            }
            match run_file(input, release, &passthrough) {
                Ok(output) => {
                    let _ = io::stdout().write_all(&output.stdout);
                    let _ = io::stderr().write_all(&output.stderr);
                    match output.status.code() {
                        Some(0) => ExitCode::SUCCESS,
                        Some(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
                        None => ExitCode::FAILURE,
                    }
                }
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::FAILURE
                }
            }
        }
        "test" => {
            if args.len() != 2 {
                eprintln!("error: usage: simplerust test <file.sr>");
                return ExitCode::FAILURE;
            }
            match test_file(Path::new(&args[1])) {
                Ok(output) => {
                    let _ = io::stdout().write_all(&output.stdout);
                    let _ = io::stderr().write_all(&output.stderr);
                    if output.status.success() {
                        ExitCode::SUCCESS
                    } else {
                        ExitCode::FAILURE
                    }
                }
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::FAILURE
                }
            }
        }
        "cargo-build" => {
            let mut dir: Option<&Path> = None;
            let mut release = false;
            let mut online = false;
            for arg in args.iter().skip(1) {
                if arg == "--release" {
                    release = true;
                } else if arg == "--online" {
                    online = true;
                } else if arg.starts_with('-') {
                    eprintln!("error: unknown option '{arg}'");
                    return ExitCode::FAILURE;
                } else if dir.is_some() {
                    eprintln!("error: unexpected argument '{arg}'");
                    return ExitCode::FAILURE;
                } else {
                    dir = Some(Path::new(arg));
                }
            }
            match build_cargo_project_with_opts(
                dir.unwrap_or_else(|| Path::new(".")),
                release,
                online,
            ) {
                Ok(bin) => {
                    println!("cargo built: {}", bin.display());
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::FAILURE
                }
            }
        }
        "new" => {
            if args.len() != 2 {
                eprintln!("error: usage: simplerust new <project_name>");
                return ExitCode::FAILURE;
            }
            match new_project(Path::new("."), &args[1]) {
                Ok(dir) => {
                    println!("created SimpleRust project at '{}'", dir.display());
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        "convert" => {
            if args.len() < 2 {
                eprintln!("error: missing input file for 'convert'");
                return ExitCode::FAILURE;
            }
            let input = Path::new(&args[1]);
            let mut out: Option<&Path> = None;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" if i + 1 < args.len() => {
                        out = Some(Path::new(&args[i + 1]));
                        i += 2;
                    }
                    "-o" => {
                        eprintln!("error: missing output path after '-o'");
                        return ExitCode::FAILURE;
                    }
                    other => {
                        eprintln!("error: unknown option '{other}'");
                        return ExitCode::FAILURE;
                    }
                }
            }
            match convert_file(input, out) {
                Ok(sr) => {
                    if out.is_none() {
                        print!("{sr}");
                    }
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        "migrate" => {
            if args.len() != 4 || args[2] != "-o" {
                eprintln!("error: usage: simplerust migrate <src_dir> -o <dst_dir>");
                return ExitCode::FAILURE;
            }
            match migrate_dir(Path::new(&args[1]), Path::new(&args[3])) {
                Ok(report) => {
                    println!(
                        "migrated {} file(s) ({} failed)",
                        report.converted,
                        report.failed.len()
                    );
                    if report.failed.is_empty() {
                        ExitCode::SUCCESS
                    } else {
                        for (path, err) in &report.failed {
                            eprintln!("failed {}: {err}", path.display());
                        }
                        ExitCode::FAILURE
                    }
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        "review" => {
            if args.len() >= 2 && args[1] == "--git" {
                let mut rev_range: Option<&str> = None;
                let mut format = "diff";
                let mut i = 2;
                while i < args.len() {
                    if args[i] == "--format" {
                        if i + 1 >= args.len() {
                            eprintln!("error: missing format after '--format'");
                            return ExitCode::FAILURE;
                        }
                        format = args[i + 1].as_str();
                        i += 2;
                    } else if args[i].starts_with('-') || rev_range.is_some() {
                        eprintln!(
                            "error: usage: simplerust review --git [<rev-range>] [--format diff|markdown|sarif]"
                        );
                        return ExitCode::FAILURE;
                    } else {
                        rev_range = Some(args[i].as_str());
                        i += 1;
                    }
                }
                match review_git_with_format(Path::new("."), rev_range, format) {
                    Ok(rendered) => {
                        print!("{rendered}");
                        ExitCode::SUCCESS
                    }
                    Err(err) => {
                        eprintln!("error: {err}");
                        ExitCode::FAILURE
                    }
                }
            } else {
                if args.len() < 2 || args.len() > 3 {
                    eprintln!("error: usage: simplerust review <file.rs> [<new.rs>]");
                    return ExitCode::FAILURE;
                }
                let first = Path::new(&args[1]);
                let second = args.get(2).map(Path::new);
                match review_files(first, second) {
                    Ok(rendered) => {
                        print!("{rendered}");
                        ExitCode::SUCCESS
                    }
                    Err(err) => {
                        eprintln!("error: {err}");
                        ExitCode::FAILURE
                    }
                }
            }
        }
        "eject" => {
            if args.len() < 4 || args[2] != "-o" {
                eprintln!(
                    "error: usage: simplerust eject <src_dir> -o <dst_dir> [--no-fmt] [--no-sourcemap]"
                );
                return ExitCode::FAILURE;
            }
            let mut run_rustfmt = true;
            let mut emit_sourcemap = true;
            for flag in args.iter().skip(4) {
                if flag == "--no-fmt" {
                    run_rustfmt = false;
                } else if flag == "--no-sourcemap" {
                    emit_sourcemap = false;
                } else {
                    eprintln!("error: unknown option '{flag}'");
                    return ExitCode::FAILURE;
                }
            }
            match eject_project_with_opts(
                Path::new(&args[1]),
                Path::new(&args[3]),
                run_rustfmt,
                emit_sourcemap,
            ) {
                Ok(report) => {
                    println!(
                        "ejected {} Rust file(s) to '{}' (rustfmt: {})",
                        report.transpiled,
                        args[3],
                        if report.formatted_with_rustfmt {
                            "applied"
                        } else {
                            "skipped"
                        }
                    );
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        "symbolize" => {
            if args.len() < 2 || args.len() > 3 {
                eprintln!("error: usage: simplerust symbolize <sourcemap.json> [<log_file>]");
                return ExitCode::FAILURE;
            }
            let map_json = match fs::read_to_string(&args[1]) {
                Ok(s) => s,
                Err(err) => {
                    eprintln!("error: failed to read '{}': {err}", args[1]);
                    return ExitCode::FAILURE;
                }
            };
            let log_text = if let Some(log_path) = args.get(2) {
                match fs::read_to_string(log_path) {
                    Ok(s) => s,
                    Err(err) => {
                        eprintln!("error: failed to read '{log_path}': {err}");
                        return ExitCode::FAILURE;
                    }
                }
            } else {
                let mut buf = String::new();
                if let Err(err) = io::stdin().read_to_string(&mut buf) {
                    eprintln!("error: failed to read stdin: {err}");
                    return ExitCode::FAILURE;
                }
                buf
            };
            match symbolize_text(&log_text, &map_json) {
                Ok(out) => {
                    print!("{out}");
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        "roundtrip-check" => {
            if args.len() != 2 {
                eprintln!("error: usage: simplerust roundtrip-check <file.rs>");
                return ExitCode::FAILURE;
            }
            match roundtrip_check_file(Path::new(&args[1])) {
                Ok(()) => {
                    println!("roundtrip-check passed: {}", args[1]);
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::FAILURE
                }
            }
        }
        "format" => {
            let mut check_only = false;
            let mut file_arg: Option<&str> = None;
            for arg in args.iter().skip(1) {
                if arg == "--check" {
                    check_only = true;
                } else if arg.starts_with('-') {
                    eprintln!("error: unknown option '{arg}'");
                    return ExitCode::FAILURE;
                } else if file_arg.is_some() {
                    eprintln!("error: unexpected argument '{arg}'");
                    return ExitCode::FAILURE;
                } else {
                    file_arg = Some(arg);
                }
            }
            let Some(path) = file_arg else {
                eprintln!("error: usage: simplerust format [--check] <file.sr>");
                return ExitCode::FAILURE;
            };
            match format_file(Path::new(path), check_only) {
                Ok(changed) => {
                    if check_only && changed {
                        eprintln!("formatting check failed: {path}");
                        ExitCode::FAILURE
                    } else {
                        if !check_only && changed {
                            println!("formatted: {path}");
                        }
                        ExitCode::SUCCESS
                    }
                }
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::FAILURE
                }
            }
        }
        "benchmark" => {
            if args.len() < 3 {
                eprintln!("error: usage: simplerust benchmark <file.sr> <ref.rs> [--runs N]");
                return ExitCode::FAILURE;
            }
            let mut runs = 5usize;
            let mut i = 3;
            while i < args.len() {
                if args[i] == "--runs" {
                    if i + 1 >= args.len() {
                        eprintln!("error: missing run count after '--runs'");
                        return ExitCode::FAILURE;
                    }
                    match args[i + 1].parse::<usize>() {
                        Ok(n) if (1..=10_000).contains(&n) => runs = n,
                        _ => {
                            eprintln!("error: '--runs' requires an integer between 1 and 10000");
                            return ExitCode::FAILURE;
                        }
                    }
                    i += 2;
                } else {
                    eprintln!("error: unknown option '{}'", args[i]);
                    return ExitCode::FAILURE;
                }
            }
            match benchmark_pair(Path::new(&args[1]), Path::new(&args[2]), runs) {
                Ok(r) => {
                    let mut sr_sorted = r.sr_runs_ms.clone();
                    let mut rs_sorted = r.rs_runs_ms.clone();
                    sr_sorted.sort_by(|a, b| a.total_cmp(b));
                    rs_sorted.sort_by(|a, b| a.total_cmp(b));
                    let sr_med = sr_sorted[sr_sorted.len() / 2];
                    let rs_med = rs_sorted[rs_sorted.len() / 2];
                    let sr_mean = r.sr_runs_ms.iter().sum::<f64>() / r.sr_runs_ms.len() as f64;
                    let rs_mean = r.rs_runs_ms.iter().sum::<f64>() / r.rs_runs_ms.len() as f64;
                    println!(
                        "compile_ms: sr={:.2} rs={:.2}\nruntime_median_ms: sr={:.2} rs={:.2}\nruntime_mean_ms: sr={:.2} rs={:.2}\nsize_bytes: sr={} rs={}\nsr_runs_ms: {:?}\nrs_runs_ms: {:?}",
                        r.sr_compile_ms,
                        r.rs_compile_ms,
                        sr_med,
                        rs_med,
                        sr_mean,
                        rs_mean,
                        r.sr_size_bytes,
                        r.rs_size_bytes,
                        r.sr_runs_ms,
                        r.rs_runs_ms
                    );
                    ExitCode::SUCCESS
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        "lsp" => {
            if args.len() != 1 {
                eprintln!("error: usage: simplerust lsp");
                return ExitCode::FAILURE;
            }
            match lsp::serve_stdio_checked() {
                Ok(true) => ExitCode::SUCCESS,
                Ok(false) => ExitCode::from(1),
                Err(err) => {
                    eprintln!("lsp error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        other => {
            eprintln!("error: unknown command '{other}'");
            print_help();
            ExitCode::FAILURE
        }
    }
}
