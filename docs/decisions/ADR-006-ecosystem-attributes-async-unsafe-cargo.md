# ADR-006: Attributes, `async`/`await`, `unsafe:`, `const` Generics, FFI, and Cargo Bridge

- **Status:** Accepted
- **Date:** 2026-12-08
- **Owner:** Rust Ecosystem Engineer (Agent 6) + Ownership Specialist (Agent 5)

## Decision

1. **Attributes (`@...`):** `@derive(Debug, Clone)` and `@test` lower directly to Rust `#[derive(Debug, Clone)]` and `#[test]` before items and methods.
2. **Async/Await:** `async function` lowers to `async fn`, and prefix `await expr` lowers to `(expr).await` (avoiding postfix-sigil ambiguity).
3. **Explicit `unsafe:` and `extern` FFI:** `unsafe:` blocks lower 1:1 to `unsafe { ... }` **only when explicitly written by the programmer** — the compiler never emits `unsafe` automatically. `extern "C" function` lowers to `extern "C" fn`.
4. **Const Generics:** `const N: USize` inside `[...]` generic lists lowers to `const N: usize`.
5. **Cargo Bridge & Test Runner:** `simplerust test <file.sr>` invokes `rustc --test`; `simplerust cargo-build [dir]` translates `simplerust.toml` + `.sr` sources into `.simplerust/Cargo.toml` + `.simplerust/src/` and builds with `cargo build --offline`.
