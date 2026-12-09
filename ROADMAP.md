# SimpleRust Development Roadmap

Milestones advance strictly based on verified exit criteria, never elapsed time.

## Phase 1 — Bootstrap *(Complete — v0.1.0)*
- [x] Initialize repository, workspace crates, and persistent factory governance
- [x] Define initial language specification (`LANGUAGE_SPEC.md`) and EBNF grammar (`GRAMMAR.md`)
- [x] Implement lexer with indentation processing and parser with Pratt precedence
- [x] Implement semantic-preserving Rust codegen with source map
- [x] Compile and execute Hello World and core examples via `rustc`
- [x] Establish automated verification (`scripts/verify.sh`), conformance, differential, compile-fail, regression, and fuzz tests

## Phase 2 — Core Language *(Complete — v0.2.0)*
- [x] Variables (`let`, `let mutable`), primitive type aliases, functions, expressions, precedence
- [x] Control flow (`if`/`elif`/`else`, `while`, `for`, `loop`/`break`/`continue`)
- [x] Collections (`Vector[T]`, `HashMap[K, V]`), structs, enums, `implement` blocks, `match`/`case`
- [x] Tuple indexing (`t.0`, `t.1.0`) and fixed-size array types/repeat literals (`[T; N]`, `[v; N]`)
- [x] Multi-file `.sr` module compilation (`module` declarations resolving `<name>.sr` and `<name>/mod.sr`)

## Phase 3 — Rust Semantics *(Complete — v0.2.0)*
- [x] Ownership, `borrow`, `borrow mutable`, explicit `lifetime` parameters and `&'a T` annotations
- [x] Generic functions/structs/enums, `try` error propagation (`?`), verified borrow-check rejections
- [x] Trait definitions (`trait Name:`) with required/default methods, associated types (`type Item`), and `dynamic Trait` (`dyn Trait`)
- [x] Readable closures (`lambda(...) => expr` and `move lambda(...) => expr`, `Fn`/`FnMut`/`FnOnce` types)

## Phase 4 — Ecosystem Compatibility *(Core Implemented — v0.2.0)*
- [x] Attributes (`@derive`, `@test`, `@cfg`, `@allow` -> `#[...]`) and `simplerust test` (`rustc --test`)
- [x] `async`/`await`, explicit `unsafe:` blocks, `const` generics, `extern "C"` FFI functions
- [x] Cargo bridge (`simplerust cargo-build` translating `simplerust.toml` -> `.simplerust/Cargo.toml`)
- [ ] External third-party crate compatibility corpus (`serde`, `tokio`, etc., requires online Cargo environment)
- [ ] Declarative `macro_rules!` and procedural macro adapters

## Phase 5 — Reverse Compilation *(Core Implemented — v0.2.0)*
- [x] Rust-to-SimpleRust conversion supporting functions, borrows, lifetimes, `struct`, `enum`, `impl`, `trait`, `match`, attributes, and closures
- [x] Round-trip verification on multi-construct fixtures (`roundtrip_basic.rs`, `roundtrip_structs_match.rs`)
- [x] Directory migration CLI (`simplerust migrate <src_dir> -o <dst_dir>`)
- [ ] Full real-world crate migration corpus (complex macro-heavy crates)

## Phase 6 — Production Tooling *(Core Implemented — v0.2.0)*
- [x] Canonical formatter (`simplerust format [--check]`, `crates/simplerust-format`)
- [x] Language Server Protocol (`simplerust lsp`: JSON-RPC 2.0 over stdio with diagnostics & formatting)
- [x] VS Code extension (`tooling/vscode-simplerust/`: `.sr` grammar, indentation rules, package manifest)
- [x] Benchmark CLI (`simplerust benchmark`)
- [ ] LSP go-to-definition / hover / completion & debugger integration

## Phase 7 — Production Hardening *(Core Implemented — v0.2.0)*
- [x] GitHub Actions CI (`.github/workflows/ci.yml`), GitHub Pages documentation (`docs/`), security policy, and adversarial fuzzing (1,000+ inputs)
- [x] Performance benchmarking (`BENCHMARKS.md`) and Independent Reviewer audit
- [x] SemVer tags (`v0.1.0`, `v0.2.0`) and GitHub Release
- [ ] Large-scale external Rust Book & crate corpus (`cargo-fuzz` LibFuzzer integration)
