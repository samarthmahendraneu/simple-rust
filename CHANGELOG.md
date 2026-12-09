# Changelog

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
