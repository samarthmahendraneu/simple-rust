# SimpleRust Compiler Architecture

## 1. Pipeline Overview

SimpleRust is implemented in Rust as a zero-external-dependency source-to-source compiler frontend targeting `rustc` (and Cargo in Phase 4).

```text
  SimpleRust source (.sr)
            │
            ▼
  [simplerust-lexer]         Tokenization + Python indentation stack (INDENT/DEDENT)
            │
            ▼
  [simplerust-parser]        Recursive-descent + Pratt expression parser -> AST
            │
            ▼
  [simplerust-codegen]       Semantic-preserving Rust lowering + Line-to-Span SourceMap
            │
            ▼
  Generated Rust (.rs) ──▶ [rustc] ──▶ Native Binary / Diagnostics (remapped via SourceMap)
```

## 2. Crate Dependency Graph

```text
  simplerust-diagnostics  (Span, LineCol, SourceFile, Diagnostic)
           ▲
           ├── simplerust-ast      (Spanned AST definitions)
           ├── simplerust-lexer    (Tokens, Indentation stack)
           ├── simplerust-parser   (Tokens -> Program AST)
           ├── simplerust-codegen  (Program AST -> Rust + SourceMap)
           │
  simplerust-reverse      (Experimental Rust -> SimpleRust prototype)
           ▲
           └── simplerust-cli      (CLI + rustc driver + diagnostic remapper)
```

Every crate enforces `#![forbid(unsafe_code)]` via `[workspace.lints.rust]` and uses **zero third-party crate dependencies**, minimizing supply-chain surface and ensuring deterministic offline builds.

## 3. Source-Mapped Diagnostics

`simplerust-codegen` records a `SourceMap` mapping every emitted Rust line number (1-based) to the originating SimpleRust `Span`. When `simplerust check` or `simplerust build` invokes `rustc`, `simplerust-cli` intercepts `rustc` stderr lines referencing the temporary `.rs` file and remaps line numbers back to the original `.sr` file and line.

## 4. Security & Reliability Invariants

- **Stack Safety:** Lexer indentation stack depth is bounded at 128 levels; parser nesting depth (`parse_expr`, `parse_unary_expr`, `parse_type`, `parse_block`, `parse_pattern`) is bounded at 96 levels (`E0100`).
- **Temp File Hygiene:** `simplerust check` and `simplerust run` use PID + atomic-counter unique paths inside `std::env::temp_dir()` cleaned up on drop.
- **Path Traversal Guard:** `simplerust new <name>` accepts only `[A-Za-z0-9_-]` project names.
- **Memory Safety:** `#![forbid(unsafe_code)]` across the entire compiler workspace.
