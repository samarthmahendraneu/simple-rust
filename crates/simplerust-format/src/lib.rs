//! Canonical formatter for SimpleRust (`.sr`) source files.

use simplerust_diagnostics::SourceFile;
use simplerust_lexer::lex;
use simplerust_parser::parse;

/// Formats valid SimpleRust source code using 4-space indentation, trimmed
/// trailing whitespace, collapsed redundant blank lines, and a trailing newline.
pub fn format_source(source: &str) -> Result<String, String> {
    let sf = SourceFile::new("<format>", source);
    let tokens = lex(source).map_err(|diags| {
        diags
            .into_iter()
            .map(|d| d.render(&sf))
            .collect::<Vec<_>>()
            .join("\n\n")
    })?;
    let _ = parse(&tokens).map_err(|diags| {
        diags
            .into_iter()
            .map(|d| d.render(&sf))
            .collect::<Vec<_>>()
            .join("\n\n")
    })?;

    let normalized = source.replace("\r\n", "\n").replace('\r', "\n");
    let mut indent_stack: Vec<usize> = vec![0];
    let mut out_lines: Vec<String> = Vec::new();
    let mut consecutive_blanks = 0usize;
    let mut paren_depth: usize = 0;
    let mut raw_rust_base: Option<(usize, usize, Option<usize>)> = None;

    for raw_line in normalized.split('\n') {
        let trimmed_end = raw_line.trim_end();
        if let Some((base_spaces, base_level, mut first_body)) = raw_rust_base {
            if trimmed_end.is_empty() {
                if !out_lines.is_empty() && consecutive_blanks == 0 {
                    out_lines.push(String::new());
                    consecutive_blanks += 1;
                }
                continue;
            }
            let leading_spaces = trimmed_end.bytes().take_while(|b| *b == b' ').count();
            if leading_spaces > base_spaces {
                consecutive_blanks = 0;
                let strip = match first_body {
                    Some(fb) => fb.min(leading_spaces),
                    None => {
                        first_body = Some(leading_spaces);
                        raw_rust_base = Some((base_spaces, base_level, first_body));
                        leading_spaces
                    }
                };
                let rel = &trimmed_end[strip..];
                out_lines.push(format!("{}{rel}", "    ".repeat(base_level + 1)));
                continue;
            }
            raw_rust_base = None;
        }
        if trimmed_end.is_empty() {
            if !out_lines.is_empty() && consecutive_blanks == 0 {
                out_lines.push(String::new());
                consecutive_blanks += 1;
            }
            continue;
        }
        consecutive_blanks = 0;

        let leading_spaces = trimmed_end.bytes().take_while(|b| *b == b' ').count();
        let body = &trimmed_end[leading_spaces..];
        let is_plain_comment =
            body.starts_with('#') && (!body.starts_with("##") || body.starts_with("###"));

        if paren_depth == 0 {
            let level = if is_plain_comment {
                indent_stack
                    .iter()
                    .rposition(|&spaces| spaces <= leading_spaces)
                    .unwrap_or(0)
            } else {
                let current = *indent_stack.last().unwrap_or(&0);
                if leading_spaces > current {
                    indent_stack.push(leading_spaces);
                } else if leading_spaces < current {
                    while indent_stack.last().copied().unwrap_or(0) > leading_spaces {
                        indent_stack.pop();
                    }
                }
                indent_stack.len().saturating_sub(1)
            };
            out_lines.push(format!("{}{body}", "    ".repeat(level)));
            if body == "rust:" || (body.starts_with("macro ") && body.ends_with(':')) {
                raw_rust_base = Some((leading_spaces, level, None));
            }
        } else {
            let next_depth = update_bracket_depth(paren_depth, body);
            let level = if next_depth < paren_depth && body.starts_with([')', ']', '}']) {
                indent_stack.len().saturating_sub(1)
            } else {
                indent_stack.len()
            };
            out_lines.push(format!("{}{body}", "    ".repeat(level)));
            paren_depth = next_depth;
            continue;
        }

        paren_depth = update_bracket_depth(paren_depth, body);
    }

    while out_lines.last().is_some_and(|l| l.is_empty()) {
        out_lines.pop();
    }

    let mut result = out_lines.join("\n");
    result.push('\n');

    // Verify formatted code remains lex/parse identical-valid.
    let check_tokens = lex(&result).map_err(|_| "formatter produced invalid tokens".to_string())?;
    parse(&check_tokens).map_err(|_| "formatter produced unparseable output".to_string())?;
    Ok(result)
}

fn update_bracket_depth(mut depth: usize, line: &str) -> usize {
    let mut in_str = false;
    let mut in_char = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_str {
            if ch == '\\' {
                chars.next();
            } else if ch == '"' {
                in_str = false;
            }
            continue;
        }
        if in_char {
            if ch == '\\' {
                chars.next();
            } else if ch == '\'' {
                in_char = false;
            }
            continue;
        }
        match ch {
            '"' => in_str = true,
            '\'' => in_char = true,
            '#' => break,
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_indentation_and_is_idempotent() {
        let messy =
            "public function main():   \n  let x = 1\n\n\n  if x == 1:\n    print(\"{}\", x)  \n\n";
        let once = format_source(messy).expect("format ok");
        assert_eq!(
            once,
            "public function main():\n    let x = 1\n\n    if x == 1:\n        print(\"{}\", x)\n"
        );
        let twice = format_source(&once).expect("idempotent format ok");
        assert_eq!(once, twice);
    }

    #[test]
    fn preserves_block_indent_across_plain_comments_and_char_literals() {
        let src = "\
function demo(
  x: Int32
):
# unindented note
  let c = '('
  if x > 0:
    print(\"{} {}\", x, c)
";
        let formatted = format_source(src).expect("format ok");
        let expected = "\
function demo(
    x: Int32
):
# unindented note
    let c = '('
    if x > 0:
        print(\"{} {}\", x, c)
";
        assert_eq!(formatted, expected);
        assert_eq!(format_source(&formatted).expect("idempotent"), formatted);
    }
}
