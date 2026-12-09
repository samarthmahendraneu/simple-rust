//! Rust-to-SimpleRust reverse transpiler and repository migration tooling.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationReport {
    pub converted: usize,
    pub files: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
}

/// Recursively converts all `.rs` files in `src_dir` into `.sr` files in `dst_dir`.
pub fn migrate_directory(src_dir: &Path, dst_dir: &Path) -> Result<MigrationReport, String> {
    if !src_dir.is_dir() {
        return Err(format!("'{}' is not a directory", src_dir.display()));
    }
    let mut report = MigrationReport {
        converted: 0,
        files: Vec::new(),
        failed: Vec::new(),
    };
    migrate_walk(src_dir, src_dir, dst_dir, &mut report)?;
    Ok(report)
}

fn migrate_walk(
    root: &Path,
    current: &Path,
    dst_root: &Path,
    report: &mut MigrationReport,
) -> Result<(), String> {
    let mut entries: Vec<PathBuf> = fs::read_dir(current)
        .map_err(|e| format!("failed to read '{}': {e}", current.display()))?
        .filter_map(|e| e.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();

    for path in entries {
        if path.is_dir() {
            if path.file_name().and_then(|s| s.to_str()) == Some("target") {
                continue;
            }
            migrate_walk(root, &path, dst_root, report)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let rel = path.strip_prefix(root).unwrap_or(&path);
            let dst_path = dst_root.join(rel).with_extension("sr");
            if let Some(parent) = dst_path.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create '{}': {e}", parent.display()))?;
            }
            let src = fs::read_to_string(&path)
                .map_err(|e| format!("failed to read '{}': {e}", path.display()))?;
            match convert_rust_to_simplerust(&src) {
                Ok(sr) => {
                    fs::write(&dst_path, sr)
                        .map_err(|e| format!("failed to write '{}': {e}", dst_path.display()))?;
                    report.converted += 1;
                    report.files.push(dst_path);
                }
                Err(err) => {
                    report.failed.push((path, err));
                }
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BlockKind {
    Normal,
    Struct,
    Enum,
    Match,
}

/// Converts a supported subset of Rust source code into SimpleRust.
pub fn convert_rust_to_simplerust(rust_src: &str) -> Result<String, String> {
    let mut out = Vec::new();
    let mut stack: Vec<BlockKind> = Vec::new();

    for raw_line in rust_src.lines() {
        let trimmed = raw_line.trim();
        let indent = stack.len();

        if trimmed.is_empty() {
            out.push(String::new());
            continue;
        }

        if let Some(doc) = trimmed.strip_prefix("///") {
            out.push(format!(
                "{}{}",
                "    ".repeat(indent),
                format_comment("##", doc)
            ));
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix("//") {
            out.push(format!(
                "{}{}",
                "    ".repeat(indent),
                format_comment("#", comment)
            ));
            continue;
        }

        if let Some(inner) = trimmed.strip_prefix("#[").and_then(|s| s.strip_suffix(']')) {
            out.push(format!("{}@{}", "    ".repeat(indent), inner.trim()));
            continue;
        }

        if trimmed == "}" || trimmed == "}," {
            stack.pop();
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("} else if ") {
            stack.pop();
            let cond = rest.trim_end_matches('{').trim();
            let conv_cond = convert_expr_tokens(cond);
            out.push(format!("{}elif {conv_cond}:", "    ".repeat(stack.len())));
            stack.push(BlockKind::Normal);
            continue;
        }
        if trimmed == "} else {" || trimmed == "} else" {
            stack.pop();
            out.push(format!("{}else:", "    ".repeat(stack.len())));
            stack.push(BlockKind::Normal);
            continue;
        }

        let current_block = stack.last().copied().unwrap_or(BlockKind::Normal);

        // Inside struct / enum declarations
        if current_block == BlockKind::Struct {
            let field_line = trimmed.trim_end_matches(',');
            if let Some((fname, fty)) = field_line.split_once(':') {
                let fname_clean = if let Some(pub_f) = fname.trim().strip_prefix("pub ") {
                    format!("public {}", pub_f.trim())
                } else {
                    fname.trim().to_string()
                };
                out.push(format!(
                    "{}{fname_clean}: {}",
                    "    ".repeat(indent),
                    convert_type_expr(fty.trim())
                ));
                continue;
            }
        }
        if current_block == BlockKind::Enum {
            let var_line = trimmed.trim_end_matches(',');
            if let Some(open) = var_line.find('(') {
                if let Some(close) = var_line.rfind(')') {
                    let vname = var_line[..open].trim();
                    let inner_types: Vec<String> = var_line[open + 1..close]
                        .split(',')
                        .map(|t| convert_type_expr(t.trim()))
                        .collect();
                    out.push(format!(
                        "{}{vname}({})",
                        "    ".repeat(indent),
                        inner_types.join(", ")
                    ));
                    continue;
                }
            } else {
                out.push(format!("{}{var_line}", "    ".repeat(indent)));
                continue;
            }
        }

        // Inside match block
        if current_block == BlockKind::Match {
            if let Some((pat_raw, rhs_raw)) = trimmed.split_once("=>") {
                let pat = convert_pattern_tokens(pat_raw.trim());
                let rhs = rhs_raw.trim();
                if rhs == "{" {
                    out.push(format!("{}case {pat}:", "    ".repeat(indent)));
                    stack.push(BlockKind::Normal);
                    continue;
                }
                let body_stmt = rhs.trim_end_matches(',').trim_end_matches(';').trim();
                out.push(format!("{}case {pat}:", "    ".repeat(indent)));
                out.push(format!(
                    "{}{}",
                    "    ".repeat(indent + 1),
                    convert_statement_or_header(body_stmt, false)?
                ));
                continue;
            }
        }

        let opens_block = trimmed.ends_with('{');
        let mut line = if opens_block {
            trimmed[..trimmed.len() - 1].trim_end().to_string()
        } else {
            trimmed.to_string()
        };
        if line.ends_with(';') {
            line.pop();
            line = line.trim_end().to_string();
        }

        let converted = convert_statement_or_header(&line, opens_block)?;
        out.push(format!("{}{}", "    ".repeat(indent), converted));
        if opens_block {
            let kind = if line.starts_with("struct ") || line.starts_with("pub struct ") {
                BlockKind::Struct
            } else if line.starts_with("enum ") || line.starts_with("pub enum ") {
                BlockKind::Enum
            } else if line.starts_with("match ") {
                BlockKind::Match
            } else {
                BlockKind::Normal
            };
            stack.push(kind);
        }
    }

    if !stack.is_empty() {
        return Err(format!(
            "unbalanced braces in Rust input (remaining depth {})",
            stack.len()
        ));
    }

    Ok(out.join("\n") + "\n")
}

fn format_comment(prefix: &str, body: &str) -> String {
    let clean = body.trim_start();
    if clean.is_empty() {
        prefix.to_string()
    } else {
        format!("{prefix} {clean}")
    }
}

fn convert_pattern_tokens(pat: &str) -> String {
    pat.replace("::", ".")
}

fn convert_statement_or_header(line: &str, opens_block: bool) -> Result<String, String> {
    if let Some(rest) = line.strip_prefix("use ") {
        return Ok(convert_use(rest));
    }

    if let Some(rest) = line.strip_prefix("pub mod ") {
        return Ok(format!("public module {}", rest.trim()));
    }
    if let Some(rest) = line.strip_prefix("mod ") {
        return Ok(format!("module {}", rest.trim()));
    }

    if line.starts_with("pub struct ") || line.starts_with("struct ") {
        let converted = convert_generic_header(line.replacen("pub struct ", "public struct ", 1));
        return Ok(format!("{converted}:"));
    }
    if line.starts_with("pub enum ") || line.starts_with("enum ") {
        let converted = convert_generic_header(line.replacen("pub enum ", "public enum ", 1));
        return Ok(format!("{converted}:"));
    }
    if line.starts_with("pub trait ") || line.starts_with("trait ") {
        let converted = convert_generic_header(line.replacen("pub trait ", "public trait ", 1));
        return Ok(format!("{converted}:"));
    }
    if line.starts_with("impl") {
        let rest = line.replacen("impl", "implement", 1);
        let converted = convert_type_angles_outside_fn(&rest);
        return Ok(format!("{converted}:"));
    }

    if line.starts_with("pub async fn ")
        || line.starts_with("async fn ")
        || line.starts_with("pub fn ")
        || line.starts_with("fn ")
    {
        return Ok(convert_fn_header(line, opens_block));
    }

    if let Some(rest) = line.strip_prefix("match ") {
        return Ok(format!("match {}:", convert_expr_tokens(rest)));
    }

    if line == "unsafe" {
        return Ok("unsafe:".to_string());
    }

    if let Some(rest) = line.strip_prefix("if ") {
        let cond = convert_expr_tokens(rest);
        return Ok(if opens_block {
            format!("if {cond}:")
        } else {
            format!("if {cond}")
        });
    }

    if let Some(rest) = line.strip_prefix("while ") {
        let cond = convert_expr_tokens(rest);
        return Ok(format!("while {cond}:"));
    }

    if line == "loop" {
        return Ok("loop:".to_string());
    }

    if let Some(rest) = line.strip_prefix("for ") {
        if let Some((pat, iter)) = rest.split_once(" in ") {
            let clean_pat = pat.trim().replace("&mut ", "").replace('&', "");
            let clean_iter = convert_expr_tokens(iter.trim());
            return Ok(format!("for {clean_pat} in {clean_iter}:"));
        }
    }

    if let Some(rest) = line.strip_prefix("let mut ") {
        return Ok(format!("let mutable {}", convert_let_rest(rest)));
    }
    if let Some(rest) = line.strip_prefix("let ") {
        return Ok(format!("let {}", convert_let_rest(rest)));
    }

    if let Some(rest) = line.strip_prefix("return ") {
        return Ok(format!("return {}", convert_expr_tokens(rest)));
    }

    Ok(convert_expr_tokens(line))
}

fn convert_generic_header(s: String) -> String {
    s.replace('<', "[")
        .replace('>', "]")
        .replace('\'', "lifetime ")
}

fn convert_type_angles_outside_fn(s: &str) -> String {
    convert_type_expr(s).replace("::", ".")
}

fn convert_use(rest: &str) -> String {
    let clean = rest.trim().replace("::", ".");
    if let Some(open) = clean.find('{') {
        if let Some(close) = clean.rfind('}') {
            let prefix = clean[..open].trim_end_matches('.');
            let items = clean[open + 1..close].trim();
            return format!("import {prefix}: {items}");
        }
    }
    format!("import {clean}")
}

fn convert_fn_header(line: &str, opens_block: bool) -> String {
    let mut rest = line.trim();
    let mut prefix = String::new();
    if let Some(r) = rest.strip_prefix("pub ") {
        prefix.push_str("public ");
        rest = r;
    }
    if let Some(r) = rest.strip_prefix("async ") {
        prefix.push_str("async ");
        rest = r;
    }
    if let Some(r) = rest.strip_prefix("fn ") {
        prefix.push_str("function ");
        rest = r;
    }

    let suffix = if opens_block { ":" } else { "" };
    if let Some(paren_start) = rest.find('(') {
        let name_and_gen = convert_generic_header(rest[..paren_start].trim().to_string());
        let after_name = &rest[paren_start + 1..];
        if let Some(paren_end) = find_matching_paren(after_name) {
            let params_raw = &after_name[..paren_end];
            let ret_raw = after_name[paren_end + 1..].trim();

            let params = convert_params(params_raw);
            let ret = if let Some(r) = ret_raw.strip_prefix("->") {
                format!(" -> {}", convert_type_expr(r.trim()))
            } else {
                String::new()
            };
            return format!("{prefix}{name_and_gen}({params}){ret}{suffix}");
        }
    }
    format!("{prefix}{rest}{suffix}")
}

fn find_matching_paren(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(idx);
                }
            }
            _ => {}
        }
    }
    None
}

fn convert_params(params_raw: &str) -> String {
    if params_raw.trim().is_empty() {
        return String::new();
    }
    params_raw
        .split(',')
        .map(|p| {
            let p = p.trim();
            if p == "&self" {
                return "borrow self".to_string();
            }
            if p == "&mut self" {
                return "borrow mutable self".to_string();
            }
            if let Some((lhs, rhs)) = p.split_once(':') {
                let lhs_conv = if let Some(name) = lhs.trim().strip_prefix("mut ") {
                    format!("mutable {}", name.trim())
                } else {
                    lhs.trim().to_string()
                };
                format!("{lhs_conv}: {}", convert_type_expr(rhs.trim()))
            } else {
                p.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn convert_let_rest(rest: &str) -> String {
    if let Some((lhs, rhs)) = rest.split_once('=') {
        let lhs_trim = lhs.trim();
        let rhs_conv = convert_expr_tokens(rhs.trim());
        if let Some((name, ty)) = lhs_trim.split_once(':') {
            format!(
                "{}: {} = {rhs_conv}",
                name.trim(),
                convert_type_expr(ty.trim())
            )
        } else {
            format!("{lhs_trim} = {rhs_conv}")
        }
    } else {
        convert_expr_tokens(rest)
    }
}

fn convert_type_expr(ty: &str) -> String {
    let mut t = ty.trim();
    let mut prefixes = Vec::new();
    for _ in 0..64 {
        if let Some(rest) = t.strip_prefix("&'") {
            if let Some((lt, after_lt)) = rest.split_once(' ') {
                let after_lt = after_lt.trim_start();
                if let Some(inner) = after_lt.strip_prefix("mut ") {
                    prefixes.push(format!("borrow lifetime {lt} mutable "));
                    t = inner.trim();
                    continue;
                }
                prefixes.push(format!("borrow lifetime {lt} "));
                t = after_lt;
                continue;
            }
        }
        if let Some(rest) = t.strip_prefix("&mut ") {
            prefixes.push("borrow mutable ".to_string());
            t = rest.trim();
            continue;
        }
        if let Some(rest) = t.strip_prefix('&') {
            prefixes.push("borrow ".to_string());
            t = rest.trim();
            continue;
        }
        if let Some(rest) = t.strip_prefix("dyn ") {
            prefixes.push("dynamic ".to_string());
            t = rest.trim();
            continue;
        }
        break;
    }

    let mut out = t
        .replace("Vec<", "Vector[")
        .replace("HashMap<", "HashMap[")
        .replace("Option<", "Option[")
        .replace("Result<", "Result[")
        .replace("Box<", "Box[")
        .replace('<', "[")
        .replace('>', "]");
    out = replace_type_word(&out, "i8", "Int8");
    out = replace_type_word(&out, "i16", "Int16");
    out = replace_type_word(&out, "i32", "Int32");
    out = replace_type_word(&out, "i64", "Int64");
    out = replace_type_word(&out, "u8", "UInt8");
    out = replace_type_word(&out, "u16", "UInt16");
    out = replace_type_word(&out, "u32", "UInt32");
    out = replace_type_word(&out, "u64", "UInt64");
    out = replace_type_word(&out, "usize", "USize");
    out = replace_type_word(&out, "isize", "ISize");
    out = replace_type_word(&out, "f32", "Float32");
    out = replace_type_word(&out, "f64", "Float64");
    out = replace_type_word(&out, "bool", "Bool");
    out = replace_type_word(&out, "char", "Char");
    let mut full = prefixes.concat();
    full.push_str(&out.replace("::", "."));
    full
}

fn replace_type_word(input: &str, from: &str, to: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut chars = input.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if input[idx..].starts_with(from) {
            let before_ok = idx == 0
                || !input[..idx]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_');
            let end = idx + from.len();
            let after_ok = end == input.len()
                || !input[end..]
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_');
            if before_ok && after_ok {
                result.push_str(to);
                for _ in 0..from.chars().count() - 1 {
                    chars.next();
                }
                continue;
            }
        }
        result.push(ch);
    }
    result
}

fn convert_expr_tokens(expr: &str) -> String {
    let mut out = String::with_capacity(expr.len());
    let bytes = expr.as_bytes();
    let mut i = 0;
    let mut in_string = false;

    while i < bytes.len() {
        let b = bytes[i];
        if b == b'"' {
            in_string = !in_string;
            out.push('"');
            i += 1;
            continue;
        }
        if in_string {
            if b == b'\\' && i + 1 < bytes.len() {
                let ch = expr[i + 1..].chars().next().unwrap_or('\0');
                out.push('\\');
                out.push(ch);
                i += 1 + ch.len_utf8();
                continue;
            }
            let ch = expr[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }

        if expr[i..].starts_with("println!") {
            out.push_str("print");
            i += "println!".len();
        } else if expr[i..].starts_with("eprintln!") {
            out.push_str("eprint");
            i += "eprintln!".len();
        } else if expr[i..].starts_with("panic!") {
            out.push_str("panic");
            i += "panic!".len();
        } else if expr[i..].starts_with("assert!") {
            out.push_str("assert");
            i += "assert!".len();
        } else if expr[i..].starts_with("::<") {
            out.push('[');
            i += "::<".len();
            if let Some(gt) = expr[i..].find(">::new()") {
                let inner = convert_type_expr(&expr[i..i + gt]);
                out.push_str(&inner);
                out.push_str("]()");
                i += gt + ">::new()".len();
            }
        } else if expr[i..].starts_with(".await") {
            // Rewrite `<ident/call>.await` to `await <ident/call>` when simple.
            out.push_str(".await");
            i += ".await".len();
        } else if expr[i..].starts_with("&mut ") {
            out.push_str("borrow mutable ");
            i += "&mut ".len();
        } else if b == b'&' && !expr[i..].starts_with("&&") {
            out.push_str("borrow ");
            i += 1;
        } else if expr[i..].starts_with("&&") {
            out.push_str("and");
            i += 2;
        } else if expr[i..].starts_with("||") {
            out.push_str("or");
            i += 2;
        } else if b == b'|' {
            if let Some(rel_end) = expr[i + 1..].find('|') {
                let params = convert_params(&expr[i + 1..i + 1 + rel_end]);
                let rest = expr[i + 2 + rel_end..].trim_start();
                out.push_str(&format!("lambda({params}) => "));
                i = expr.len() - rest.len();
                continue;
            }
            out.push('|');
            i += 1;
        } else if b == b'!' && !expr[i..].starts_with("!=") {
            out.push_str("not ");
            i += 1;
        } else if expr[i..].starts_with("::") {
            out.push('.');
            i += 2;
        } else {
            let ch = expr[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiffOp {
    Equal(usize, usize),
    Delete(usize),
    Insert(usize),
}

/// Computes a pure-standard-library unified diff between two text buffers.
pub fn unified_diff(
    old_label: &str,
    new_label: &str,
    old_text: &str,
    new_text: &str,
    context: usize,
) -> String {
    if old_text == new_text {
        return String::new();
    }

    let old_lines: Vec<&str> = if old_text.is_empty() {
        Vec::new()
    } else {
        old_text.lines().collect()
    };
    let new_lines: Vec<&str> = if new_text.is_empty() {
        Vec::new()
    } else {
        new_text.lines().collect()
    };

    let ops = compute_diff_ops(&old_lines, &new_lines);
    let change_positions: Vec<usize> = ops
        .iter()
        .enumerate()
        .filter_map(|(idx, op)| (!matches!(op, DiffOp::Equal(_, _))).then_some(idx))
        .collect();
    if change_positions.is_empty() {
        return String::new();
    }

    // Group changes whose separating equal context overlaps.
    let mut groups: Vec<(usize, usize)> = Vec::new();
    let mut g_start = change_positions[0];
    let mut g_end = change_positions[0];
    for &pos in change_positions.iter().skip(1) {
        if pos.saturating_sub(g_end) <= context.saturating_mul(2).saturating_add(1) {
            g_end = pos;
        } else {
            groups.push((g_start, g_end));
            g_start = pos;
            g_end = pos;
        }
    }
    groups.push((g_start, g_end));

    let mut out = format!("--- {old_label}\n+++ {new_label}\n");
    for (start_chg, end_chg) in groups {
        let win_start = start_chg.saturating_sub(context);
        let win_end = (end_chg + context + 1).min(ops.len());
        let slice = &ops[win_start..win_end];

        let mut old_before = 0usize;
        let mut new_before = 0usize;
        for op in &ops[..win_start] {
            match op {
                DiffOp::Equal(_, _) => {
                    old_before += 1;
                    new_before += 1;
                }
                DiffOp::Delete(_) => old_before += 1,
                DiffOp::Insert(_) => new_before += 1,
            }
        }

        let mut old_count = 0usize;
        let mut new_count = 0usize;
        for op in slice {
            match op {
                DiffOp::Equal(_, _) => {
                    old_count += 1;
                    new_count += 1;
                }
                DiffOp::Delete(_) => old_count += 1,
                DiffOp::Insert(_) => new_count += 1,
            }
        }

        let old_start = if old_count == 0 {
            old_before
        } else {
            old_before + 1
        };
        let new_start = if new_count == 0 {
            new_before
        } else {
            new_before + 1
        };

        out.push_str(&format!(
            "@@ -{old_start},{old_count} +{new_start},{new_count} @@\n"
        ));
        for op in slice {
            match *op {
                DiffOp::Equal(oi, _) => {
                    out.push(' ');
                    out.push_str(old_lines[oi]);
                    out.push('\n');
                }
                DiffOp::Delete(oi) => {
                    out.push('-');
                    out.push_str(old_lines[oi]);
                    out.push('\n');
                }
                DiffOp::Insert(ni) => {
                    out.push('+');
                    out.push_str(new_lines[ni]);
                    out.push('\n');
                }
            }
        }
    }
    out
}

fn compute_diff_ops(old_lines: &[&str], new_lines: &[&str]) -> Vec<DiffOp> {
    let m = old_lines.len();
    let n = new_lines.len();
    if m.saturating_mul(n) > 2_000_000 {
        let mut prefix = 0usize;
        while prefix < m && prefix < n && old_lines[prefix] == new_lines[prefix] {
            prefix += 1;
        }
        let mut suffix = 0usize;
        while suffix + prefix < m
            && suffix + prefix < n
            && old_lines[m - 1 - suffix] == new_lines[n - 1 - suffix]
        {
            suffix += 1;
        }
        let mut ops = Vec::with_capacity(m + n);
        for i in 0..prefix {
            ops.push(DiffOp::Equal(i, i));
        }
        for i in prefix..(m - suffix) {
            ops.push(DiffOp::Delete(i));
        }
        for j in prefix..(n - suffix) {
            ops.push(DiffOp::Insert(j));
        }
        for k in 0..suffix {
            ops.push(DiffOp::Equal(m - suffix + k, n - suffix + k));
        }
        return ops;
    }

    let stride = n + 1;
    let mut dp = vec![0usize; (m + 1) * stride];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i * stride + j] = if old_lines[i] == new_lines[j] {
                dp[(i + 1) * stride + (j + 1)] + 1
            } else {
                dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
            };
        }
    }

    let mut ops = Vec::with_capacity(m + n);
    let (mut i, mut j) = (0usize, 0usize);
    while i < m && j < n {
        if old_lines[i] == new_lines[j] {
            ops.push(DiffOp::Equal(i, j));
            i += 1;
            j += 1;
        } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
            ops.push(DiffOp::Delete(i));
            i += 1;
        } else {
            ops.push(DiffOp::Insert(j));
            j += 1;
        }
    }
    while i < m {
        ops.push(DiffOp::Delete(i));
        i += 1;
    }
    while j < n {
        ops.push(DiffOp::Insert(j));
        j += 1;
    }
    ops
}

/// Converts two Rust source files into SimpleRust and returns a unified diff for PR/code review.
pub fn review_rust_diff(old_path: &Path, new_path: &Path) -> Result<String, String> {
    let old_rs = fs::read_to_string(old_path)
        .map_err(|e| format!("failed to read '{}': {e}", old_path.display()))?;
    let new_rs = fs::read_to_string(new_path)
        .map_err(|e| format!("failed to read '{}': {e}", new_path.display()))?;
    let old_sr = convert_rust_to_simplerust(&old_rs)?;
    let new_sr = convert_rust_to_simplerust(&new_rs)?;

    let old_stem = old_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("old");
    let new_stem = new_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("new");
    let old_label = format!("a/{old_stem}.sr");
    let new_label = format!("b/{new_stem}.sr");
    Ok(unified_diff(&old_label, &new_label, &old_sr, &new_sr, 3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_basic_rust_function_and_borrows() {
        let rust = "\
fn add_one(x: &mut i32) {
    *x += 1;
}

pub fn main() {
    let mut n = 41;
    add_one(&mut n);
    if n == 42 && true {
        println!(\"answer={}\", n);
    }
}
";
        let sr = convert_rust_to_simplerust(rust).expect("convert ok");
        assert!(sr.contains("function add_one(x: borrow mutable Int32):"));
        assert!(sr.contains("public function main():"));
        assert!(sr.contains("let mutable n = 41"));
        assert!(sr.contains("add_one(borrow mutable n)"));
        assert!(sr.contains("if n == 42 and true:"));
        assert!(sr.contains("print(\"answer={}\", n)"));
    }

    #[test]
    fn converts_structs_enums_impl_and_match() {
        let rust = "\
#[derive(Debug, Clone)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

enum Op {
    Inc(i32),
    Reset,
}

impl Point {
    fn sum(&self) -> i32 {
        return self.x + self.y;
    }
}
";
        let sr = convert_rust_to_simplerust(rust).expect("convert ok");
        assert!(sr.contains("@derive(Debug, Clone)"));
        assert!(sr.contains("public struct Point:"));
        assert!(sr.contains("public x: Int32"));
        assert!(sr.contains("enum Op:"));
        assert!(sr.contains("Inc(Int32)"));
        assert!(sr.contains("implement Point:"));
        assert!(sr.contains("function sum(borrow self) -> Int32:"));
    }

    #[test]
    fn handles_utf8_escapes_and_deep_ref_types_safely() {
        let rust = "fn f() {\n    let s = \"\\é\";\n}\n";
        let sr = convert_rust_to_simplerust(rust).expect("utf8 escape safe");
        assert!(sr.contains("let s = \"\\é\""));

        let deep_ty = format!("{}i32", "&".repeat(5000));
        let conv = convert_type_expr(&deep_ty);
        assert!(conv.starts_with("borrow "));
    }

    #[test]
    fn unified_diff_shows_readable_simplerust_changes() {
        let old = "public function main():\n    let x = 1\n    print(\"{}\", x)\n";
        let new = "public function main():\n    let mutable x = 2\n    print(\"{}\", x)\n";
        let diff = unified_diff("a/main.sr", "b/main.sr", old, new, 3);
        assert!(diff.contains("--- a/main.sr"));
        assert!(diff.contains("+++ b/main.sr"));
        assert!(diff.contains("@@ -1,3 +1,3 @@"));
        assert!(diff.contains("-    let x = 1"));
        assert!(diff.contains("+    let mutable x = 2"));
        assert!(diff.contains(" public function main():"));
        assert!(unified_diff("a/main.sr", "b/main.sr", old, old, 3).is_empty());
    }
}
