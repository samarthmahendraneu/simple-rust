# SimpleRust Engineering Backlog

Ordered by priority and mapped to owning factory roles. Aligned with Phases 8–10 in [ROADMAP.md](ROADMAP.md).

## Completed Across `v0.4.0` – `v1.0.0` (All Roadmap Phases Complete)
- [x] **v0.4.0 (Tier-0 Service Readiness):** `where` clauses, tuple structs, `if let` / `while let` / `let ... else`, or-patterns, struct patterns, `const`/`static`, `extern "C":` blocks, `borrow lifetime a [mutable] self`, `Holder[lifetime a]`, balanced macro invocations, indented `rust:` raw blocks, `# SAFETY:` preservation, mixed Cargo `[workspace]` bridge & `eject`, `.simplerust-sourcemap.json` + `symbolize`, semantic LSP, concurrency conformance/differential suites, `review --git` & `roundtrip-check`
- [x] **v0.5.0 (Lossless Inline Trivia, PR Review & Proc-Macro Ecosystem):** Inline comment hoisting across multi-line signatures, `review --git --format markdown|sarif` (SARIF 2.1.0), offline procedural macro (`derive`/`attribute`/`function-like`) workspace tests, and `--online` `crates.io` verification script + `tests/ecosystem/serde_demo/`
- [x] **v0.6.0 (`19/19` Full Rust Compatibility):** Native contextual `macro <name>:` declarative macro blocks & item-position macro calls (`ADR-009`), async runtime conformance/differential suite, multi-predicate `@cfg(...)` & Cargo `[features]` verification (`19/19` Supported)
- [x] **v0.7.0 (Rich Semantic LSP):** Full formatted AST signatures on `hover`, `signatureHelp`, cross-module `references`, validated `rename`, `codeAction`, and `didSave` `rustc` diagnostics
- [x] **v0.8.0 (SourceMap v2 & DWARF Debug Bridge):** Column-accurate `SourceMap` v2 (`ColumnMapping`, `lookup_rust_line_col`), `build --debug-map`, `simplerust bp`, and [tooling/debug/simplerust_lldb.py](tooling/debug/simplerust_lldb.py)
- [x] **v0.9.0 (Scale Verification & Security Hardening):** 10,000-input multi-crate fuzzing + `tests/fuzz/` LibFuzzer harnesses, `25/25 (100.0%)` `tests/corpus/` behavioral parity, security boundary tests, fresh `fib(35)` benchmark
- [x] **v1.0.0 (General Availability & Enterprise Stability):** Frozen `.sr` 1.x compatibility guarantee ([docs/STABILITY.md](docs/STABILITY.md), [ADR-010](docs/decisions/ADR-010-v1-stability-and-compatibility-guarantee.md)), multi-OS release packaging workflows (`.github/workflows/ci.yml`, `.github/workflows/release.yml`, `scripts/package-release.sh`), and enterprise GitHub Actions templates ([docs/ci-templates/](docs/ci-templates/))

## Post-1.0 Maintenance Queue
1. **IDE Marketplace Publishing:** Publish `tooling/vscode-simplerust/` (VS Code Marketplace) and JetBrains Marketplace plugin bundle for one-click IDE installation.
2. **Additional `1.x` Non-Breaking Ergonomics:** Expand convenience diagnostics and additional `crates.io` differential fixtures while preserving 100% `1.x` backwards compatibility.
