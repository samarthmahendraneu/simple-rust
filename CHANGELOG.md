# Changelog

## 0.2.0 (2026-12-08) — Phases 2–7 Core Completion & Release
- **Phase 2:** Added tuple indexing (`t.0`, `t.1.0`), fixed-size array types (`[T; N]`), repeat array literals (`[val; N]`), and multi-file `.sr` module trees (`module` declarations + recursive `rustc` compilation).
- **Phase 3:** Added `trait` definitions (required/default methods & associated types `type Item`), `implement Trait for Type` associated type bindings, `dynamic Trait` (`dyn Trait`), `Trait[Item = T]` constraints, `lambda(...) => expr` / `move lambda(...) => expr` closures, and `Fn`/`FnMut`/`FnOnce` function-trait types (`ADR-004`, `ADR-005`).
- **Phase 4:** Added `@attr(...)` attributes, `async`/`await`, explicit `unsafe:` blocks, `const` generics, `extern "C"` FFI functions, `assert`/`panic` lowering, `simplerust test`, and `simplerust cargo-build` Cargo bridge (`ADR-006`).
- **Phase 5:** Expanded `simplerust-reverse` (`struct`, `enum`, `impl`, `trait`, `match`, attributes, lifetimes, closures) and added `simplerust migrate <src_dir> -o <dst_dir>`.
- **Phase 6:** Added `simplerust-format` (`simplerust format [--check]`), std-only JSON-RPC stdio LSP (`simplerust lsp`), `simplerust benchmark`, and VS Code extension (`tooling/vscode-simplerust/`).
- **Phase 7:** Added GitHub Actions CI (`.github/workflows/ci.yml`), GitHub Pages documentation site (`docs/`), updated benchmarks (`BENCHMARKS.md`), and Independent Reviewer audit.

## 0.1.0 (2026-12-08) — Phase 1 Bootstrap
- Initialized SimpleRust workspace with 7 zero-dependency Rust crates, specification, grammar, ADRs (`ADR-001`–`ADR-003`), CLI, and conformance/differential/compile-fail/fuzz test suites.
