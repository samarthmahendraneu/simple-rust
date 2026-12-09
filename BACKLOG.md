# SimpleRust Engineering Backlog

Ordered by priority and mapped to owning factory roles.

## P0 — Immediate Next Cycle (Ecosystem & Language Polish)
1. **`where` clauses and tuple structs** (`struct Wrapper(Int32)`) — *Compiler Engineer + Transpiler Engineer*
2. **Or-patterns (`case 1 | 2:`) and struct pattern destructuring (`case Point { x, y }:`)** — *Compiler Engineer + Transpiler Engineer*
3. **External `extern "C"` blocks & concurrency conformance tests (`std.thread`)** — *Rust Ecosystem Engineer + Verification Engineer*
4. **LSP hover/go-to-definition** in `crates/simplerust-cli/src/lsp.rs` — *Developer Experience Engineer*

## P1 — External Crate Corpus & Macro Compatibility
5. **External crate test suite** (`serde`, `clap`, `tokio` via Cargo bridge in online CI) — *Rust Ecosystem Engineer*
6. **Declarative macro invocation syntax & native-Rust escape block ADR** — *Principal Language Architect*
7. **Multi-target `@cfg(...)` conditional compilation test matrix** — *Verification Engineer*

## P2 — Hardening & Scale
8. **`cargo-fuzz` LibFuzzer target** for `simplerust-lexer` + `simplerust-parser` — *Security & Reliability Engineer*
9. **Column-accurate `SourceMap` spans** for `rustc` diagnostic remapping — *Developer Experience Engineer*
10. **Expanded `simplerust-reverse` AST/syn-equivalent parser** for complex real-world crates — *Reverse Transpiler Engineer*
