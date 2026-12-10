# SimpleRust Engineering Backlog

Ordered by priority and mapped to owning factory roles. Aligned with Phases 8–10 in [ROADMAP.md](ROADMAP.md).

## Completed in `v0.4.0` (Tier-0 Service Readiness)
- [x] `where` clauses, tuple structs (`struct Meters(Int32)`), `if let` / `while let` / `let ... else`, or-patterns, struct patterns, `const`/`static`, `extern "C":` blocks, `borrow lifetime a [mutable] self`, `Holder[lifetime a]`
- [x] Balanced macro invocations (`vec![]`, `format!()`, `assert!()`) & indented `rust:` raw escape blocks
- [x] Standalone `#` comment preservation (`# SAFETY:` -> `// SAFETY:`) across compilation and `simplerust eject`
- [x] Multi-crate Cargo `[workspace]` bridge & `eject` mixing `.sr` and `.rs` crates with path rewriting & `--online` flag
- [x] Machine-readable `.simplerust-sourcemap.json` + `simplerust symbolize` for production Rust backtrace mapping
- [x] Semantic LSP endpoints (`textDocument/documentSymbol`, `hover`, `definition`, `completion`)
- [x] Conformance & differential concurrency suites (`std.thread.spawn`, `Arc`, `Mutex`, `mpsc.channel`)
- [x] Upgraded `simplerust-reverse` + `simplerust review --git` + `simplerust roundtrip-check`

## P0 — Next Cycle (`v0.5.0`)
1. **Online `crates.io` Ecosystem CI Suite** (`serde`, `thiserror`, `clap`, `tokio`) using `--online` in network-enabled CI — *Rust Ecosystem Engineer + Verification Engineer*
2. **Native DWARF / `#line` Debuginfo Bridge** alongside `.simplerust-sourcemap.json` for native breakpoints — *Developer Experience Engineer + Compiler Engineer*
3. **Full Lossless CST Trivia Preservation** in `simplerust-reverse` (inline end-of-line comments, formatting preservation) & SARIF/Markdown PR output — *Reverse Transpiler Engineer*

## P1 — Hardening & Ecosystem Parity (`v0.6.0`–`v1.0.0`)
4. **Native `macro_rules!` Bridge** and multi-target `@cfg` CI verification matrix — *Rust Ecosystem Engineer*
5. **`cargo-fuzz` LibFuzzer Continuous Fuzzing** across lexer, parser, codegen, and reverse transpiler — *Security & Reliability Engineer*
6. **Large-Scale `crates.io` Round-Trip Corpus (`rs -> sr -> rs`)** — *Verification Engineer + Reverse Transpiler Engineer*
