# SimpleRust Engineering Backlog

Ordered by priority and mapped to owning factory roles. Aligned with Phases 8–10 in [ROADMAP.md](ROADMAP.md).

## P0 — Immediate Next Cycle (v0.4.0 Bidirectional Parity)
1. **`where` clauses, tuple structs, and `if let`/`while let`** (`SimpleRust -> Rust` & `Rust -> SimpleRust`) — *Compiler Engineer + Transpiler Engineer + Reverse Transpiler Engineer*
2. **Or-patterns (`case 1 | 2:`) and struct pattern destructuring (`case Point { x, y }:`)** — *Compiler Engineer + Transpiler Engineer*
3. **Span-aware Rust CST / multi-line signature & macro invocation support in `simplerust-reverse`** — *Reverse Transpiler Engineer*
4. **Comment preservation & clean idiomatic formatting inside `simplerust eject`** — *Transpiler Engineer + Developer Experience Engineer*

## P1 — Cargo Workspaces, External Crates & Review Automation (v0.5.0–v0.6.0)
5. **`simplerust review --git <base>..<head>` & GitHub PR diff Action** — *Reverse Transpiler Engineer + Developer Experience Engineer*
6. **External crate & workspace test suite** (`serde`, `clap`, `tokio` via Cargo bridge + CI `eject` gate) — *Rust Ecosystem Engineer*
7. **Native-Rust escape block ADR & macro compatibility (`macro_rules!`, proc-macro attributes)** — *Principal Language Architect + Rust Ecosystem Engineer*
8. **External `extern "C"` blocks & concurrency conformance tests (`std.thread`)** — *Rust Ecosystem Engineer + Verification Engineer*

## P2 — IDE Semantic Tooling, Debugging & Security Scale (v0.7.0–v1.0.0)
9. **LSP hover, go-to-definition, and completions** in `crates/simplerust-cli/src/lsp.rs` — *Developer Experience Engineer*
10. **Column-accurate `SourceMap` spans & debugger integration** — *Developer Experience Engineer + Compiler Engineer*
11. **`cargo-fuzz` LibFuzzer targets** for lexer, parser, codegen, and reverse transpiler — *Security & Reliability Engineer*
12. **Real-world crates.io round-trip corpus (`rs -> sr -> rs`)** — *Verification Engineer + Reverse Transpiler Engineer*
