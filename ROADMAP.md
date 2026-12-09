# SimpleRust Development Roadmap

Milestones advance strictly based on verified exit criteria, never elapsed time.

## Phase 1 — Bootstrap *(Complete — v0.1.0)*
- [x] Initialize repository, workspace crates, and persistent factory governance
- [x] Define initial language specification (`LANGUAGE_SPEC.md`) and EBNF grammar (`GRAMMAR.md`)
- [x] Implement lexer with indentation processing and parser with Pratt precedence
- [x] Implement semantic-preserving Rust codegen with source map
- [x] Compile and execute Hello World and core examples via `rustc`
- [x] Establish automated verification (`scripts/verify.sh`), conformance, differential, compile-fail, regression, and fuzz tests

## Phase 2 — Core Language *(Complete — v0.2.0)*
- [x] Variables (`let`, `let mutable`), primitive type aliases, functions, expressions, precedence
- [x] Control flow (`if`/`elif`/`else`, `while`, `for`, `loop`/`break`/`continue`)
- [x] Collections (`Vector[T]`, `HashMap[K, V]`), structs, enums, `implement` blocks, `match`/`case`
- [x] Tuple indexing (`t.0`, `t.1.0`) and fixed-size array types/repeat literals (`[T; N]`, `[v; N]`)
- [x] Multi-file `.sr` module compilation (`module` declarations resolving `<name>.sr` and `<name>/mod.sr`)

## Phase 3 — Rust Semantics *(Complete — v0.2.0)*
- [x] Ownership, `borrow`, `borrow mutable`, explicit `lifetime` parameters and `&'a T` annotations
- [x] Generic functions/structs/enums, `try` error propagation (`?`), verified borrow-check rejections
- [x] Trait definitions (`trait Name:`) with required/default methods, associated types (`type Item`), and `dynamic Trait` (`dyn Trait`)
- [x] Readable closures (`lambda(...) => expr` and `move lambda(...) => expr`, `Fn`/`FnMut`/`FnOnce` types)

## Phase 4 — Ecosystem Compatibility *(Core Implemented — v0.2.0)*
- [x] Attributes (`@derive`, `@test`, `@cfg`, `@allow` -> `#[...]`) and `simplerust test` (`rustc --test`)
- [x] `async`/`await`, explicit `unsafe:` blocks, `const` generics, `extern "C"` FFI functions
- [x] Cargo bridge (`simplerust cargo-build` translating `simplerust.toml` -> `.simplerust/Cargo.toml`)
- [ ] External third-party crate compatibility corpus (`serde`, `tokio`, etc.)
- [ ] Declarative `macro_rules!` and procedural macro adapters

## Phase 5 — Reverse Compilation *(Core Implemented — v0.2.0)*
- [x] Rust-to-SimpleRust conversion supporting functions, borrows, lifetimes, `struct`, `enum`, `impl`, `trait`, `match`, attributes, and closures
- [x] Round-trip verification on multi-construct fixtures (`roundtrip_basic.rs`, `roundtrip_structs_match.rs`)
- [x] Directory migration CLI (`simplerust migrate <src_dir> -o <dst_dir>`)
- [ ] Full real-world crate migration corpus (complex macro-heavy crates)

## Phase 6 — Production Tooling *(Core Implemented — v0.3.0)*
- [x] Canonical formatter (`simplerust format [--check]`, `crates/simplerust-format`)
- [x] Language Server Protocol (`simplerust lsp`: std-only recursive-descent JSON-RPC 2.0 over stdio with `openClose`/`change`/`save`/`didClose` diagnostics & formatting)
- [x] VS Code extension (`tooling/vscode-simplerust/`) & JetBrains TextMate bundle + LSP4IJ setup (`tooling/jetbrains-simplerust/`)
- [x] Benchmark CLI (`simplerust benchmark`)
- [ ] LSP go-to-definition / hover / completion & debugger integration

## Phase 7 — Production Hardening *(Core Implemented — v0.3.0)*
- [x] GitHub Actions CI (`.github/workflows/ci.yml`), GitHub Pages documentation (`docs/`), security policy, and adversarial fuzzing (1,000+ inputs)
- [x] Performance benchmarking (`BENCHMARKS.md`) and Independent Reviewer audit
- [x] SemVer tags (`v0.1.0`–`v0.3.0`) and GitHub Releases
- [ ] Large-scale external Rust Book & crate corpus (`cargo-fuzz` LibFuzzer integration)

---

## Enterprise Adoption Roadmap (`v0.3.0` → `v1.0.0`)

To make SimpleRust safe and compelling for engineering organizations, work from `v0.3.0` onward is organized around closing the **two adoption bottlenecks** documented in [docs/ENTERPRISE_ADOPTION.md](docs/ENTERPRISE_ADOPTION.md) and [ADR-007](docs/decisions/ADR-007-bidirectional-review-and-ejection.md).

### Phase 8 — Bottleneck 1: Zero-Migration Code Review & Lossless `Rust → SimpleRust` (`v0.3.0` → `v0.6.0`)

Make `Rust → SimpleRust` accurate and ergonomic enough that teams adopt it for PR review and onboarding without changing a single line of production `.rs`.

- **v0.3.0 — Review Diff MVP *(Complete)***
  - [x] `simplerust review <file.rs> [<new.rs>]` CLI command with pure-std LCS unified diff (`--- a/*.sr`, `+++ b/*.sr`)
  - [x] JetBrains TextMate bundle (`tooling/jetbrains-simplerust/`) & Clippy-clean generated headers
- **v0.4.0 — Real-World Rust Grammar Coverage in `simplerust-reverse`**
  - [ ] Parse and convert multi-line function signatures, `where` clauses, tuple structs, `impl Trait`, `async fn`, `for<'a>` HRTBs, and nested generics cleanly
  - [ ] Convert `if let`, `while let`, `let ... else`, or-patterns (`a | b`), and struct pattern destructuring (`Point { x, y }`)
  - [ ] Handle macro call invocations (`vec![]`, `format!()`, `matches!()`, `tracing::info!()`) and inline attributes without syntax corruption
  - **Exit Criterion:** `>= 90%` parse + conversion success on curated *Rust By Example* & standard-library snippet corpus.
- **v0.5.0 — Lossless Trivia & Comment-Preserving CST Engine**
  - [ ] Upgrade `simplerust-reverse` from line-based heuristics to a span-aware Rust token/CST parser that preserves trailing comments, doc blocks, blank lines, and multi-line expressions
  - [ ] Support `git diff` / PR patch streaming (`simplerust review --git <base>..<head>`) and GitHub PR review comment Markdown/SARIF output
  - **Exit Criterion:** Idempotent formatting & zero comment loss across 50+ multi-file Rust fixtures.
- **v0.6.0 — Bidirectional Diff & Git Driver Integration**
  - [ ] `git difftool` / GitHub Action integration rendering side-by-side `.rs` ↔ `.sr` hunks directly in pull requests
  - [ ] Semantic equivalence checker (`simplerust roundtrip-check <crate>`) proving `rs -> sr -> rs` produces AST- and behavior-equivalent Rust

### Phase 9 — Bottleneck 2: Zero-Lock-In Ejection & Full `SimpleRust → Rust` Parity (`v0.3.0` → `v0.6.0`)

Eliminate vendor/syntax lock-in and guarantee 100% compatibility with upstream Rust, Cargo workspaces, and third-party crates.

- **v0.3.0 — Standalone Crate Ejection MVP *(Complete)***
  - [x] `simplerust eject <src_dir> -o <dst_dir> [--no-fmt]` exporting standalone `Cargo.toml` (`[dependencies]`, `[dev-dependencies]`, `[features]`) + `src/**/*.rs` + `rustfmt` formatting
  - [x] Verified standalone `rustc` compilation of ejected crates with zero SimpleRust runtime dependency
- **v0.4.0 — Core Missing Rust Constructs (`SimpleRust → Rust`)**
  - [ ] `where` clauses on functions, structs, enums, traits, and `implement` blocks
  - [ ] Tuple structs (`struct Wrapper(Int32)`), struct pattern destructuring (`case Point { x, y }:`), or-patterns (`case 1 | 2:`), `if let` / `while let` / `let ... else`
  - [ ] Multi-item `extern "C"` blocks, `static` items, and turbofish ergonomics where needed
  - **Exit Criterion:** Raise `COMPATIBILITY.md` full-support score from 10/19 to `>= 15/19` with compile-fail + differential parity tests.
- **v0.5.0 — Idiomatic Clean Ejection & Native-Rust Escape Hatches**
  - [ ] Preserve user comments, docstrings (`##` -> `///`), and idiomatic naming/layout during `simplerust eject` (zero compiler-generated boilerplate beyond necessary lint attributes)
  - [ ] Native-Rust escape blocks (syntax TBD in ADR, e.g. `rust:` / `@raw_rust`) and declarative/proc-macro pass-through (`serde`, `thiserror`, `clap`, `tokio::main`)
  - [ ] Multi-crate Cargo workspace pass-through (`[workspace]` members mixing `.rs` and `.sr` crates in one Cargo build graph)
  - **Exit Criterion:** Clean offline + online Cargo workspace builds mixing `.sr` and external crates, verified by CI `eject && cargo test`.
- **v0.6.0 — Complete Rust 2021/2024 Feature Parity Target**
  - [ ] Declarative `macro_rules!` bridge, async traits/closures, full pattern matching guards, and const evaluation parity
  - **Exit Criterion:** `19/19` tracked Rust feature areas at Supported or Verified Partial with external crate integration suite (`serde`, `clap`, `tokio`).

### Phase 10 — Enterprise Readiness & 1.0 GA (`v0.7.0` → `v1.0.0`)

- **v0.7.0 — Semantic LSP & Rust-Analyzer Bridge**
  - [ ] Type-on-hover, go-to-definition, signature help, and completions in `simplerust lsp` backed by `SourceMap` + `rustc`/`rust-analyzer` metadata
- **v0.8.0 — Source-Mapped Debugging & Column-Accurate Spans**
  - [ ] Column-accurate `SourceMap` mappings for diagnostics and DWARF/source-map debugging support in VS Code / LLDB / RustRover
- **v0.9.0 — Scale Verification & Security Hardening**
  - [ ] Continuous `cargo-fuzz` LibFuzzer targets for lexer, parser, codegen, and reverse transpiler; formal audit of recursive bounds and filesystem sandboxing
  - [ ] Real-world open-source crate migration benchmark (`>= 98%` unattended `rs -> sr -> rs` pass rate on target corpus)
- **v1.0.0 — Long-Term Stability & Enterprise GA**
  - [ ] Frozen `.sr` grammar compatibility guarantee, signed release artifacts (`x86_64`/`aarch64` macOS, Linux, Windows), and enterprise CI templates
