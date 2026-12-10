# ADR-008: Tier-0 Service Syntax, Macros, Escape Blocks, and Production Observability

**Status:** Accepted (`v0.4.0`)  
**Date:** 2026-12-09  
**Owners:** Principal Language Architect, Compiler Engineer, Transpiler Engineer, Rust Ecosystem Engineer, Developer Experience Engineer, Reverse Transpiler Engineer

## Context

In engineering triage for Tier-0 production backend and infrastructure services, six practical gaps were identified between `v0.3.0` and real-world service requirements:

1. **Missing Core Rust Declarations & Patterns:** `where` clauses on generic signatures, tuple structs (`struct Wrapper(T)`), `if let` / `while let` / `let ... else`, or-patterns (`a | b`), struct pattern destructuring (`Point { x, y: b, .. }`), module-level `static` items, `extern "C":` FFI blocks, explicit lifetime method receivers (`borrow lifetime a self`), and lifetime type arguments (`Holder[lifetime a]`).
2. **Macro & Edge-Case Escape Hatches:** Services rely heavily on ecosystem declarative/procedural macros (`vec![]`, `format!()`, `tracing::info!()`, etc.) and occasionally need exact raw Rust syntax without waiting for dedicated sugar.
3. **Comment & Safety-Invariant Preservation:** `#` comments (such as `# SAFETY:` invariants or operational notes) were stripped by the lexer, whereas production audits require comments to survive transpilation and `simplerust eject` as `// ...` comments.
4. **Mixed-Language Cargo Workspaces & Dependency Paths:** Enterprise migrations adopt SimpleRust incrementally inside multi-crate `[workspace]` repositories containing both `.sr` and `.rs` crates with external path dependencies and online/offline Cargo resolution.
5. **Production Backtrace Symbolization & IDE Navigation:** While line-level `rustc` remapping handled compile-time diagnostics, runtime panic/backtrace logs against generated `.rs` files lacked a machine-readable sourcemap, and `simplerust lsp` lacked semantic symbol/navigation endpoints.
6. **PR Review Ergonomics on Real Rust Diffs:** `simplerust-reverse` needed multi-line signature joining, `/* ... */` comment conversion, Tier-0 construct translation, direct `git diff` review (`--git`), and automated round-trip verification (`roundtrip-check`).

## Decisions

1. **Full Tier-0 AST/Parser/Codegen Expansion (`std`-only):**
   - `where` clauses (`parse_where_clause`), tuple structs, `const`/`static` items, `extern "C":` blocks, `borrow lifetime a [mutable] self`, `if let` / `while let` / `let ... else`, or-patterns, and struct patterns lower directly to idiomatic Rust with zero synthetic allocations or hidden clones.
2. **Macro Call Pass-Through (`ident!(...)` / `[...]` / `{...}`) & `rust:` Raw Escape Blocks:**
   - Balanced macro argument bodies lex cleanly as `TokenKind::MacroArgs { delim, body }` and lower 1:1 to `<path>!<delim>...<delim>`.
   - Explicit indented `rust:` blocks (both top-level and inside statement blocks) lex verbatim as `TokenKind::RawRust(String)` with zero hidden `unsafe` injection; unsafe code remains strictly opt-in (`unsafe:` or user-written inside `rust:`).
3. **Standalone `#` Comment Preservation:**
   - Standalone `# ...` lines buffer cleanly around indentation changes in `simplerust-lexer` (never disturbing `indent_stack`) and lower to `// ...` comments in generated/ejected `.rs` files (distinct from `## ...` docstrings -> `/// ...`).
4. **Workspace-Aware Cargo Bridge & Zero-Lock-In Ejection:**
   - `build_cargo_project_with_opts` and `eject_project_with_opts` support `[workspace] members = [...]` mixing `.sr` and `.rs` crates, forward all `[package]` metadata (`authors`, `license`, `description`, `build`, `*.workspace = true`), rewrite external relative `path = "..."` dependencies, support `build.sr`/`build.rs` and `tests/*.sr`, and gate `--offline` cleanly with `--online`.
5. **Machine-Readable Sourcemaps (`.simplerust-sourcemap.json`) & `simplerust symbolize`:**
   - `SourceMap::to_json` emits JSON version 1 mappings alongside `transpile --emit-sourcemap`, `cargo-build`, and `eject`; `simplerust symbolize` translates runtime Rust panic/backtrace locations back to `.sr:<line>:<col>`. Native in-binary DWARF `.sr` debuginfo remains an explicit future goal.
6. **Semantic Stdio LSP & Upgraded Reverse Tooling:**
   - `simplerust lsp` serves AST-indexed `documentSymbol`, `hover`, same-file + sibling-module `definition`, and `completion` over stdio JSON-RPC 2.0.
   - `simplerust-reverse` preprocesses block comments and multi-line signatures/`where` clauses, translates Tier-0 constructs, and backs `simplerust review --git` and `simplerust roundtrip-check`.

## Consequences

- Teams can run multi-crate `.sr` + `.rs` Cargo workspaces, review `git` Rust diffs as SimpleRust, eject standalone `cargo test`-verified Rust crates with `// SAFETY:` comments intact, symbolize runtime panics back to `.sr`, and use semantic IDE features.
- Two boundaries remain explicitly documented rather than claimed complete: (1) online crates.io resolution requires external network access outside our offline CI sandbox (`--online` flag implemented for network-enabled environments), and (2) native in-binary DWARF debuginfo emission is bridged for now via `.simplerust-sourcemap.json` + `simplerust symbolize`.
