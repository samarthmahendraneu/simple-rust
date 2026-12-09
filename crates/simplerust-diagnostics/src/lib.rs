use std::fmt;

/// Byte offset range in a source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    pub const fn merge(self, other: Self) -> Self {
        let start = if self.start < other.start {
            self.start
        } else {
            other.start
        };
        let end = if self.end > other.end {
            self.end
        } else {
            other.end
        };
        Self { start, end }
    }
}

/// 1-based line and column coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LineCol {
    pub line: usize,
    pub col: usize,
}

/// In-memory source file with precomputed line-start byte offsets.
#[derive(Debug, Clone)]
pub struct SourceFile {
    pub name: String,
    pub source: String,
    line_starts: Vec<usize>,
}

impl SourceFile {
    pub fn new(name: impl Into<String>, source: impl Into<String>) -> Self {
        let name = name.into();
        let source = source.into();
        let mut line_starts = vec![0];
        let bytes = source.as_bytes();
        let mut idx = 0;
        while idx < bytes.len() {
            if bytes[idx] == b'\n' || (bytes[idx] == b'\r' && bytes.get(idx + 1) != Some(&b'\n')) {
                line_starts.push(idx + 1);
            }
            idx += 1;
        }
        Self {
            name,
            source,
            line_starts,
        }
    }

    /// Maps a byte offset (clamped to source length) to 1-based line and column.
    pub fn line_col(&self, byte_offset: usize) -> LineCol {
        let clamped = byte_offset.min(self.source.len());
        let line_idx = match self.line_starts.binary_search(&clamped) {
            Ok(exact) => exact,
            Err(insert_pos) => insert_pos.saturating_sub(1),
        };
        let line_start = self.line_starts[line_idx];
        // Snap to valid char boundary defensively in case an offset lands mid-codepoint.
        let mut safe_end = clamped;
        while safe_end > line_start && !self.source.is_char_boundary(safe_end) {
            safe_end -= 1;
        }
        let col = self.source[line_start..safe_end].chars().count() + 1;
        LineCol {
            line: line_idx + 1,
            col,
        }
    }

    /// Returns the text of a 1-based line without trailing `\r` or `\n`.
    pub fn line_text(&self, line: usize) -> &str {
        if line == 0 || line > self.line_starts.len() {
            return "";
        }
        let start = self.line_starts[line - 1];
        let raw_end = if line < self.line_starts.len() {
            self.line_starts[line]
        } else {
            self.source.len()
        };
        self.source[start..raw_end].trim_end_matches(['\r', '\n'])
    }
}

/// Severity level for compiler diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Note,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Severity::Error => write!(f, "error"),
            Severity::Warning => write!(f, "warning"),
            Severity::Note => write!(f, "note"),
        }
    }
}

/// Structured compiler diagnostic with source span and optional hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub severity: Severity,
    pub message: String,
    pub span: Span,
    pub hint: Option<String>,
}

impl Diagnostic {
    pub fn error(code: &'static str, message: impl Into<String>, span: Span) -> Self {
        Self {
            code,
            severity: Severity::Error,
            message: message.into(),
            span,
            hint: None,
        }
    }

    pub fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// Renders a rustc-style multi-line diagnostic snippet against `file`.
    pub fn render(&self, file: &SourceFile) -> String {
        let start_lc = file.line_col(self.span.start);
        let end_lc = file.line_col(self.span.end.max(self.span.start));
        let line_str = file.line_text(start_lc.line);
        let line_num_width = start_lc.line.to_string().len();
        let pad = " ".repeat(line_num_width);

        let caret_len = if start_lc.line == end_lc.line && end_lc.col > start_lc.col {
            end_lc.col - start_lc.col
        } else {
            1
        };
        let caret_offset = " ".repeat(start_lc.col.saturating_sub(1));
        let carets = "^".repeat(caret_len);

        let mut out = format!(
            "{}[{}]: {}\n{}--> {}:{}:{}\n{} |\n{:>width$} | {}\n{} | {}{}",
            self.severity,
            self.code,
            self.message,
            pad,
            file.name,
            start_lc.line,
            start_lc.col,
            pad,
            start_lc.line,
            line_str,
            pad,
            caret_offset,
            carets,
            width = line_num_width
        );

        if let Some(hint) = &self.hint {
            out.push_str(&format!("\n{} = help: {}", pad, hint));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_single_and_multiline_offsets() {
        let file = SourceFile::new("test.sr", "let x = 1\nlet café = 2\n");
        assert_eq!(file.line_col(0), LineCol { line: 1, col: 1 });
        assert_eq!(file.line_col(4), LineCol { line: 1, col: 5 });
        // Line 2 starts at byte 10 ("let café = 2")
        assert_eq!(file.line_col(10), LineCol { line: 2, col: 1 });
        // 'é' is 2 bytes at offset 17..19, '=' is at offset 20 (char col 10)
        assert_eq!(file.line_col(20), LineCol { line: 2, col: 10 });
        assert_eq!(file.line_text(2), "let café = 2");
    }

    #[test]
    fn handles_eof_and_renders_hint() {
        let src = "function main():\n    return";
        let file = SourceFile::new("eof.sr", src);
        let lc = file.line_col(src.len() + 10);
        assert_eq!(lc, LineCol { line: 2, col: 11 });

        let diag = Diagnostic::error("E0101", "expected ':'", Span::new(10, 14))
            .with_hint("add ':' after parameter list");
        let rendered = diag.render(&file);
        assert!(rendered.contains("error[E0101]: expected ':'"));
        assert!(rendered.contains("eof.sr:1:11"));
        assert!(rendered.contains("^^^^"));
        assert!(rendered.contains("help: add ':' after parameter list"));
    }
}
