//! Rust-to-SimpleRust reverse transpiler and repository migration tooling.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const MAX_BLOCK_DEPTH: usize = 128;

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
    fs::create_dir_all(dst_dir)
        .map_err(|e| format!("failed to create '{}': {e}", dst_dir.display()))?;
    let canonical_dst = fs::canonicalize(dst_dir).ok();

    let mut report = MigrationReport {
        converted: 0,
        files: Vec::new(),
        failed: Vec::new(),
    };
    let mut visited_dirs = HashSet::new();
    migrate_walk(
        src_dir,
        src_dir,
        dst_dir,
        canonical_dst.as_deref(),
        &mut visited_dirs,
        &mut report,
    )?;
    Ok(report)
}

fn migrate_walk(
    root: &Path,
    current: &Path,
    dst_root: &Path,
    canonical_dst: Option<&Path>,
    visited_dirs: &mut HashSet<PathBuf>,
    report: &mut MigrationReport,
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
            let name = path.file_name().and_then(|s| s.to_str());
            if matches!(name, Some("target" | ".git" | ".simplerust")) {
                continue;
            }
            if let Some(dst_canon) = canonical_dst {
                if fs::canonicalize(&path).ok().as_deref() == Some(dst_canon) {
                    continue;
                }
            }
            migrate_walk(root, &path, dst_root, canonical_dst, visited_dirs, report)?;
        } else if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let rel = path
                .strip_prefix(root)
                .map_err(|_| format!("path '{}' escaped '{}'", path.display(), root.display()))?;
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
    let preprocessed = preprocess_rust_source(rust_src);
    let mut out = Vec::new();
    let mut stack: Vec<BlockKind> = Vec::new();

    for raw_line in preprocessed.lines() {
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

        if let Some(inner) = trimmed
            .strip_prefix("#![")
            .or_else(|| trimmed.strip_prefix("#["))
            .and_then(|s| s.strip_suffix(']'))
        {
            out.push(format!("{}@{}", "    ".repeat(indent), inner.trim()));
            continue;
        }

        let (code_part, trailing_comment) = split_trailing_comment(trimmed);
        let code_trimmed = code_part.trim();
        let comment_suffix = match trailing_comment {
            Some(c) => format!(" {}", format_comment("#", c)),
            None => String::new(),
        };

        if matches!(code_trimmed, "}" | "}," | "};") {
            stack.pop();
            if !comment_suffix.is_empty() {
                out.push(format!(
                    "{}{}",
                    "    ".repeat(stack.len()),
                    comment_suffix.trim_start()
                ));
            }
            continue;
        }
        if let Some(rest) = code_trimmed.strip_prefix("} else if ") {
            stack.pop();
            let cond = rest.trim_end_matches('{').trim();
            let conv_cond = convert_expr_tokens(cond);
            push_checked_block(&mut stack, BlockKind::Normal)?;
            out.push(format!(
                "{}elif {conv_cond}:{comment_suffix}",
                "    ".repeat(stack.len() - 1)
            ));
            continue;
        }
        if code_trimmed == "} else {" || code_trimmed == "} else" {
            stack.pop();
            push_checked_block(&mut stack, BlockKind::Normal)?;
            out.push(format!(
                "{}else:{comment_suffix}",
                "    ".repeat(stack.len() - 1)
            ));
            continue;
        }

        let current_block = stack.last().copied().unwrap_or(BlockKind::Normal);

        // Inside struct / enum declarations
        if current_block == BlockKind::Struct {
            let field_line = code_trimmed.trim_end_matches(',');
            if let Some((fname, fty)) = split_top_level_colon(field_line) {
                let fname_clean = strip_visibility_prefix(fname.trim());
                out.push(format!(
                    "{}{fname_clean}: {}{comment_suffix}",
                    "    ".repeat(indent),
                    convert_type_expr(fty.trim())
                ));
                continue;
            }
        }
        if current_block == BlockKind::Enum {
            let var_line = code_trimmed.trim_end_matches(',');
            if let Some(raw_vname) = var_line.strip_suffix('{') {
                let vname = raw_vname.trim();
                push_checked_block(&mut stack, BlockKind::Struct)?;
                out.push(format!("{}{vname}:{comment_suffix}", "    ".repeat(indent)));
                continue;
            }
            if let (Some(open), Some(close)) = (var_line.find('{'), var_line.rfind('}')) {
                if close > open {
                    let vname = var_line[..open].trim();
                    let body = var_line[open + 1..close].trim();
                    out.push(format!("{}{vname}:{comment_suffix}", "    ".repeat(indent)));
                    for f in split_top_level_commas(body) {
                        let ft = f.trim();
                        if ft.is_empty() {
                            continue;
                        }
                        if let Some((fn_name, fn_ty)) = split_top_level_colon(ft) {
                            let clean_name = strip_visibility_prefix(fn_name.trim());
                            out.push(format!(
                                "{}{clean_name}: {}",
                                "    ".repeat(indent + 1),
                                convert_type_expr(fn_ty.trim())
                            ));
                        }
                    }
                    continue;
                }
            }
            if let (Some(open), Some(close)) = (var_line.find('('), var_line.rfind(')')) {
                if close > open {
                    let vname = var_line[..open].trim();
                    let inner_types: Vec<String> =
                        split_top_level_commas(&var_line[open + 1..close])
                            .into_iter()
                            .map(|t| convert_type_expr(t.trim()))
                            .collect();
                    out.push(format!(
                        "{}{vname}({}){comment_suffix}",
                        "    ".repeat(indent),
                        inner_types.join(", ")
                    ));
                    continue;
                }
            }
            out.push(format!(
                "{}{var_line}{comment_suffix}",
                "    ".repeat(indent)
            ));
            continue;
        }

        // Inside match block
        if current_block == BlockKind::Match {
            if let Some((pat_raw, rhs_raw)) = split_top_level_fat_arrow(code_trimmed) {
                let pat = if let Some((p_only, guard)) = pat_raw.trim().split_once(" if ") {
                    format!(
                        "{} if {}",
                        convert_pattern_tokens(p_only.trim()),
                        convert_expr_tokens(guard.trim())
                    )
                } else {
                    convert_pattern_tokens(pat_raw.trim())
                };
                let rhs = rhs_raw.trim();
                if rhs == "{" {
                    push_checked_block(&mut stack, BlockKind::Normal)?;
                    out.push(format!(
                        "{}case {pat}:{comment_suffix}",
                        "    ".repeat(indent)
                    ));
                    continue;
                }
                let inner_stmt = rhs
                    .strip_prefix('{')
                    .and_then(|s| s.strip_suffix("},").or_else(|| s.strip_suffix('}')))
                    .map(str::trim)
                    .unwrap_or_else(|| rhs.trim_end_matches(',').trim_end_matches(';').trim());
                out.push(format!(
                    "{}case {pat}:{comment_suffix}",
                    "    ".repeat(indent)
                ));
                let rendered_stmt = if inner_stmt.is_empty() {
                    "pass".to_string()
                } else {
                    convert_statement_or_header(inner_stmt, false)?
                };
                out.push(format!("{}{}", "    ".repeat(indent + 1), rendered_stmt));
                continue;
            }
        }

        // Handle single-line `{ body }` blocks such as `fn empty() {}` or `if cond { return 1; }`.
        if let Some((header, inline_body)) = split_inline_brace_block(code_trimmed) {
            let converted_header = convert_statement_or_header(header, true)?;
            out.push(format!(
                "{}{converted_header}{comment_suffix}",
                "    ".repeat(indent)
            ));
            if inline_body.trim().is_empty() {
                out.push(format!("{}pass", "    ".repeat(indent + 1)));
            } else {
                for stmt in split_top_level_semicolons(inline_body) {
                    let s = stmt.trim();
                    if !s.is_empty() {
                        out.push(format!(
                            "{}{}",
                            "    ".repeat(indent + 1),
                            convert_statement_or_header(s, false)?
                        ));
                    }
                }
            }
            continue;
        }

        let opens_block = code_trimmed.ends_with('{');
        let mut line = if opens_block {
            code_trimmed[..code_trimmed.len() - 1]
                .trim_end()
                .to_string()
        } else {
            code_trimmed.to_string()
        };
        if line.ends_with(';') {
            line.pop();
            line = line.trim_end().to_string();
        }

        if let Some(after_else) = line.strip_suffix(" else") {
            if after_else.trim_start().starts_with("let ") && opens_block {
                let converted_let = convert_statement_or_header(after_else.trim(), false)?;
                out.push(format!(
                    "{}{converted_let} else:{comment_suffix}",
                    "    ".repeat(indent)
                ));
                push_checked_block(&mut stack, BlockKind::Normal)?;
                continue;
            }
        }

        let converted = convert_statement_or_header(&line, opens_block)?;
        out.push(format!(
            "{}{converted}{comment_suffix}",
            "    ".repeat(indent)
        ));
        if opens_block {
            let stripped = strip_visibility_prefix(&line);
            let kind = if stripped.starts_with("struct ") || stripped.starts_with("public struct ")
            {
                BlockKind::Struct
            } else if stripped.starts_with("enum ") || stripped.starts_with("public enum ") {
                BlockKind::Enum
            } else if line.starts_with("match ")
                || line.contains("= match ")
                || line.starts_with("return match ")
            {
                BlockKind::Match
            } else {
                BlockKind::Normal
            };
            push_checked_block(&mut stack, kind)?;
        }
    }

    if !stack.is_empty() {
        return Err(format!(
            "unbalanced braces in Rust input (remaining depth {})",
            stack.len()
        ));
    }

    if out.is_empty() {
        return Ok(String::new());
    }
    Ok(out.join("\n") + "\n")
}

fn push_checked_block(stack: &mut Vec<BlockKind>, kind: BlockKind) -> Result<(), String> {
    if stack.len() >= MAX_BLOCK_DEPTH {
        return Err(format!(
            "nesting depth exceeded maximum limit of {MAX_BLOCK_DEPTH} blocks"
        ));
    }
    stack.push(kind);
    Ok(())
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
    let mut cleaned = pat.replace("::", ".");
    if let Some(rest) = cleaned.strip_prefix("mut ") {
        cleaned = format!("mutable {}", rest.trim_start());
    }
    cleaned
}

fn strip_visibility_prefix(line: &str) -> String {
    let trimmed = line.trim_start();
    if let Some(after_pub) = trimmed.strip_prefix("pub") {
        if let Some(rest) = after_pub.strip_prefix(' ') {
            return format!("public {}", rest.trim_start());
        }
        if let Some(inner_start) = after_pub.strip_prefix('(') {
            if let Some(close) = find_matching_paren(inner_start) {
                let rest = inner_start[close + 1..].trim_start();
                return format!("public {rest}");
            }
        }
    }
    trimmed.to_string()
}

fn convert_statement_or_header(line: &str, opens_block: bool) -> Result<String, String> {
    let norm = strip_visibility_prefix(line);
    let line = norm.as_str();

    if let Some(rest) = line.strip_prefix("use ") {
        return Ok(convert_use(rest));
    }

    if let Some(rest) = line.strip_prefix("public module ") {
        return Ok(format!("public module {}", rest.trim()));
    }
    if let Some(rest) = line.strip_prefix("public mod ") {
        return Ok(format!("public module {}", rest.trim()));
    }
    if let Some(rest) = line.strip_prefix("mod ") {
        return Ok(format!("module {}", rest.trim()));
    }

    if line.starts_with("public struct ") || line.starts_with("struct ") {
        if !opens_block {
            if let (Some(open), Some(close)) = (line.find('('), line.rfind(')')) {
                if close > open {
                    let head = convert_generic_header(line[..open].trim());
                    let inner_types: Vec<String> = split_top_level_commas(&line[open + 1..close])
                        .into_iter()
                        .map(|f| {
                            let ft = f.trim();
                            if let Some(rest) = ft.strip_prefix("pub ") {
                                format!("public {}", convert_type_expr(rest.trim()))
                            } else {
                                convert_type_expr(ft)
                            }
                        })
                        .collect();
                    let tail = convert_where_tail(line[close + 1..].trim());
                    return Ok(format!("{head}({}){tail}", inner_types.join(", ")));
                }
            }
        }
        let converted = convert_header_with_where(line);
        if !opens_block {
            return Ok(format!("{converted}:\n    pass"));
        }
        return Ok(format!("{converted}:"));
    }
    if line.starts_with("public enum ") || line.starts_with("enum ") {
        let converted = convert_header_with_where(line);
        return Ok(format!("{converted}:"));
    }
    if line.starts_with("public trait ") || line.starts_with("trait ") {
        let converted = convert_header_with_where(line);
        return Ok(format!("{converted}:"));
    }
    if line.starts_with("impl ") || line.starts_with("impl<") {
        let rest = line.replacen("impl", "implement", 1);
        let converted = convert_impl_header_with_where(&rest);
        return Ok(format!("{converted}:"));
    }

    if is_fn_header(line) {
        return Ok(convert_fn_header(line, opens_block));
    }

    if line.starts_with("extern ") && opens_block {
        let rest = line.strip_prefix("extern ").unwrap_or("C").trim();
        let abi = if rest.is_empty() { "\"C\"" } else { rest };
        return Ok(format!("extern {abi}:"));
    }

    if let Some(rest) = line.strip_prefix("public const ") {
        return Ok(format!("public const {}", convert_const_or_static(rest)));
    }
    if let Some(rest) = line.strip_prefix("const ") {
        return Ok(format!("const {}", convert_const_or_static(rest)));
    }
    if let Some(rest) = line.strip_prefix("public static mut ") {
        return Ok(format!(
            "public static mutable {}",
            convert_const_or_static(rest)
        ));
    }
    if let Some(rest) = line.strip_prefix("public static ") {
        return Ok(format!("public static {}", convert_const_or_static(rest)));
    }
    if let Some(rest) = line.strip_prefix("static mut ") {
        return Ok(format!("static mutable {}", convert_const_or_static(rest)));
    }
    if let Some(rest) = line.strip_prefix("static ") {
        return Ok(format!("static {}", convert_const_or_static(rest)));
    }

    if let Some(rest) = line.strip_prefix("type ") {
        if let Some((lhs, rhs)) = split_top_level_eq(rest) {
            return Ok(format!(
                "type {} = {}",
                lhs.trim(),
                convert_type_expr(rhs.trim())
            ));
        }
        if let Some((lhs, rhs)) = split_top_level_colon(rest) {
            return Ok(format!(
                "type {}: {}",
                lhs.trim(),
                convert_type_expr(rhs.trim())
            ));
        }
        return Ok(format!("type {}", convert_type_expr(rest)));
    }

    if let Some(rest) = line.strip_prefix("match ") {
        return Ok(format!("match {}:", convert_expr_tokens(rest)));
    }

    if line == "unsafe" {
        return Ok("unsafe:".to_string());
    }

    if let Some(rest) = line.strip_prefix("if let ") {
        if let Some((pat, expr)) = split_top_level_eq(rest) {
            let pat_c = convert_pattern_tokens(pat.trim());
            let expr_c = convert_expr_tokens(expr.trim());
            return Ok(format!("if let {pat_c} = {expr_c}:"));
        }
    }
    if let Some(rest) = line.strip_prefix("if ") {
        let cond = convert_expr_tokens(rest);
        return Ok(if opens_block {
            format!("if {cond}:")
        } else {
            format!("if {cond}")
        });
    }

    if let Some(rest) = line.strip_prefix("while let ") {
        if let Some((pat, expr)) = split_top_level_eq(rest) {
            let pat_c = convert_pattern_tokens(pat.trim());
            let expr_c = convert_expr_tokens(expr.trim());
            return Ok(format!("while let {pat_c} = {expr_c}:"));
        }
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
            let pat_t = pat.trim();
            if pat_t.contains('&') {
                return Err(format!(
                    "unsupported reference pattern '{pat_t}' in 'for' loop"
                ));
            }
            let clean_pat = convert_pattern_tokens(pat_t);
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

    if let Some(rest) = line.strip_prefix("return match ") {
        return Ok(format!("return match {}:", convert_expr_tokens(rest)));
    }
    if let Some(rest) = line.strip_prefix("return ") {
        return Ok(format!("return {}", convert_expr_tokens(rest)));
    }

    Ok(convert_expr_tokens(line))
}

fn is_fn_header(line: &str) -> bool {
    let mut s = line.trim();
    if let Some(r) = s.strip_prefix("public ") {
        s = r.trim_start();
    }
    if let Some(r) = s.strip_prefix("async ") {
        s = r.trim_start();
    }
    if let Some(r) = s.strip_prefix("unsafe ") {
        s = r.trim_start();
    }
    if let Some(r) = s.strip_prefix("const ") {
        s = r.trim_start();
    }
    if let Some(r) = s.strip_prefix("extern ") {
        s = r.trim_start();
        if let Some(after_q) = s.strip_prefix('"') {
            if let Some(end_q) = after_q.find('"') {
                s = after_q[end_q + 1..].trim_start();
            }
        }
    }
    s.starts_with("fn ")
}

fn convert_generic_header(s: &str) -> String {
    let angles = replace_type_angles(s);
    replace_lifetimes_outside_literals(&angles)
}

fn convert_type_angles_outside_fn(s: &str) -> String {
    let conv = convert_type_expr(s);
    replace_lifetimes_outside_literals(&conv).replace("::", ".")
}

fn convert_use(rest: &str) -> String {
    let clean = rest.trim().replace("::", ".");
    if let (Some(open), Some(close)) = (clean.find('{'), clean.rfind('}')) {
        if close > open {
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
    if let Some(r) = rest.strip_prefix("public ") {
        prefix.push_str("public ");
        rest = r.trim_start();
    }
    if let Some(r) = rest.strip_prefix("async ") {
        prefix.push_str("async ");
        rest = r.trim_start();
    }
    if let Some(r) = rest.strip_prefix("unsafe ") {
        prefix.push_str("unsafe ");
        rest = r.trim_start();
    }
    if let Some(r) = rest.strip_prefix("const ") {
        prefix.push_str("const ");
        rest = r.trim_start();
    }
    if let Some(r) = rest.strip_prefix("extern ") {
        let r = r.trim_start();
        if let Some(after_q) = r.strip_prefix('"') {
            if let Some(end_q) = after_q.find('"') {
                let abi = &after_q[..end_q];
                prefix.push_str(&format!("extern \"{abi}\" "));
                rest = after_q[end_q + 1..].trim_start();
            } else {
                prefix.push_str("extern ");
                rest = r;
            }
        } else {
            prefix.push_str("extern ");
            rest = r;
        }
    }
    if let Some(r) = rest.strip_prefix("fn ") {
        prefix.push_str("function ");
        rest = r;
    }

    let suffix = if opens_block { ":" } else { "" };
    if let Some(paren_start) = rest.find('(') {
        let name_and_gen = convert_generic_header(rest[..paren_start].trim());
        let after_name = &rest[paren_start + 1..];
        if let Some(paren_end) = find_matching_paren(after_name) {
            let params_raw = &after_name[..paren_end];
            let params = convert_params(params_raw);
            let after_paren = after_name[paren_end + 1..].trim();
            let (ret_part, where_tail) = if let Some(idx) = after_paren.find("where ") {
                (&after_paren[..idx], after_paren[idx..].trim())
            } else {
                (after_paren, "")
            };
            let ret = if let Some(r) = ret_part.trim().strip_prefix("->") {
                format!(" -> {}", convert_type_expr(r.trim()))
            } else {
                String::new()
            };
            let where_conv = convert_where_tail(where_tail);
            return format!("{prefix}{name_and_gen}({params}){ret}{where_conv}{suffix}");
        }
    }
    format!("{prefix}{rest}{suffix}")
}

fn find_matching_paren(s: &str) -> Option<usize> {
    let mut depth = 1usize;
    let mut in_str = false;
    let mut chars = s.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if in_str {
            if ch == '\\' {
                chars.next();
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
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
    split_top_level_commas(params_raw)
        .into_iter()
        .filter(|raw| !raw.trim().is_empty())
        .map(|raw| {
            let p = raw.trim();
            if p == "&self" {
                return "borrow self".to_string();
            }
            if p == "&mut self" {
                return "borrow mutable self".to_string();
            }
            if p == "mut self" {
                return "mutable self".to_string();
            }
            if let Some(rest) = p.strip_prefix("&'") {
                let mut iter = rest.char_indices();
                let mut lt_end = 0usize;
                for (i, ch) in iter.by_ref() {
                    if ch.is_ascii_alphanumeric() || ch == '_' {
                        lt_end = i + ch.len_utf8();
                    } else {
                        break;
                    }
                }
                let lt = &rest[..lt_end];
                let tail = rest[lt_end..].trim();
                if tail == "self" {
                    return format!("borrow lifetime {lt} self");
                }
                if tail == "mut self" {
                    return format!("borrow lifetime {lt} mutable self");
                }
            }
            if let Some((lhs, rhs)) = split_top_level_colon(p) {
                let lhs_conv = if let Some(name) = lhs.trim().strip_prefix("mut ") {
                    format!("mutable {}", name.trim())
                } else {
                    lhs.trim().to_string()
                };
                format!("{lhs_conv}: {}", convert_type_expr(rhs.trim()))
            } else if let Some(name) = p.strip_prefix("mut ") {
                format!("mutable {}", name.trim())
            } else {
                p.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn convert_let_rest(rest: &str) -> String {
    if let Some((lhs, rhs)) = split_top_level_eq(rest) {
        let lhs_trim = lhs.trim();
        let rhs_trimmed = rhs.trim();
        let rhs_conv = if let Some(match_rest) = rhs_trimmed.strip_prefix("match ") {
            format!("match {}:", convert_expr_tokens(match_rest))
        } else {
            convert_expr_tokens(rhs_trimmed)
        };
        if let Some((name, ty)) = split_top_level_colon(lhs_trim) {
            format!(
                "{}: {} = {rhs_conv}",
                convert_pattern_tokens(name.trim()),
                convert_type_expr(ty.trim())
            )
        } else {
            format!("{} = {rhs_conv}", convert_pattern_tokens(lhs_trim))
        }
    } else if let Some((name, ty)) = split_top_level_colon(rest) {
        format!(
            "{}: {}",
            convert_pattern_tokens(name.trim()),
            convert_type_expr(ty.trim())
        )
    } else {
        convert_expr_tokens(rest)
    }
}

fn convert_type_expr(ty: &str) -> String {
    let mut t = ty.trim();
    let mut prefixes = Vec::new();
    for _ in 0..64 {
        t = t.trim_start();
        if let Some(rest) = t.strip_prefix("&'") {
            let mut lt_end = 0usize;
            for (idx, ch) in rest.char_indices() {
                if ch.is_ascii_alphanumeric() || ch == '_' {
                    lt_end = idx + ch.len_utf8();
                } else {
                    break;
                }
            }
            if lt_end > 0 {
                let lt = &rest[..lt_end];
                let after_lt = rest[lt_end..].trim_start();
                if let Some(inner) = strip_mut_keyword(after_lt) {
                    prefixes.push(format!("borrow lifetime {lt} mutable "));
                    t = inner;
                    continue;
                }
                prefixes.push(format!("borrow lifetime {lt} "));
                t = after_lt;
                continue;
            }
        }
        if let Some(rest) = t.strip_prefix('&') {
            let after_amp = rest.trim_start();
            if let Some(inner) = strip_mut_keyword(after_amp) {
                prefixes.push("borrow mutable ".to_string());
                t = inner;
                continue;
            }
            prefixes.push("borrow ".to_string());
            t = after_amp;
            continue;
        }
        if let Some(rest) = strip_dyn_keyword(t) {
            prefixes.push("dynamic ".to_string());
            t = rest;
            continue;
        }
        break;
    }

    let body = convert_type_body(t.trim());
    let mut full = prefixes.concat();
    full.push_str(&body);
    full
}

fn strip_mut_keyword(s: &str) -> Option<&str> {
    let rest = s.strip_prefix("mut")?;
    let next = rest.chars().next()?;
    if next.is_alphanumeric() || next == '_' {
        None
    } else {
        Some(rest.trim_start())
    }
}

fn strip_dyn_keyword(s: &str) -> Option<&str> {
    let rest = s.strip_prefix("dyn")?;
    let next = rest.chars().next()?;
    if next.is_whitespace() || matches!(next, '(' | '[' | '<') {
        Some(rest.trim_start())
    } else {
        None
    }
}

fn convert_type_body(t: &str) -> String {
    // Handle tuple types `(A, B)` and array types `[T; N]`.
    if t.starts_with('(') && t.ends_with(')') {
        let inner = &t[1..t.len() - 1];
        if inner.trim().is_empty() {
            return "()".to_string();
        }
        let parts = split_top_level_commas(inner);
        let converted: Vec<String> = parts
            .into_iter()
            .map(|p| convert_type_expr(p.trim()))
            .collect();
        let trailing = if inner.trim_end().ends_with(',') && converted.len() == 1 {
            ","
        } else {
            ""
        };
        return format!("({}{trailing})", converted.join(", "));
    }
    if t.starts_with('[') && t.ends_with(']') {
        let inner = &t[1..t.len() - 1];
        if let Some((elem, len)) = split_top_level_semicolon(inner) {
            return format!("[{}; {}]", convert_type_expr(elem.trim()), len.trim());
        }
        return format!("[{}]", convert_type_expr(inner.trim()));
    }

    // Handle function / closure trait types `Fn(A, &mut B) -> &C` or `fn(A) -> B`.
    if let Some((fn_prefix, after_open)) = split_fn_type(t) {
        if let Some(close_idx) = find_matching_paren(after_open) {
            let params_raw = &after_open[..close_idx];
            let rest = after_open[close_idx + 1..].trim();
            let params_conv: Vec<String> = split_top_level_commas(params_raw)
                .into_iter()
                .filter(|p| !p.trim().is_empty())
                .map(|p| convert_type_expr(p.trim()))
                .collect();
            let ret_conv = if let Some(ret_ty) = rest.strip_prefix("->") {
                format!(" -> {}", convert_type_expr(ret_ty.trim()))
            } else {
                String::new()
            };
            return format!("{fn_prefix}({}){ret_conv}", params_conv.join(", "));
        }
    }

    // Handle generic type arguments `Path<A, B, 'a>` recursively.
    if let Some((head, args_raw)) = split_outer_angles(t) {
        let mapped_head = map_type_path(head.trim());
        let args_conv: Vec<String> = split_top_level_commas(args_raw)
            .into_iter()
            .map(|a| {
                let a_t = a.trim();
                if let Some((lhs, rhs)) = split_top_level_eq(a_t) {
                    format!("{} = {}", lhs.trim(), convert_type_expr(rhs.trim()))
                } else if let Some(lt) = a_t.strip_prefix('\'') {
                    if !lt.is_empty() && lt.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                        format!("lifetime {lt}")
                    } else {
                        convert_type_expr(a_t)
                    }
                } else {
                    convert_type_expr(a_t)
                }
            })
            .collect();
        return format!("{mapped_head}[{}]", args_conv.join(", "));
    }

    map_type_path(t)
}

fn map_type_path(raw: &str) -> String {
    let mut out = raw.replace("::", ".");
    for (rust_ty, sr_ty) in [
        ("Vec", "Vector"),
        ("i8", "Int8"),
        ("i16", "Int16"),
        ("i32", "Int32"),
        ("i64", "Int64"),
        ("i128", "Int128"),
        ("isize", "ISize"),
        ("u8", "UInt8"),
        ("u16", "UInt16"),
        ("u32", "UInt32"),
        ("u64", "UInt64"),
        ("u128", "UInt128"),
        ("usize", "USize"),
        ("f32", "Float32"),
        ("f64", "Float64"),
        ("bool", "Bool"),
        ("char", "Char"),
    ] {
        out = replace_type_word(&out, rust_ty, sr_ty);
    }
    replace_lifetimes_outside_literals(&out)
}

fn split_fn_type(t: &str) -> Option<(&str, &str)> {
    for prefix in ["FnMut(", "FnOnce(", "Fn(", "fn("] {
        if let Some(after) = t.strip_prefix(prefix) {
            return Some((&prefix[..prefix.len() - 1], after));
        }
    }
    None
}

fn split_outer_angles(t: &str) -> Option<(&str, &str)> {
    if !t.ends_with('>') || t.ends_with("->") {
        return None;
    }
    let bytes = t.as_bytes();
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut angle = 0usize;
    let mut open_idx = None;
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'-' && bytes.get(i + 1) == Some(&b'>') {
            i += 2;
            continue;
        }
        match b {
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'[' => bracket += 1,
            b']' => bracket = bracket.saturating_sub(1),
            b'<' if paren == 0 && bracket == 0 => {
                if angle == 0 {
                    open_idx = Some(i);
                }
                angle += 1;
            }
            b'>' if paren == 0 && bracket == 0 => {
                angle = angle.saturating_sub(1);
                if angle == 0 && i == bytes.len() - 1 {
                    let start = open_idx?;
                    return Some((&t[..start], &t[start + 1..bytes.len() - 1]));
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn replace_type_angles(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b == b'-' && bytes.get(i + 1) == Some(&b'>') {
            out.push_str("->");
            i += 2;
        } else if b == b'<' {
            out.push('[');
            i += 1;
        } else if b == b'>' {
            out.push(']');
            i += 1;
        } else {
            let ch = s[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn replace_lifetimes_outside_literals(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let mut in_str = false;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if b == b'\\' && i + 1 < bytes.len() {
                let ch = s[i + 1..].chars().next().unwrap_or('\0');
                out.push('\\');
                out.push(ch);
                i += 1 + ch.len_utf8();
                continue;
            }
            if b == b'"' {
                in_str = false;
            }
            let ch = s[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if b == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if b == b'\'' {
            if let Some(len) = char_literal_len(&s[i..]) {
                out.push_str(&s[i..i + len]);
                i += len;
                continue;
            }
            out.push_str("lifetime ");
            i += 1;
            continue;
        }
        let ch = s[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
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

        if b == b'\'' {
            if let Some(len) = char_literal_len(&expr[i..]) {
                out.push_str(&expr[i..i + len]);
                i += len;
                continue;
            }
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
            let after_open = &expr[i + "::<".len()..];
            if let Some(gt_rel) = find_matching_angle(after_open) {
                let inner_raw = &after_open[..gt_rel];
                let inner_conv = convert_type_expr(inner_raw);
                let after_gt = &after_open[gt_rel + 1..];
                if let Some(_new_tail) = after_gt.strip_prefix("::new()") {
                    out.push('[');
                    out.push_str(&inner_conv);
                    out.push_str("]()");
                    i += "::<".len() + gt_rel + ">::new()".len();
                } else {
                    out.push('[');
                    out.push_str(&inner_conv);
                    out.push(']');
                    i += "::<".len() + gt_rel + 1;
                }
            } else {
                out.push_str("::<");
                i += 3;
            }
        } else if expr[i..].starts_with(".await") {
            out.push_str(".await");
            i += ".await".len();
        } else if expr[i..].starts_with("&&") {
            if is_unary_prefix_position(&out) {
                if expr[i + 2..].trim_start().starts_with("mut")
                    && expr[i + 2..]
                        .trim_start()
                        .get(3..)
                        .and_then(|r| r.chars().next())
                        .is_some_and(|c| !c.is_alphanumeric() && c != '_')
                {
                    let rest = expr[i + 2..].trim_start();
                    let after_mut = rest[3..].trim_start();
                    let consumed = expr.len() - i - after_mut.len();
                    out.push_str("borrow borrow mutable ");
                    i += consumed;
                } else {
                    out.push_str("borrow borrow ");
                    i += 2;
                }
            } else {
                push_spaced_keyword(&mut out, "and", expr.get(i + 2..));
                i += 2;
            }
        } else if expr[i..].starts_with("||") {
            if is_unary_prefix_position(&out) {
                let rest = expr[i + 2..].trim_start();
                let ws_skip = expr[i + 2..].len() - rest.len();
                out.push_str("lambda() => ");
                i += 2 + ws_skip;
            } else {
                push_spaced_keyword(&mut out, "or", expr.get(i + 2..));
                i += 2;
            }
        } else if expr[i..].starts_with("&=") {
            out.push_str("&=");
            i += 2;
        } else if expr[i..].starts_with("&") {
            let after_amp = expr[i + 1..].trim_start();
            if let Some(after_mut) = strip_mut_keyword(after_amp) {
                let consumed = expr.len() - i - after_mut.len();
                out.push_str("borrow mutable ");
                i += consumed;
            } else {
                out.push_str("borrow ");
                i += 1;
            }
        } else if b == b'|' {
            if is_unary_prefix_position(&out) {
                if let Some(rel_end) = expr[i + 1..].find('|') {
                    let candidate = &expr[i + 1..i + 1 + rel_end];
                    if looks_like_closure_params(candidate) {
                        let params = convert_params(candidate);
                        let rest = expr[i + 2 + rel_end..].trim_start();
                        out.push_str(&format!("lambda({params}) => "));
                        i = expr.len() - rest.len();
                        continue;
                    }
                }
            }
            out.push('|');
            i += 1;
        } else if b == b'!' && !expr[i..].starts_with("!=") {
            // Preserve `ident!` macro calls instead of rewriting `!` into `not `.
            if out
                .chars()
                .next_back()
                .is_some_and(|c| c.is_alphanumeric() || c == '_')
            {
                out.push('!');
                i += 1;
            } else {
                out.push_str("not ");
                i += 1;
            }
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

fn is_unary_prefix_position(out: &str) -> bool {
    let trimmed = out.trim_end();
    if trimmed.is_empty() {
        return true;
    }
    if let Some(last) = trimmed.chars().next_back() {
        if matches!(
            last,
            '(' | '['
                | '{'
                | ','
                | '='
                | ':'
                | ';'
                | '!'
                | '+'
                | '-'
                | '*'
                | '/'
                | '%'
                | '<'
                | '>'
                | '&'
                | '|'
        ) {
            return true;
        }
    }
    trimmed.ends_with("=>")
        || ends_with_kw(trimmed, "move")
        || ends_with_kw(trimmed, "return")
        || ends_with_kw(trimmed, "and")
        || ends_with_kw(trimmed, "or")
        || ends_with_kw(trimmed, "not")
}

fn ends_with_kw(s: &str, kw: &str) -> bool {
    s.strip_suffix(kw).is_some_and(|before| {
        before.is_empty()
            || !before
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

fn push_spaced_keyword(out: &mut String, kw: &str, after: Option<&str>) {
    if out
        .chars()
        .next_back()
        .is_some_and(|c| !c.is_whitespace() && !matches!(c, '(' | '['))
    {
        out.push(' ');
    }
    out.push_str(kw);
    if after
        .and_then(|s| s.chars().next())
        .is_some_and(|c| !c.is_whitespace() && !matches!(c, ')' | ']' | ',' | ';'))
    {
        out.push(' ');
    }
}

fn looks_like_closure_params(candidate: &str) -> bool {
    let t = candidate.trim();
    if t.is_empty() {
        return true;
    }
    !t.contains("==")
        && !t.contains("!=")
        && !t.contains(';')
        && !t.contains("||")
        && !t.contains("&&")
}

fn char_literal_len(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    if bytes.first() != Some(&b'\'') || bytes.len() < 3 {
        return None;
    }
    if bytes[1] == b'\\' {
        let mut i = 2usize;
        if i >= bytes.len() {
            return None;
        }
        if bytes[i] == b'u' && bytes.get(i + 1) == Some(&b'{') {
            i += 2;
            while i < bytes.len() && bytes[i] != b'}' {
                if !bytes[i].is_ascii_hexdigit() {
                    return None;
                }
                i += 1;
            }
            if bytes.get(i) != Some(&b'}') {
                return None;
            }
            i += 1;
        } else if bytes[i] == b'x' {
            if i + 2 >= bytes.len()
                || !bytes[i + 1].is_ascii_hexdigit()
                || !bytes[i + 2].is_ascii_hexdigit()
            {
                return None;
            }
            i += 3;
        } else {
            let ch = s[i..].chars().next()?;
            i += ch.len_utf8();
        }
        return (bytes.get(i) == Some(&b'\'')).then_some(i + 1);
    }
    if bytes[1] == b'\'' {
        return None;
    }
    let ch = s[1..].chars().next()?;
    let end = 1 + ch.len_utf8();
    (bytes.get(end) == Some(&b'\'')).then_some(end + 1)
}

fn find_matching_angle(s: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 1usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'-' && bytes.get(i + 1) == Some(&b'>') {
            i += 2;
            continue;
        }
        match bytes[i] {
            b'<' => depth += 1,
            b'>' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_trailing_comment(line: &str) -> (&str, Option<&str>) {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    let mut in_str = false;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if bytes[i] == b'\'' {
            if let Some(len) = char_literal_len(&line[i..]) {
                i += len;
                continue;
            }
        }
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'/') {
            return (&line[..i], Some(&line[i + 2..]));
        }
        i += 1;
    }
    (line, None)
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    split_top_level_sep(s, b',')
}

fn split_top_level_semicolons(s: &str) -> Vec<&str> {
    split_top_level_sep(s, b';')
}

fn split_top_level_sep(s: &str, sep: u8) -> Vec<&str> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut p = 0usize;
    let mut b = 0usize;
    let mut a = 0usize;
    let mut c = 0usize;
    let mut in_str = false;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'-' && bytes.get(i + 1) == Some(&b'>') {
            i += 2;
            continue;
        }
        match bytes[i] {
            b'"' => in_str = true,
            b'\'' => {
                if let Some(len) = char_literal_len(&s[i..]) {
                    i += len;
                    continue;
                }
            }
            b'(' => p += 1,
            b')' => p = p.saturating_sub(1),
            b'[' => b += 1,
            b']' => b = b.saturating_sub(1),
            b'<' => a += 1,
            b'>' => a = a.saturating_sub(1),
            b'{' => c += 1,
            b'}' => c = c.saturating_sub(1),
            x if x == sep && p == 0 && b == 0 && a == 0 && c == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

fn split_top_level_single<'a>(s: &'a str, pat: &[u8]) -> Option<(&'a str, &'a str)> {
    split_top_level_single_opts(s, pat, true)
}

fn split_top_level_single_opts<'a>(
    s: &'a str,
    pat: &[u8],
    track_angles: bool,
) -> Option<(&'a str, &'a str)> {
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut in_str = false;
    let mut p = 0usize;
    let mut b = 0usize;
    let mut a = 0usize;
    let mut c = 0usize;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        match bytes[i] {
            b'"' => {
                in_str = true;
                i += 1;
                continue;
            }
            b'\'' => {
                if let Some(len) = char_literal_len(&s[i..]) {
                    i += len;
                    continue;
                }
            }
            _ => {}
        }
        if p == 0 && b == 0 && (!track_angles || a == 0) && c == 0 && bytes[i..].starts_with(pat) {
            if pat == b"="
                && (bytes.get(i + 1) == Some(&b'=')
                    || bytes.get(i + 1) == Some(&b'>')
                    || (i > 0
                        && matches!(
                            bytes[i - 1],
                            b'!' | b'<' | b'>' | b'=' | b'+' | b'-' | b'*' | b'/'
                        )))
            {
                i += 1;
                continue;
            }
            if pat == b":" && bytes.get(i + 1) == Some(&b':') {
                i += 2;
                continue;
            }
            return Some((&s[..i], &s[i + pat.len()..]));
        }
        if bytes[i] == b'-' && bytes.get(i + 1) == Some(&b'>') {
            i += 2;
            continue;
        }
        match bytes[i] {
            b'(' => p += 1,
            b')' => p = p.saturating_sub(1),
            b'[' => b += 1,
            b']' => b = b.saturating_sub(1),
            b'<' if track_angles => a += 1,
            b'>' if track_angles => a = a.saturating_sub(1),
            b'{' => c += 1,
            b'}' => c = c.saturating_sub(1),
            _ => {}
        }
        i += 1;
    }
    None
}

fn split_top_level_colon(s: &str) -> Option<(&str, &str)> {
    split_top_level_single(s, b":")
}

fn split_top_level_eq(s: &str) -> Option<(&str, &str)> {
    split_top_level_single_opts(s, b"=", false)
}

fn split_top_level_fat_arrow(s: &str) -> Option<(&str, &str)> {
    split_top_level_single_opts(s, b"=>", false)
}

fn split_top_level_semicolon(s: &str) -> Option<(&str, &str)> {
    split_top_level_single_opts(s, b";", false)
}

fn split_inline_brace_block(s: &str) -> Option<(&str, &str)> {
    if !s.ends_with('}') || s.ends_with("};") {
        return None;
    }
    let bytes = s.as_bytes();
    let mut i = 0usize;
    let mut in_str = false;
    let mut open_idx = None;
    let mut depth = 0usize;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if bytes[i] == b'"' {
            in_str = true;
            i += 1;
            continue;
        }
        if bytes[i] == b'{' {
            if depth == 0 {
                open_idx = Some(i);
            }
            depth += 1;
        } else if bytes[i] == b'}' {
            depth = depth.saturating_sub(1);
            if depth == 0 && i == bytes.len() - 1 {
                let open = open_idx?;
                let header = s[..open].trim();
                let header_clean = strip_visibility_prefix(header);
                if is_fn_header(&header_clean)
                    || header.starts_with("if ")
                    || header == "else"
                    || header.starts_with("while ")
                    || header == "loop"
                    || header == "unsafe"
                {
                    return Some((header, &s[open + 1..bytes.len() - 1]));
                }
            }
        }
        i += 1;
    }
    None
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

    let old_lines: Vec<&str> = split_diff_lines(old_text);
    let new_lines: Vec<&str> = split_diff_lines(new_text);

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
        let win_end = end_chg
            .saturating_add(context)
            .saturating_add(1)
            .min(ops.len());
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

fn split_diff_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') && lines.last() == Some(&"") {
        lines.pop();
    }
    lines
}

fn compute_diff_ops(old_lines: &[&str], new_lines: &[&str]) -> Vec<DiffOp> {
    let m = old_lines.len();
    let n = new_lines.len();
    if m == 0 {
        return (0..n).map(DiffOp::Insert).collect();
    }
    if n == 0 {
        return (0..m).map(DiffOp::Delete).collect();
    }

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

    let mid_old = &old_lines[prefix..m - suffix];
    let mid_new = &new_lines[prefix..n - suffix];
    let mm = mid_old.len();
    let nn = mid_new.len();

    let mut ops = Vec::with_capacity(m + n);
    for i in 0..prefix {
        ops.push(DiffOp::Equal(i, i));
    }

    if mm == 0 {
        for j in prefix..(n - suffix) {
            ops.push(DiffOp::Insert(j));
        }
    } else if nn == 0 {
        for i in prefix..(m - suffix) {
            ops.push(DiffOp::Delete(i));
        }
    } else if mm.saturating_add(1).saturating_mul(nn.saturating_add(1)) > 2_000_000 {
        for i in prefix..(m - suffix) {
            ops.push(DiffOp::Delete(i));
        }
        for j in prefix..(n - suffix) {
            ops.push(DiffOp::Insert(j));
        }
    } else {
        let stride = nn + 1;
        let mut dp = vec![0usize; (mm + 1) * stride];
        for i in (0..mm).rev() {
            for j in (0..nn).rev() {
                dp[i * stride + j] = if mid_old[i] == mid_new[j] {
                    dp[(i + 1) * stride + (j + 1)] + 1
                } else {
                    dp[(i + 1) * stride + j].max(dp[i * stride + (j + 1)])
                };
            }
        }

        let (mut i, mut j) = (0usize, 0usize);
        while i < mm && j < nn {
            if mid_old[i] == mid_new[j] {
                ops.push(DiffOp::Equal(prefix + i, prefix + j));
                i += 1;
                j += 1;
            } else if dp[(i + 1) * stride + j] >= dp[i * stride + (j + 1)] {
                ops.push(DiffOp::Delete(prefix + i));
                i += 1;
            } else {
                ops.push(DiffOp::Insert(prefix + j));
                j += 1;
            }
        }
        while i < mm {
            ops.push(DiffOp::Delete(prefix + i));
            i += 1;
        }
        while j < nn {
            ops.push(DiffOp::Insert(prefix + j));
            j += 1;
        }
    }

    for k in 0..suffix {
        ops.push(DiffOp::Equal(m - suffix + k, n - suffix + k));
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

fn preprocess_rust_source(rust_src: &str) -> String {
    let without_block_comments = convert_block_comments_to_line_comments(rust_src);
    let mut joined: Vec<String> = Vec::new();
    let mut pending = String::new();
    let mut pending_comments: Vec<String> = Vec::new();
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;

    let flush_pending =
        |joined: &mut Vec<String>, pending: &mut String, pending_comments: &mut Vec<String>| {
            for c in pending_comments.drain(..) {
                joined.push(c);
            }
            if !pending.is_empty() {
                joined.push(std::mem::take(pending));
            }
        };

    for raw in without_block_comments.lines() {
        let trimmed = raw.trim();
        if pending.is_empty() {
            if trimmed.is_empty() {
                if !joined.last().is_some_and(String::is_empty) {
                    joined.push(String::new());
                }
                continue;
            }
            if trimmed.starts_with("//") {
                joined.push(raw.to_string());
                continue;
            }
            let (code_only, trailing) = split_trailing_comment(trimmed);
            let code_trimmed = code_only.trim();
            update_delims(code_trimmed, &mut paren_depth, &mut bracket_depth);
            let needs_where_cont = (code_trimmed.starts_with("fn ")
                || code_trimmed.starts_with("pub fn ")
                || code_trimmed.starts_with("async fn ")
                || code_trimmed.starts_with("pub async fn ")
                || code_trimmed.starts_with("struct ")
                || code_trimmed.starts_with("pub struct ")
                || code_trimmed.starts_with("enum ")
                || code_trimmed.starts_with("pub enum ")
                || code_trimmed.starts_with("trait ")
                || code_trimmed.starts_with("pub trait ")
                || code_trimmed.starts_with("impl ")
                || code_trimmed.starts_with("impl<"))
                && !code_trimmed.ends_with('{')
                && !code_trimmed.ends_with(';');
            if paren_depth > 0 || bracket_depth > 0 || needs_where_cont {
                let indent_len = raw.len() - raw.trim_start().len();
                let leading_ws = &raw[..indent_len];
                pending = format!("{leading_ws}{code_trimmed}");
                if let Some(c) = trailing {
                    let c_trimmed = c.trim();
                    if !c_trimmed.is_empty() {
                        pending_comments.push(format!("{leading_ws}// {c_trimmed}"));
                    }
                }
            } else {
                joined.push(raw.to_string());
            }
        } else if trimmed == "}" {
            flush_pending(&mut joined, &mut pending, &mut pending_comments);
            paren_depth = 0;
            bracket_depth = 0;
            joined.push(raw.to_string());
        } else {
            let (code_only, trailing) = split_trailing_comment(trimmed);
            let code_trimmed = code_only.trim();
            update_delims(code_trimmed, &mut paren_depth, &mut bracket_depth);
            if !code_trimmed.is_empty() {
                pending.push(' ');
                pending.push_str(code_trimmed);
            }
            if let Some(c) = trailing {
                let c_trimmed = c.trim();
                if !c_trimmed.is_empty() {
                    if paren_depth == 0
                        && bracket_depth == 0
                        && (code_trimmed.ends_with('{') || code_trimmed.ends_with(';'))
                    {
                        pending.push_str(" // ");
                        pending.push_str(c_trimmed);
                    } else {
                        pending_comments.push(format!("// {c_trimmed}"));
                    }
                }
            }
            if paren_depth == 0
                && bracket_depth == 0
                && (code_trimmed.ends_with('{') || code_trimmed.ends_with(';'))
            {
                flush_pending(&mut joined, &mut pending, &mut pending_comments);
            }
        }
    }
    flush_pending(&mut joined, &mut pending, &mut pending_comments);
    joined.join("\n")
}

fn convert_block_comments_to_line_comments(src: &str) -> String {
    let bytes = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let mut i = 0usize;
    let mut in_str = false;
    while i < bytes.len() {
        if in_str {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                let ch = src[i + 1..].chars().next().unwrap_or('\0');
                out.push('\\');
                out.push(ch);
                i += 1 + ch.len_utf8();
                continue;
            }
            if bytes[i] == b'"' {
                in_str = false;
            }
            let ch = src[i..].chars().next().unwrap_or('\0');
            out.push(ch);
            i += ch.len_utf8();
            continue;
        }
        if bytes[i] == b'"' {
            in_str = true;
            out.push('"');
            i += 1;
            continue;
        }
        if bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'*') {
            let start = i + 2;
            let mut end = start;
            while end + 1 < bytes.len() && !(bytes[end] == b'*' && bytes[end + 1] == b'/') {
                end += 1;
            }
            let inner = &src[start..end];
            for line in inner.lines() {
                let cleaned = line.trim().trim_start_matches('*').trim();
                if !cleaned.is_empty() {
                    out.push_str("// ");
                    out.push_str(cleaned);
                    out.push('\n');
                }
            }
            i = (end + 2).min(bytes.len());
            continue;
        }
        let ch = src[i..].chars().next().unwrap_or('\0');
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn update_delims(s: &str, paren: &mut usize, bracket: &mut usize) {
    let mut in_str = false;
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_str {
            if ch == '\\' {
                chars.next();
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '/' if chars.peek() == Some(&'/') => break,
            '(' => *paren += 1,
            ')' => *paren = paren.saturating_sub(1),
            '[' => *bracket += 1,
            ']' => *bracket = bracket.saturating_sub(1),
            _ => {}
        }
    }
}

fn convert_where_tail(tail: &str) -> String {
    let t = tail.trim();
    if t.is_empty() {
        return String::new();
    }
    let Some(rest) = t.strip_prefix("where ") else {
        return String::new();
    };
    let preds: Vec<String> = split_top_level_commas(rest)
        .into_iter()
        .filter(|p| !p.trim().is_empty())
        .map(|p| {
            if let Some((lhs, rhs)) = split_top_level_colon(p.trim()) {
                let bounds: Vec<String> = rhs
                    .split('+')
                    .map(|b| convert_type_expr(b.trim()))
                    .collect();
                format!("{}: {}", convert_type_expr(lhs.trim()), bounds.join(" + "))
            } else {
                convert_type_expr(p.trim())
            }
        })
        .collect();
    format!(" where {}", preds.join(", "))
}

fn convert_header_with_where(line: &str) -> String {
    if let Some(idx) = line.find(" where ") {
        let head = convert_generic_header(line[..idx].trim());
        let tail = convert_where_tail(line[idx..].trim());
        format!("{head}{tail}")
    } else {
        convert_generic_header(line)
    }
}

fn convert_impl_header_with_where(line: &str) -> String {
    if let Some(idx) = line.find(" where ") {
        let head = convert_type_angles_outside_fn(line[..idx].trim());
        let tail = convert_where_tail(line[idx..].trim());
        format!("{head}{tail}")
    } else {
        convert_type_angles_outside_fn(line)
    }
}

fn convert_const_or_static(rest: &str) -> String {
    if let Some((lhs, rhs)) = split_top_level_eq(rest) {
        let rhs_conv = convert_expr_tokens(rhs.trim());
        if let Some((name, ty)) = split_top_level_colon(lhs.trim()) {
            format!(
                "{}: {} = {rhs_conv}",
                name.trim(),
                convert_type_expr(ty.trim())
            )
        } else {
            format!("{} = {rhs_conv}", lhs.trim())
        }
    } else {
        rest.trim().to_string()
    }
}

struct GitDiffEntry {
    rel_path: String,
    sr_path: String,
    start_line: usize,
    diff: String,
}

fn collect_git_diff_entries(
    repo_dir: &Path,
    rev_range: Option<&str>,
) -> Result<Vec<GitDiffEntry>, String> {
    if let Some(rev) = rev_range {
        if rev.starts_with('-') || rev.contains('\0') {
            return Err("invalid git revision range".to_string());
        }
    }
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(repo_dir).arg("diff").arg("--name-status");
    if let Some(rev) = rev_range {
        cmd.arg(rev);
    }
    let out = cmd
        .output()
        .map_err(|e| format!("failed to invoke git diff: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).into_owned());
    }

    let mut entries = Vec::new();
    let status_text = String::from_utf8_lossy(&out.stdout);
    let (old_rev, new_rev_opt) = match rev_range {
        Some(rev) => {
            if let Some((a, b)) = rev.split_once("...") {
                (a.to_string(), Some(b.to_string()))
            } else if let Some((a, b)) = rev.split_once("..") {
                (a.to_string(), Some(b.to_string()))
            } else {
                (rev.to_string(), None)
            }
        }
        None => ("HEAD".to_string(), None),
    };

    for line in status_text.lines() {
        let mut parts = line.split('\t');
        let Some(code) = parts.next() else {
            continue;
        };
        let path_str = if code.starts_with('R') {
            parts.next();
            parts.next()
        } else {
            parts.next()
        };
        let Some(rel) = path_str else {
            continue;
        };
        if !rel.ends_with(".rs") {
            continue;
        }
        let old_rs = git_show_blob(repo_dir, &old_rev, rel).unwrap_or_default();
        let new_rs = match &new_rev_opt {
            Some(nr) => git_show_blob(repo_dir, nr, rel).unwrap_or_default(),
            None => fs::read_to_string(repo_dir.join(rel)).unwrap_or_default(),
        };
        let old_sr = convert_rust_to_simplerust(&old_rs)
            .unwrap_or_else(|_| format!("# [simplerust-reverse fallback]\n{old_rs}"));
        let new_sr = convert_rust_to_simplerust(&new_rs)
            .unwrap_or_else(|_| format!("# [simplerust-reverse fallback]\n{new_rs}"));
        let sr_rel = rel.strip_suffix(".rs").unwrap_or(rel);
        let sr_path = format!("{sr_rel}.sr");
        let diff = unified_diff(
            &format!("a/{sr_path}"),
            &format!("b/{sr_path}"),
            &old_sr,
            &new_sr,
            3,
        );
        if !diff.is_empty() {
            let start_line = parse_first_hunk_new_line(&diff).unwrap_or(1);
            entries.push(GitDiffEntry {
                rel_path: rel.to_string(),
                sr_path,
                start_line,
                diff,
            });
        }
    }
    Ok(entries)
}

fn parse_first_hunk_new_line(diff: &str) -> Option<usize> {
    for line in diff.lines() {
        if let Some(after_plus) = line.strip_prefix("@@ ").and_then(|s| s.split('+').nth(1)) {
            let num: String = after_plus
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if let Ok(n) = num.parse::<usize>() {
                return Some(n.max(1));
            }
        }
    }
    None
}

fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

/// Renders a git diff (`git diff --name-status`) of changed `.rs` files into readable SimpleRust unified hunks.
pub fn review_git_diff(repo_dir: &Path, rev_range: Option<&str>) -> Result<String, String> {
    let entries = collect_git_diff_entries(repo_dir, rev_range)?;
    let sections: Vec<String> = entries.into_iter().map(|e| e.diff).collect();
    Ok(sections.join("\n"))
}

/// Renders a git diff of `.rs` files as a PR-ready Markdown report with SimpleRust hunks.
pub fn review_git_diff_markdown(
    repo_dir: &Path,
    rev_range: Option<&str>,
) -> Result<String, String> {
    let entries = collect_git_diff_entries(repo_dir, rev_range)?;
    if entries.is_empty() {
        return Ok("## SimpleRust PR Review\n\nNo changed `.rs` files found.\n".to_string());
    }
    let mut md = format!(
        "## SimpleRust PR Review ({} Rust file(s))\n\n",
        entries.len()
    );
    for entry in entries {
        md.push_str(&format!(
            "### `{}` → `{}`\n\n```diff\n{}```\n\n",
            entry.rel_path, entry.sr_path, entry.diff
        ));
    }
    Ok(md)
}

/// Renders a git diff of `.rs` files as a SARIF 2.1.0 report containing SimpleRust review views.
pub fn review_git_diff_sarif(repo_dir: &Path, rev_range: Option<&str>) -> Result<String, String> {
    let entries = collect_git_diff_entries(repo_dir, rev_range)?;
    let results: Vec<String> = entries
        .into_iter()
        .map(|e| {
            let msg = format!("SimpleRust PR review ({}):\n{}", e.sr_path, e.diff);
            format!(
                "{{\"ruleId\":\"SR-REVIEW-001\",\"level\":\"note\",\"message\":{{\"text\":\"{}\"}},\"locations\":[{{\"physicalLocation\":{{\"artifactLocation\":{{\"uri\":\"{}\"}},\"region\":{{\"startLine\":{}}}}}}}]}}",
                escape_json_str(&msg),
                escape_json_str(&e.rel_path),
                e.start_line
            )
        })
        .collect();
    Ok(format!(
        "{{\"$schema\":\"https://raw.githubusercontent.com/oasis-tcs/sarif-spec/main/sarif-2.1/schema/sarif-schema-2.1.0.json\",\"version\":\"2.1.0\",\"runs\":[{{\"tool\":{{\"driver\":{{\"name\":\"simplerust\",\"informationUri\":\"https://github.com/samarthmahendraneu/simple-rust\",\"rules\":[{{\"id\":\"SR-REVIEW-001\",\"shortDescription\":{{\"text\":\"SimpleRust readable PR diff view\"}}}}]}}}},\"results\":[{}]}}]}}\n",
        results.join(",")
    ))
}

fn git_show_blob(repo_dir: &Path, rev: &str, rel_path: &str) -> Option<String> {
    let spec = format!("{rev}:{rel_path}");
    let out = Command::new("git")
        .arg("-C")
        .arg(repo_dir)
        .arg("show")
        .arg(&spec)
        .output()
        .ok()?;
    if out.status.success() {
        Some(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        None
    }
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
    fn preserves_fn_arrows_double_borrows_closures_and_char_literals() {
        let rust = "\
pub fn apply(f: &dyn Fn(i32) -> i32, items: Vec<&mut i32>) -> Result<(), &'static str> {
    let bang = '!'; // check & not !
    let zero = || 42;
    let mapped = items.iter().collect::<Vec<&i32>>();
    let dbl = &&zero();
    return Ok(());
}
";
        let sr = convert_rust_to_simplerust(rust).expect("convert complex ok");
        assert!(sr.contains("f: borrow dynamic Fn(Int32) -> Int32"));
        assert!(sr.contains("items: Vector[borrow mutable Int32]"));
        assert!(sr.contains("-> Result[(), borrow lifetime static str]:"));
        assert!(sr.contains("let bang = '!' # check & not !"));
        assert!(sr.contains("let zero = lambda() => 42"));
        assert!(sr.contains("collect[Vector[borrow Int32]]()"));
        assert!(sr.contains("let dbl = borrow borrow zero()"));
    }

    #[test]
    fn rejects_malformed_enum_and_deep_brace_nesting_safely() {
        assert!(convert_rust_to_simplerust("").expect("empty").is_empty());
        assert!(convert_rust_to_simplerust("enum E {\n A) B(\n}\n").is_ok());
        assert!(convert_rust_to_simplerust("use } {;\n").is_ok());
        let too_deep = "{\n".repeat(130) + &("}\n".repeat(130));
        assert!(convert_rust_to_simplerust(&too_deep).is_err());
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
        assert!(unified_diff("a/main.sr", "b/main.sr", "", "x\ny\n", 3).contains("@@ -0,0 +1,2 @@"));
        assert!(!unified_diff("a/main.sr", "b/main.sr", old, new, usize::MAX).is_empty());
    }

    #[test]
    fn preserves_inline_comments_across_multiline_signatures_and_collapses_blanks() {
        let rust = "\
pub fn add_pair(
    a: i32, // first operand
    b: i32, // second operand
) -> i32 {


    let sum = a + b; // inline sum note
    return sum;
}
";
        let sr = convert_rust_to_simplerust(rust).expect("convert multiline inline comment");
        assert!(sr.contains("# first operand"));
        assert!(sr.contains("# second operand"));
        assert!(sr.contains("public function add_pair(a: Int32, b: Int32) -> Int32:"));
        assert!(sr.contains("let sum = a + b # inline sum note"));
        assert!(!sr.contains("\n\n\n"));
    }
}
