# Changelog

## 1.0.0 (2026-12-09) — General Availability & Enterprise Stability Guarantee
- **1.x Language & CLI Stability Guarantee ([docs/STABILITY.md](docs/STABILITY.md), [ADR-010](docs/decisions/ADR-010-v1-stability-and-compatibility-guarantee.md)):** Froze the `.sr` syntax, semantics, CLI flags, `SourceMap` v2 schema, and zero-dependency compiler architecture under strict 1.x backwards-compatibility commitments.
- **Multi-OS CI & Release Packaging ([.github/workflows/ci.yml](.github/workflows/ci.yml), [.github/workflows/release.yml](.github/workflows/release.yml), [scripts/package-release.sh](scripts/package-release.sh)):** Added Ubuntu/macOS/Windows CI verification and automated `v*` tag release bundling with SHA-256 checksums across Linux (`x86_64`), macOS (`x86_64`, `aarch64`), and Windows (`x86_64`).
- **Enterprise GitHub Actions Templates ([docs/ci-templates/](docs/ci-templates/)):** Added turnkey workflows for `Rust -> SimpleRust` SARIF/Markdown PR code review (`github-review-pr.yml`) and continuous `SimpleRust -> Rust` zero-lock-in ejection gating (`github-eject-gate.yml`).
- **Documentation & Version Bump (`1.0.0`):** Updated workspace crate versions, `vscode-simplerust`, `README.md`, `ROADMAP.md`, `PROJECT_STATE.md`, and GitHub Pages site (`docs/index.html`) to `v1.0.0`.

## 0.9.0 (2026-12-09) — Scale Verification, 10,000-Input Fuzzing, 25-Program Round-Trip Corpus & Security Audit
- **10,000-Input Multi-Crate Fuzzing & LibFuzzer Targets (`tests/fuzz/`, `adversarial.rs`):** Expanded deterministic fuzzing to 10,000 inputs across `lex`, `parse`, `generate`, `format_source`, `convert_rust_to_simplerust`, and LSP framing with zero panics, added standalone `cargo-fuzz` targets (`fuzz_lexer`, `fuzz_parser`, `fuzz_codegen`, `fuzz_reverse`, `fuzz_lsp`), and added explicit security boundary tests.
- **25-Program Behavioral Round-Trip Corpus (`tests/corpus/`):** Added 25 runnable standalone Rust programs spanning all core & Tier-0 language features, achieving **25/25 (100.0%)** `orig.rs -> .sr -> .rs` behavioral parity under `rustc`; added native unit-struct `struct Name: pass` lowering, match-guard `<`/`>` splitting, and `move ||` closure conversion fixes discovered by the corpus.
- **Fresh Release Benchmarks & Security Audit:** Re-measured `fib(35)` on `rustc 1.91.1` (identical `441,744`-byte binary size; steady-state runtime parity) in [BENCHMARKS.md](BENCHMARKS.md) and updated [SECURITY.md](SECURITY.md).

## 0.8.0 (2026-12-09) — SourceMap v2, Column Remapping & Source-Mapped Debugging
- **Column-Accurate `SourceMap` v2 (`simplerust-codegen`):** Added `ColumnMapping` segment tracking (`lookup_rust_line_col`) and bumped `SourceMap::to_json` to schema `"version":2` (`rs_line`, `rs_col`, `rs_end_col`, `sr_line`, `sr_col`) with full `v1` backward compatibility.
- **DWARF Debug Builds & Breakpoint Resolution (`simplerust-cli`):** Added `simplerust build --debug-map <map.json>` (`rustc -g` + `.sourcemap.json`), `simplerust bp <map.json> <file.sr>:<line>`, and LLDB helper [tooling/debug/simplerust_lldb.py](tooling/debug/simplerust_lldb.py).

## 0.7.0 (2026-12-09) — Rich Semantic LSP (`signatureHelp`, `references`, `rename`, `codeAction`)
- **Semantic LSP Endpoints (`crates/simplerust-cli/src/lsp.rs`):** Added AST-backed formatted type/parameter signatures, `textDocument/signatureHelp` (active parameter tracking), `textDocument/references` (current + sibling `.sr` modules), `textDocument/rename` (with `-32602` keyword/identifier validation), and `textDocument/codeAction`.
- **Type & Borrow Checking on `didSave`:** `textDocument/didSave` now invokes `check_file` for saved `.sr` files on disk and publishes source-mapped `rustc` diagnostics directly to IDE clients.

## 0.6.0 (2026-12-09) — 19/19 Full Rust Compatibility (`macro`, Async Runtime, Multi-`@cfg`)
- **Native Declarative Macros (`macro <name>:`):** Added contextual `macro <name>:` block parsing/lowering to `macro_rules! <name> { ... }`, item-position macro invocations (`scale_by!(quad, 4)`), verbatim formatter preservation, and TextMate `macro` highlighting (`ADR-009`).
- **Async Runtime Conformance & Differential Parity:** Added `17_async_await_runtime.sr` and differential `async_runtime.sr` vs `async_runtime.rs` executing `async function` + `await` end-to-end on stdlib `Future`/`Wake`.
- **Conditional Compilation & Feature Flags:** Added multi-predicate `@cfg(all(any(...), not(...)))` differential tests and Cargo `[features]` (`--features extra`) workspace verification.
- **19/19 Compatibility Matrix:** Raised `COMPATIBILITY.md` to **19/19 Supported (100.0%)**.

## 0.5.0 (2026-12-09) — Inline Trivia, SARIF/Markdown PR Review & Proc-Macro Ecosystem
- **Inline Comments & Multi-Line Signatures (`simplerust-reverse`):** Preserved inline comments cleanly across multi-line Rust signatures (hoisting intermediate parameter comments) and normalized consecutive blank lines.
- **PR Review Formats (`review --git --format markdown|sarif`):** Added `review_git_diff_markdown` and `review_git_diff_sarif` (SARIF 2.1.0 JSON) in `simplerust-reverse` + `review_git_with_format` in `simplerust-cli`.
- **Procedural Macro & Online Ecosystem Coverage:** Added offline mixed Cargo workspace verification for derive (`#[proc_macro_derive]`), attribute (`#[proc_macro_attribute]`), and function-like (`#[proc_macro]`) Rust procedural macros (`proc_macro_workspace_derive_attr_and_bang_work_offline`), plus `tests/ecosystem/serde_demo/` and `scripts/verify-online-ecosystem.sh` for `--online` CI runners.

## 0.4.0 (2026-12-09) — Tier-0 Service Readiness, Workspaces, Sourcemaps & Semantic LSP
- **Core Tier-0 Rust Syntax & Escape Hatches (`ADR-008`):** Added `where` clauses (functions, structs, enums, traits, trait methods, `implement`), tuple structs (`struct Meters(Int32)`), `if let` / `while let` / `let ... else`, or-patterns (`1 | 2`), struct pattern destructuring (`Point { x, y: b, .. }`), module-level `const`/`static`, multi-item `extern "C":` FFI blocks, lifetime method receivers (`borrow lifetime a [mutable] self`), lifetime type arguments (`Holder[lifetime a]`), balanced macro calls (`ident!(...)`/`[...]`/`{...}`), explicit indented `rust:` raw blocks, and preserved `#` comments (`# SAFETY:` -> `// SAFETY:`).
- **Concurrency Verification:** Verified `std.thread.spawn`, `Arc`, `Mutex`, and `std.sync.mpsc.channel` via conformance (`16_concurrency_threads_channels.sr`) and differential (`concurrency.sr` vs `concurrency.rs`) tests.
- **Workspaces, Sourcemaps & Observability (`simplerust-cli`):** Added multi-crate Cargo `[workspace]` `members` support mixing `.sr` and `.rs` crates in `cargo-build` and `eject` (with path rewriting, `[package]` extra metadata, `build.rs`/`build.sr`, `tests/*.sr`, `--online`, and `.simplerust-sourcemap.json`), `--emit-sourcemap` on `transpile`, and `simplerust symbolize` to map Rust backtraces back to `.sr:<line>:<col>`.
- **Semantic LSP (`simplerust lsp`):** Added AST-indexed `textDocument/documentSymbol`, `textDocument/hover`, `textDocument/definition` (same-file + sibling `.sr` modules), and `textDocument/completion` over stdio JSON-RPC 2.0.
- **Reverse Transpiler & Review Tooling (`simplerust-reverse`):** Added multi-line signature/`where` joining, `/* ... */` block-comment conversion, Tier-0 syntax reversal, `simplerust review --git [<rev>]`, and `simplerust roundtrip-check <file.rs>`.

## 0.3.0 (2026-12-09) — JetBrains IDE Support, Bidirectional Review/Ejection & Enterprise Roadmap
- **Bottleneck 1 (`Rust → SimpleRust` Review Wedge):** Added pure-std LCS `unified_diff` & `review_rust_diff` in `simplerust-reverse` and `simplerust review <file.rs> [<new.rs>]` in `simplerust-cli`, rendering single Rust files or PR diff pairs as readable `.sr` hunks without modifying `.rs` builds.
- **Bottleneck 2 (`SimpleRust → Rust` Zero-Lock-In Ejection):** Added `simplerust eject <src_dir> -o <dst_dir> [--no-fmt]`, exporting standalone compilable Rust/Cargo crates (`Cargo.toml` + `src/**/*.rs` + optional `rustfmt`) with zero SimpleRust runtime dependencies.
- **JetBrains & IDE Polish:** Added `tooling/jetbrains-simplerust/` (`simplerust.tmbundle` + LSP4IJ setup guide), hardened `simplerust lsp` with a std-only recursive-descent JSON parser (`MAX_JSON_DEPTH = 64`), and updated generated Rust headers to `#![allow(unused_parens, clippy::needless_return)]`.
- **Enterprise Strategy & Long-Term Roadmap:** Added [docs/ENTERPRISE_ADOPTION.md](docs/ENTERPRISE_ADOPTION.md), [ADR-007](docs/decisions/ADR-007-bidirectional-review-and-ejection.md), and Phases 8–10 (`v0.3.0`–`v1.0.0`) in [ROADMAP.md](ROADMAP.md).

## 0.2.0 (2026-12-08) — Phases 2–7 Core Completion & Release
- **Phase 2:** Added tuple indexing (`t.0`, `t.1.0`), fixed-size array types (`[T; N]`), repeat array literals (`[val; N]`), and multi-file `.sr` module trees (`module` declarations + recursive `rustc` compilation).
- **Phase 3:** Added `trait` definitions (required/default methods & associated types `type Item`), `implement Trait for Type` associated type bindings, `dynamic Trait` (`dyn Trait`), `Trait[Item = T]` constraints, `lambda(...) => expr` / `move lambda(...) => expr` closures, and `Fn`/`FnMut`/`FnOnce` function-trait types (`ADR-004`, `ADR-005`).
- **Phase 4:** Added `@attr(...)` attributes, `async`/`await`, explicit `unsafe:` blocks, `const` generics, `extern "C"` FFI functions, `assert`/`panic` lowering, `simplerust test`, and `simplerust cargo-build` Cargo bridge (`ADR-006`).
- **Phase 5:** Expanded `simplerust-reverse` (`struct`, `enum`, `impl`, `trait`, `match`, attributes, lifetimes, closures) and added `simplerust migrate <src_dir> -o <dst_dir>`.
- **Phase 6:** Added `simplerust-format` (`simplerust format [--check]`), std-only JSON-RPC stdio LSP (`simplerust lsp`), `simplerust benchmark`, and VS Code extension (`tooling/vscode-simplerust/`).
- **Phase 7:** Added GitHub Actions CI (`.github/workflows/ci.yml`), GitHub Pages documentation site (`docs/`), updated benchmarks (`BENCHMARKS.md`), and Independent Reviewer audit.

## 0.1.0 (2026-12-08) — Phase 1 Bootstrap
- Initialized SimpleRust workspace with 7 zero-dependency Rust crates, specification, grammar, ADRs (`ADR-001`–`ADR-003`), CLI, and conformance/differential/compile-fail/fuzz test suites.
