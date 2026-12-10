# ADR-009: Declarative `macro` Definitions, Async Execution Parity, and Multi-Predicate `@cfg`

**Status:** Accepted (`v0.6.0`)  
**Date:** 2026-12-09  
**Owners:** Principal Language Architect, Compiler Engineer, Transpiler Engineer, Rust Ecosystem Engineer, Verification Engineer

## Context

In `v0.4.0`–`v0.5.0`, 15 of the 19 tracked Rust feature areas reached `Supported`, leaving four `Partial` areas:
1. **Declarative macros (#15):** Balanced macro calls (`vec![]`, `format!()`) were supported in expression position, but item-level macro invocations (`define_multiplier!(...)`) and native SimpleRust declarative `macro <name>:` definitions required falling back to `rust:` blocks.
2. **Async/await (#9):** `async function` and `await expr` syntax were type-checked via `rustc --emit=metadata`, without an end-to-end runtime execution test pairing `Future` polling with `rustc`.
3. **Procedural macros (#16):** Real derive/attribute/bang proc-macros were verified offline via Cargo workspaces (`v0.5.0`), but `COMPATIBILITY.md` had not yet been updated to reflect `Supported`.
4. **Conditional compilation (#17):** Single `@cfg(...)` lowering existed without multi-predicate boolean combinators (`all(...)`, `any(...)`, `not(...)`) and Cargo feature toggling tests.

## Decisions

1. **Contextual `macro <name>:` Block Lexing & Item-Level Macro Calls:**
   - When `macro <ident>:` appears at statement start outside brackets (`bracket_depth == 0`), `simplerust-lexer` lexes its indented body verbatim via the shared `scan_indented_raw_block` helper into `TokenKind::MacroDef { name, body }`, keeping `macro` usable as a variable/field identifier everywhere else.
   - `simplerust-codegen` lowers `ItemKind::MacroDef` to `macro_rules! <name> { ... }`, and `simplerust-format` preserves indented `macro <name>:` blocks identically to `rust:`.
   - `parse_item` accepts dotted or `::` macro invocations (`Ident ('.'|'::' Ident)* MacroArgs`) at item level and lowers them to `<path>!<delim>...<delim>;` (omitting trailing `;` for `{...}` blocks).
2. **Std-Only Deterministic Async Execution Tests:**
   - Verified `async function` + prefix `await` end-to-end in `17_async_await_runtime.sr` and `differential/async_runtime.sr` vs `.rs` using safe Rust `std::task::Wake` + `Box::pin` polling (`0` external crates, `0` `unsafe`).
3. **Multi-Predicate `@cfg` & Feature-Gate Tests:**
   - Verified `all(any(unix, windows), not(target_os = "none"))`, target pointer-width predicates, and `@cfg(feature = "extra")` toggles under both `simplerust cargo-build` and `cargo run --offline --features extra`.

## Consequences

- All **19/19** tracked Rust feature areas in `COMPATIBILITY.md` are now **Supported** (with `tests/ecosystem/serde_demo/` + `scripts/verify-online-ecosystem.sh` documenting online `crates.io` verification on network-enabled CI runners).
