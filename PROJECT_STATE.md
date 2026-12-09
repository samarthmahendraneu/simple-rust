# SimpleRust Project State

**Last Updated:** 2026-12-08 (Run 001)
**Toolchain:** `rustc 1.91.1 (ed61e7d7e 2025-11-07)`, `cargo 1.91.1`, `rustfmt 1.8.0-stable`, `clippy 0.1.91`

## Current Milestone

- **Phase 1 — Bootstrap:** **Complete** (verified exit criteria met).
- **Phase 2 — Core Language:** **In Progress** (variables, primitives, functions, control flow, structs, enums, `match`/`case`, `Vector[T]`, `HashMap[K, V]` implemented and tested; multi-file modules, tuple indexing, fixed-size array type syntax pending).
- **Phase 3 — Rust Semantics:** **In Progress** (`borrow`, `borrow mutable`, `lifetime` annotations, generics, trait bounds, `implement Trait for Type`, `try` error propagation implemented and tested; trait definitions, closures, `dynamic Trait`, associated types pending).

## Implemented Capabilities

- **Workspace:** 7 zero-external-dependency Rust crates with `#![forbid(unsafe_code)]`:
  - `simplerust-diagnostics`: `Span`, `LineCol`, `SourceFile`, rustc-style diagnostic rendering.
  - `simplerust-ast`: Spanned AST for imports, functions, structs, enums, impls, statements, patterns, and expressions.
  - `simplerust-lexer`: Spaces-only Python indentation (`INDENT`/`DEDENT`, 128-level cap), tab rejection (`E0001`), implicit bracket continuation, `##` doc comments, UTF-8 safe escapes.
  - `simplerust-parser`: Recursive-descent + Pratt parser with explicit nesting cap (`MAX_DEPTH = 96`, `E0100`) and iterative unary prefix parsing.
  - `simplerust-codegen`: Semantic-preserving Rust lowering (zero silent clones, `&'static str` literals, `[T; N]` stack arrays, `.` -> `::` module/type resolution with local shadowing, `Type[T]()` -> `Type::<T>::new()`, `print`/`eprint` -> `println!`/`eprintln!`) + line-level `SourceMap`.
  - `simplerust-reverse`: Experimental Phase 1 Rust -> SimpleRust converter for core Rust subset.
  - `simplerust-cli`: `transpile`, `check`, `build`, `run`, `new`, `convert` with `rustc` stderr line remapping and RAII temp cleanup.

## Unsupported Capabilities

- Trait definitions (`trait Name:`) and associated types
- Closures and `dynamic Trait` (`dyn Trait`) lowering
- Multi-file `.sr` module trees (`mod`) and `simplerust.toml` -> `Cargo.toml` dependency integration
- `async`/`await`, concurrency syntax, `unsafe` blocks, FFI, attributes (`#[...]`), declarative/procedural macros, const generics
- Tuple field indexing (`t.0`), fixed-size array types (`[T; N]`), struct pattern destructuring (`Variant { x: p }`), or-patterns (`a | b`)
- `simplerust format`, `simplerust test`, `simplerust benchmark`, and LSP/editor tooling

## Known Bugs & Limitations

- Line-level `SourceMap` remaps `rustc` diagnostics to `.sr` line numbers (column numbers remain generated-Rust columns).
- `StructLit` dotted paths only look ahead one `.` segment (`Enum.Variant { ... }`); deeper dotted struct paths require `::`.
- `simplerust-reverse` is a line-oriented bootstrap prototype and does not handle complex Rust items (`struct`, `enum`, `match`, `impl`, macros).

## Current Test Results (Verified via `./scripts/verify.sh`)

- **Formatting (`cargo fmt --all -- --check`):** Pass
- **Lint (`cargo clippy --workspace --all-targets -- -D warnings`):** Pass (0 warnings)
- **Unit tests:** 15/15 passing (`diagnostics`: 2, `lexer`: 6, `parser`: 3, `codegen`: 3, `reverse`: 1)
- **Integration test targets (`simplerust-cli`):** 11/11 passing (`0` ignored):
  - `conformance`: 2/2 test functions covering **9/9** conformance fixtures (`01`–`09`) + **6/6** `examples/*.sr` programs
  - `differential`: 1/1 test function verifying **6/6** paired `.sr`/`.rs` programs produce identical exit codes, stdout, and stderr via `rustc`
  - `compile_fail`: 4/4 test functions covering **4/4** frontend diagnostics, **4/4** `rustc` borrow-checker rejections with remapped `.sr` paths, **1/1** regression fixture, and path-traversal rejection in `new_project`
  - `adversarial`: 3/3 test functions covering deep paren nesting (500), deep indentation (200), 50,000 chained unary prefixes, UTF-8/NUL/escape edge cases, empty token slice, and 1,000 deterministic PRNG malformed inputs (0 panics)
  - `reverse_roundtrip`: 1/1 test function verifying Rust -> SimpleRust -> Rust behavioral equivalence on `tests/fixtures/roundtrip_basic.rs`

## Compatibility Metrics

- **Tracked Rust feature areas:** **3/19** Supported (15.8%), **7/19** Partial (36.8%), **9/19** Not Started (47.4%). See [COMPATIBILITY.md](COMPATIBILITY.md).

## Outstanding Architecture Decisions

- Closure syntax design (`ADR-004` needed before Phase 3 closure implementation).
- Attribute / derive syntax design (`@derive(...)` vs `derive [...]`, `ADR-005` needed before Phase 4).
- Multi-file module layout & `simplerust.toml` -> Cargo workspace lowering (`ADR-006`).

## Tasks In Progress

- None (Run 001 cleanly closed).

## Recommended Next Actions

1. Add tuple indexing (`t.0`) and fixed-size array type syntax (`[T; N]`).
2. Author `ADR-004` and implement trait definitions (`trait Name:`) and `dynamic Trait` (`dyn Trait`).
3. Author `ADR-005` and implement readable closure syntax.
4. Implement multi-file `.sr` module compilation and `simplerust test`.
