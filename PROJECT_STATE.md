# SimpleRust Project State

**Last Updated:** 2026-12-09 (Run 005 — 10-Agent Software Factory Audit & Hardening)
**Toolchain:** `rustc 1.91.1 (ed61e7d7e 2025-11-07)`, `cargo 1.91.1`, `rustfmt 1.8.0-stable`, `clippy 0.1.91`

## Current Milestone

- **Phase 1 — Bootstrap:** **Complete** (`v0.1.0`)
- **Phase 2 — Core Language:** **Complete** (`v0.2.0`)
- **Phase 3 — Rust Semantics:** **Complete** (`v0.2.0`)
- **Phase 4 — Ecosystem Compatibility:** **Core Complete** (attributes, `async`/`await`, `unsafe:`, `const` generics, `extern "C"` FFI, `simplerust test`, Cargo bridge; external crate corpus & macro adapters scheduled in Phase 9)
- **Phase 5 — Reverse Compilation:** **Core Complete** (`simplerust-reverse`, `simplerust migrate`, `simplerust review` pure-std LCS diff, round-trip verification)
- **Phase 6 — Production Tooling:** **Core Complete** (`simplerust-format`, hardened stdio `simplerust lsp`, `simplerust benchmark`, VS Code & JetBrains TextMate bundles)
- **Phase 7 — Production Hardening:** **Core Complete** (CI workflow, GitHub Pages site, benchmarks, security caps, `v0.3.0` release, 10-agent audit hardening)
- **Phase 8 — Bottleneck 1 (`Rust → SimpleRust` Review Wedge):** **v0.3.0 MVP Complete & Hardened** (`simplerust review`, context-aware `&&`/`||`, `Fn(...) -> ...`, nested borrows, char literals, turbofish; real-world grammar expansion & CST trivia engine next in `v0.4.0`–`v0.5.0`)
- **Phase 9 — Bottleneck 2 (`SimpleRust → Rust` Standalone Ejection & Parity):** **v0.3.0 MVP Complete & Hardened** (`simplerust eject` with standalone `[workspace]`, multi-file `cargo check --offline`, `rustfmt`, symlink guards; `where`/tuple structs/patterns & clean ejection next in `v0.4.0`–`v0.5.0`)
- **Phase 10 — Enterprise Readiness & 1.0 GA:** **Planned** (`v0.7.0`–`v1.0.0`)

## Implemented Capabilities

- **8-crate zero-dependency workspace (`#![forbid(unsafe_code)]`):** `simplerust-diagnostics`, `simplerust-ast`, `simplerust-lexer`, `simplerust-parser`, `simplerust-codegen`, `simplerust-reverse`, `simplerust-format`, `simplerust-cli`.
- **Full core & semantic Rust lowering:** modules (`module`), imports (`import`), `struct`, `enum` (unit/tuple/struct variants), `trait` (required/default methods, associated types), `implement`, `dynamic Trait`, `lambda` / `move lambda`, `borrow` / `borrow mutable` / `lifetime`, `mutable self`, `Self`, `try`, `async`/`await`, `unsafe:`, `const` generics, `extern "C"`, `@derive`/`@test`/`@cfg`/`@allow`, fixed-size `[T; N]`, tuple indexing `t.0`, char literals, Clippy-clean generated headers (`#![allow(unused_parens, clippy::needless_return)]`).
- **CLI & Tooling:** `run`, `build`, `check`, `test`, `transpile`, `cargo-build`, `new`, `convert`, `migrate`, `review`, `eject`, `format`, `benchmark`, `lsp`, `tooling/vscode-simplerust/`, and `tooling/jetbrains-simplerust/`.

## Unsupported Capabilities / Remaining Gaps

- `where` clauses, tuple structs (`struct Foo(T)`), or-patterns (`a | b`), struct pattern destructuring (`Point { x, y }`), `if let` / `while let` / `let ... else`
- Span-aware lossless CST & comment preservation in `simplerust-reverse` and `simplerust eject`
- User-defined `macro_rules!`, procedural macro adapters, native-Rust escape blocks, and `extern "C" { ... }` foreign library blocks
- External third-party crate testing in online Cargo workspaces and `cargo-fuzz` LibFuzzer integration
- Column-accurate `SourceMap` remapping, LSP hover/go-to-definition, and source-mapped debugging

## Current Test Results (Verified via `bash scripts/verify.sh`)

- **Formatting (`cargo fmt --all -- --check`):** Pass
- **Lint (`cargo clippy --workspace --all-targets -- -D warnings`):** Pass (0 warnings)
- **Unit tests:** **24/24** passing (`cli`: 2, `codegen`: 3, `diagnostics`: 2, `format`: 2, `lexer`: 6, `parser`: 3, `reverse`: 6)
- **Integration tests (`simplerust-cli`):** **24/24** passing (`0` ignored):
  - `adversarial`: 3/3 (deep paren/indent/unary nesting, `"\\é"`/NUL/UTF-8, empty slice, 1,000 PRNG inputs)
  - `compile_fail`: 4/4 (4 frontend errors, 10 `rustc` borrow-checker/lifetime/closure/trait rejections, 1 regression, path traversal)
  - `conformance`: 4/4 (14/14 conformance fixtures, 6/6 examples, multi-file modules, `test_file` + `async_check` + `build_cargo_project`)
  - `differential`: 1/1 (10/10 paired `.sr`/`.rs` programs matching exit code, stdout, stderr)
  - `reverse_roundtrip`: 2/2 (`roundtrip_basic.rs`, `roundtrip_structs_match.rs`, `migrate_directory`)
  - `tooling`: 10/10 (formatter idempotency, 3 LSP JSON-RPC stdio tests incl. JetBrains `contentChanges`, incremental edits, `-32700`/`-32601`, & UTF-16 ranges, `simplerust review` diff, single & multi-file `simplerust eject` Cargo `check`/`build --offline`, CLI binary smoke checks, TextMate/plist validation, `benchmark_pair`)

## Compatibility Metrics

- **Tracked Rust feature areas:** **10/19** Supported (52.6%), **7/19** Partial (36.8%), **2/19** Not Started (10.5%). See [COMPATIBILITY.md](COMPATIBILITY.md).

## Tasks In Progress

- None (Run 005 hardening complete).

## Recommended Next Actions (v0.4.0)

1. Implement `where` clauses, tuple structs, `if let` / `while let`, or-patterns, and struct pattern destructuring in both `SimpleRust -> Rust` and `Rust -> SimpleRust`.
2. Upgrade `simplerust-reverse` toward a span-aware lossless CST/comment-preserving engine for real-world PR diffs.
3. Add comment preservation & external-crate CI `eject` verification (`cargo check` on ejected outputs).
