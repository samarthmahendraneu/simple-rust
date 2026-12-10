# SimpleRust 1.x Stability & Compatibility Guarantee

**Effective Version:** `1.0.0` (2026-12-09)

## 1. Frozen `.sr` Grammar (SemVer 1.x)
All language constructs specified in [GRAMMAR.md](../GRAMMAR.md) (`v1.0.0`) and [LANGUAGE_SPEC.md](../LANGUAGE_SPEC.md) (`v1.0.0`) are covered by SimpleRust's backward-compatibility guarantee throughout the `1.x` release line:
- Valid `.sr` programs targeting `1.0.0` will continue to lex, parse, and lower with preserved Rust ownership/borrowing/lifetime semantics across all `1.y.z` upgrades.
- Breaking syntax changes require a `2.0.0` major release and a documented migration tool.
- Contextual keywords (`rust:`, `macro <name>:`) remain strictly contextual so existing identifiers stay valid.

## 2. SourceMap JSON Schema Stability (`v1` & `v2`)
- `SourceMap::to_json` emits schema `"version": 2` (`rs_file`, `sr_file`, `rs_line`, `rs_col`, `rs_end_col`, `sr_line`, `sr_col`).
- `simplerust symbolize` and `simplerust bp` guarantee backward-compatible parsing of both `"version": 1` and `"version": 2` sourcemap JSON files throughout `1.x`.

## 3. CLI Exit Code & Command Stability
- Exit code `0` on success (`run`, `build`, `check`, `test`, `transpile`, `cargo-build`, `new`, `convert`, `migrate`, `review`, `eject`, `symbolize`, `bp`, `roundtrip-check`, `format --check`, `benchmark`, `lsp`), non-zero on validation/compiler/test failure or unformatted source under `format --check`.

## 4. Zero-Lock-In Ejection Guarantee
- `simplerust eject <src_dir> -o <dst_dir>` guarantees output crates compile cleanly with standard `cargo` and `rustc` with zero runtime dependency on SimpleRust.
- Non-Negotiable Compiler Invariants remain permanently enforced: `#![forbid(unsafe_code)]`, zero third-party compiler dependencies (`std`-only), zero GC, zero silent clones/allocations, and zero automatic `unsafe` injection.
