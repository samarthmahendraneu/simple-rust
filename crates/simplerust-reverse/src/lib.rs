//! Experimental Phase 1 Rust-to-SimpleRust reverse transpiler prototype.
//!
//! Converts a core subset of Rust (imports, functions, bindings, borrows,
//! control flow, and `println!`) into indentation-based SimpleRust (`.sr`).

/// Converts a supported subset of Rust source code into SimpleRust.
pub fn convert_rust_to_simplerust(rust_src: &str) -> Result<String, String> {
    let mut out = Vec::new();
    let mut indent: usize = 0;

    for raw_line in rust_src.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            out.push(String::new());
            continue;
        }

        // Preserve comments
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

        // Handle closing brace / else-if / else
        let mut line = trimmed.to_string();
        if line == "}" {
            indent = indent.saturating_sub(1);
            continue;
        }
        if let Some(rest) = line.strip_prefix("} else if ") {
            indent = indent.saturating_sub(1);
            let cond = rest.trim_end_matches('{').trim();
            let conv_cond = convert_expr_tokens(cond);
            out.push(format!("{}elif {}:", "    ".repeat(indent), conv_cond));
            indent += 1;
            continue;
        }
        if line == "} else {" || line == "} else" {
            indent = indent.saturating_sub(1);
            out.push(format!("{}else:", "    ".repeat(indent)));
            indent += 1;
            continue;
        }

        let opens_block = line.ends_with('{');
        if opens_block {
            line = line[..line.len() - 1].trim_end().to_string();
        }
        if line.ends_with(';') {
            line.pop();
            line = line.trim_end().to_string();
        }

        let converted = convert_statement_or_header(&line, opens_block)?;
        out.push(format!("{}{}", "    ".repeat(indent), converted));
        if opens_block {
            indent += 1;
        }
    }

    if indent != 0 {
        return Err(format!(
            "unbalanced braces in Rust input (remaining depth {indent})"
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

fn convert_statement_or_header(line: &str, opens_block: bool) -> Result<String, String> {
    if let Some(rest) = line.strip_prefix("use ") {
        return Ok(convert_use(rest));
    }

    if line.starts_with("pub fn ") || line.starts_with("fn ") {
        return Ok(convert_fn_header(line));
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

fn convert_fn_header(line: &str) -> String {
    let (is_pub, rest) = if let Some(r) = line.strip_prefix("pub fn ") {
        (true, r)
    } else if let Some(r) = line.strip_prefix("fn ") {
        (false, r)
    } else {
        (false, line)
    };

    let prefix = if is_pub {
        "public function "
    } else {
        "function "
    };
    let mut converted = String::new();
    if let Some(paren_start) = rest.find('(') {
        let name_and_gen = rest[..paren_start].trim();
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
            converted.push_str(&format!("{prefix}{name_and_gen}({params}){ret}:"));
            return converted;
        }
    }
    format!("{prefix}{rest}:")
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
    let mut t = ty.trim().to_string();
    if let Some(rest) = t.strip_prefix("&mut ") {
        return format!("borrow mutable {}", convert_type_expr(rest));
    }
    if let Some(rest) = t.strip_prefix('&') {
        return format!("borrow {}", convert_type_expr(rest.trim()));
    }
    t = t
        .replace("Vec<", "Vector[")
        .replace("HashMap<", "HashMap[")
        .replace("Option<", "Option[")
        .replace("Result<", "Result[")
        .replace('>', "]");
    t = replace_type_word(&t, "i8", "Int8");
    t = replace_type_word(&t, "i16", "Int16");
    t = replace_type_word(&t, "i32", "Int32");
    t = replace_type_word(&t, "i64", "Int64");
    t = replace_type_word(&t, "u8", "UInt8");
    t = replace_type_word(&t, "u16", "UInt16");
    t = replace_type_word(&t, "u32", "UInt32");
    t = replace_type_word(&t, "u64", "UInt64");
    t = replace_type_word(&t, "usize", "USize");
    t = replace_type_word(&t, "isize", "ISize");
    t = replace_type_word(&t, "f32", "Float32");
    t = replace_type_word(&t, "f64", "Float64");
    t = replace_type_word(&t, "bool", "Bool");
    t = replace_type_word(&t, "char", "Char");
    t.replace("::", ".")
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
                out.push('\\');
                out.push(bytes[i + 1] as char);
                i += 2;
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
        } else if expr[i..].starts_with("::<") {
            out.push('[');
            i += "::<".len();
            if let Some(gt) = expr[i..].find(">::new()") {
                let inner = convert_type_expr(&expr[i..i + gt]);
                out.push_str(&inner);
                out.push_str("]()");
                i += gt + ">::new()".len();
            }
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
}
