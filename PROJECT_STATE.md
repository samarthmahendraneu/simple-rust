# SimpleRust Project State

**Last Updated:** 2026-12-09 (Run 011 — `v0.9.0` Scale Verification: 10k Fuzzing, 25-Corpus 100% Parity & Security Audit)  
**Toolchain:** `rustc 1.91.1 (ed61e7d7e 2025-11-07)`, `cargo 1.91.1`, `rustfmt 1.8.0-stable`, `clippy 0.1.91`

## Current Milestone

- **Phase 1 — Bootstrap:** **Complete** (`v0.1.0`)
- **Phase 2 — Core Language:** **Complete** (`v0.2.0`)
- **Phase 3 — Rust Semantics:** **Complete** (`v0.2.0`)
- **Phase 4 — Ecosystem Compatibility:** **Complete** (attributes, `async`/`await`, `unsafe:`, `const` generics, `extern "C":` FFI blocks, `const`/`static`, `rust:` escape blocks, balanced macro calls, mixed `.sr`+`.rs` Cargo `[workspace]` bridge)
- **Phase 5 — Reverse Compilation:** **Complete** (`simplerust-reverse` with multi-line fn/`where` joining, `/* ... */` block comments, Tier-0 syntax reversal, `simplerust migrate`, `simplerust review --git`, `roundtrip-check`)
- **Phase 6 — Production Tooling:** **Complete** (`simplerust-format`, semantic stdio `simplerust lsp` with `documentSymbol`/`hover`/`definition`/`completion`, `.simplerust-sourcemap.json` + `simplerust symbolize`, `simplerust benchmark`, VS Code & JetBrains TextMate bundles)
- **Phase 7 — Production Hardening:** **Complete** (`v0.4.0` Tier-0 concurrency conformance/differential parity, standalone ejected workspace `cargo test --offline`, 0 clippy warnings, 53/53 passing workspace tests)
- **Phase 8 — Bottleneck 1 (`Rust → SimpleRust` Review Wedge):** **v0.4.0 Complete** (`review`, `review --git`, `roundtrip-check`, Tier-0 constructs, multi-line signatures, block comments)
- **Phase 9 — Bottleneck 2 (`SimpleRust → Rust` Standalone Ejection & Parity):** **v0.4.0 Complete** (multi-crate Cargo `[workspace]` `cargo-build` & `eject`, `// SAFETY:` comment preservation, `.simplerust-sourcemap.json`)
- **Phase 10 — Enterprise Readiness & 1.0 GA:** **Next** (`v0.5.0`–`v1.0.0`: online `crates.io` CI suite, native DWARF debuginfo bridge, lossless CST trivia)

## Implemented Capabilities

- **8-crate zero-dependency workspace (`#![forbid(unsafe_code)]`):** `simplerust-diagnostics`, `simplerust-ast`, `simplerust-lexer`, `simplerust-parser`, `simplerust-codegen`, `simplerust-reverse`, `simplerust-format`, `simplerust-cli`.
- **Full Tier-0 Rust lowering:** modules, imports, `struct`, tuple structs (`struct Meters(Int32)`), `enum`, `trait`, `implement`, `where` clauses, `dynamic Trait`, `lambda` / `move lambda`, `borrow` / `borrow mutable` / `lifetime` (incl. `borrow lifetime a self` and `Holder[lifetime a]`), `const`/`static`, `extern "C":` blocks, `if let`/`while let`/`let ... else`, or-patterns, struct patterns, `vec![]`/`format!()`/`ident!(...)` macro calls, `rust:` raw escape blocks, `#` -> `//` comment preservation, `unsafe:` blocks, `@attr`.
- **CLI & Tooling:** `run`, `build`, `check`, `test`, `transpile [--emit-sourcemap]`, `cargo-build [--online]`, `new`, `convert`, `migrate`, `review [--git]`, `eject [--no-sourcemap]`, `symbolize`, `roundtrip-check`, `format`, `benchmark`, `lsp`, `tooling/vscode-simplerust/`, `tooling/jetbrains-simplerust/`.

## Remaining Boundaries (Documented Explicitly)

- **Online `crates.io` CI verification:** `--online` is implemented on `cargo-build`, while offline CI tests verify multi-crate local path dependencies (`sr_core` + `rs_helper` + `sr_app`) without network fetches.
- **Native in-binary DWARF `.sr` debuginfo:** Production runtime backtraces are mapped via `.simplerust-sourcemap.json` + `simplerust symbolize`; native DWARF/`#line` emission is scheduled for `v0.5.0`.
- **User-defined `macro_rules!` & async executor crates:** Balanced macro calls and `async`/`await` syntax are supported natively; `macro_rules!` definitions use `rust:` escape blocks.

## Current Test Results (Verified via `bash scripts/verify.sh`)

- **Formatting (`cargo fmt --all -- --check`):** Pass
- **Lint (`cargo clippy --workspace --all-targets -- -D warnings`):** Pass (0 warnings)
- **Unit tests:** **24/24** passing (`cli`: 2, `codegen`: 3, `diagnostics`: 2, `format`: 2, `lexer`: 6, `parser`: 3, `reverse`: 6)
- **Integration tests (`simplerust-cli`):** **29/29** passing (`0` ignored):
  - `adversarial`: 3/3
  - `compile_fail`: 4/4
  - `conformance`: 4/4 (including `15_tier0_syntax_and_macros.sr` and `16_concurrency_threads_channels.sr` across 16/16 fixtures, plus 6/6 examples)
  - `differential`: 1/1 (including `concurrency.sr` vs `concurrency.rs` across 11/11 pairs)
  - `reverse_roundtrip`: 2/2
  - `tooling`: 15/15 (including mixed workspace `cargo-build`/`eject`/`cargo test --offline`, `symbolize_text`, semantic LSP `documentSymbol`/`hover`/`definition`/`completion`, Tier-0 reverse + `roundtrip_check_file`, and `review_git_diff`)

## Compatibility Metrics

- **Tracked Rust feature areas:** **15/19** Supported (78.9%), **4/19** Partial (21.1%), **0/19** Not Started (0.0%) (**19/19** Supported or Partial). See [COMPATIBILITY.md](COMPATIBILITY.md).

## Tasks In Progress

- None (`v0.4.0` Tier-0 Service Readiness complete).

## Recommended Next Actions (v0.5.0)

1. Run network-enabled CI workflows against `crates.io` (`serde`, `thiserror`, `clap`, `tokio`) using `simplerust cargo-build --online`.
2. Add `#line` / native DWARF debuginfo emission alongside `.simplerust-sourcemap.json`.
3. Upgrade `simplerust-reverse` toward a lossless CST engine preserving inline end-of-line trivia and SARIF PR outputs.
