# SimpleRust Project State

**Last Updated:** 2026-12-08 (Run 003 — v0.2.0 Release)
**Toolchain:** `rustc 1.91.1 (ed61e7d7e 2025-11-07)`, `cargo 1.91.1`, `rustfmt 1.8.0-stable`, `clippy 0.1.91`

## Current Milestone

- **Phase 1 — Bootstrap:** **Complete** (`v0.1.0`)
- **Phase 2 — Core Language:** **Complete** (`v0.2.0`)
- **Phase 3 — Rust Semantics:** **Complete** (`v0.2.0`)
- **Phase 4 — Ecosystem Compatibility:** **Core Complete** (attributes, `async`/`await`, `unsafe:`, `const` generics, `extern "C"` FFI, `simplerust test`, Cargo bridge implemented; external crate corpus & macro adapters in backlog)
- **Phase 5 — Reverse Compilation:** **Core Complete** (`simplerust-reverse` + `simplerust migrate` + round-trip verification)
- **Phase 6 — Production Tooling:** **Core Complete** (`simplerust-format`, stdio `simplerust lsp`, `simplerust benchmark`, VS Code extension)
- **Phase 7 — Production Hardening:** **Core Complete** (CI workflow, GitHub Pages site, benchmarks, security caps, Independent Reviewer audit, `v0.2.0` release)

## Implemented Capabilities

- **8-crate zero-dependency workspace (`#![forbid(unsafe_code)]`):** `simplerust-diagnostics`, `simplerust-ast`, `simplerust-lexer`, `simplerust-parser`, `simplerust-codegen`, `simplerust-reverse`, `simplerust-format`, `simplerust-cli`.
- **Full core & semantic Rust lowering:** modules (`module`), imports (`import`), `struct`, `enum` (unit/tuple/struct variants), `trait` (required/default methods, associated types), `implement`, `dynamic Trait`, `lambda` / `move lambda`, `borrow` / `borrow mutable` / `lifetime`, `try`, `async`/`await`, `unsafe:`, `const` generics, `extern "C"`, `@derive`/`@test`/`@cfg`/`@allow`, fixed-size `[T; N]`, tuple indexing `t.0`.
- **CLI & Tooling:** `run`, `build`, `check`, `test`, `transpile`, `cargo-build`, `new`, `convert`, `migrate`, `format`, `benchmark`, `lsp`, plus `tooling/vscode-simplerust/`.

## Unsupported Capabilities / Remaining Gaps

- `where` clauses, tuple structs (`struct Foo(T)`), or-patterns (`a | b`), struct pattern destructuring (`Point { x, y }`)
- User-defined `macro_rules!`, procedural macro adapters, and `extern "C" { ... }` foreign library blocks
- External third-party crate testing in online Cargo builds and `cargo-fuzz` LibFuzzer integration
- Column-accurate `SourceMap` remapping and LSP hover/go-to-definition

## Current Test Results (Verified via `bash scripts/verify.sh`)

- **Formatting (`cargo fmt --all -- --check`):** Pass
- **Lint (`cargo clippy --workspace --all-targets -- -D warnings`):** Pass (0 warnings)
- **Unit tests:** **18/18** passing (`diagnostics`: 2, `lexer`: 6, `parser`: 3, `codegen`: 3, `reverse`: 3, `format`: 1)
- **Integration tests (`simplerust-cli`):** **17/17** passing (`0` ignored):
  - `adversarial`: 3/3 (deep paren/indent/unary nesting, `"\\é"`/NUL/UTF-8, empty slice, 1,000 PRNG inputs)
  - `compile_fail`: 4/4 (4 frontend errors, 6 `rustc` borrow-checker/trait rejections, 1 regression, path traversal)
  - `conformance`: 4/4 (13/13 conformance fixtures, 6/6 examples, multi-file modules, `test_file` + `async_check` + `build_cargo_project`)
  - `differential`: 1/1 (10/10 paired `.sr`/`.rs` programs matching exit code, stdout, stderr)
  - `reverse_roundtrip`: 2/2 (`roundtrip_basic.rs`, `roundtrip_structs_match.rs`, `migrate_directory`)
  - `tooling`: 3/3 (formatter idempotency, LSP JSON-RPC stdio round-trip, `benchmark_pair`)

## Compatibility Metrics

- **Tracked Rust feature areas:** **10/19** Supported (52.6%), **7/19** Partial (36.8%), **2/19** Not Started (10.5%). See [COMPATIBILITY.md](COMPATIBILITY.md).

## Tasks In Progress

- None (`v0.2.0` ready).

## Recommended Next Actions

1. Implement `where` clauses, tuple structs, or-patterns, and struct pattern destructuring.
2. Add external crate integration tests via `simplerust cargo-build` in CI.
3. Expand LSP with hover and go-to-definition.
