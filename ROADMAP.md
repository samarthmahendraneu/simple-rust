# SimpleRust Development Roadmap

Milestones advance strictly based on verified exit criteria, never elapsed time.

## Phase 1 — Bootstrap *(Complete in Run 001)*
- [x] Initialize repository, workspace crates, and persistent factory governance
- [x] Define initial language specification (`LANGUAGE_SPEC.md`) and EBNF grammar (`GRAMMAR.md`)
- [x] Implement lexer with indentation processing and parser with Pratt precedence
- [x] Implement semantic-preserving Rust codegen with source map
- [x] Compile and execute Hello World and core examples via `rustc`
- [x] Establish automated verification (`./scripts/verify.sh`), conformance, differential, compile-fail, regression, and fuzz tests

## Phase 2 — Core Language *(Substantially Implemented; Remaining Items in Backlog)*
- [x] Variables (`let`, `let mutable`), primitive type aliases, functions, expressions, precedence
- [x] Control flow (`if`/`elif`/`else`, `while`, `for`, `loop`/`break`/`continue`)
- [x] Collections (`Vector[T]`, `HashMap[K, V]`), structs, enums, `implement` blocks, `match`/`case`
- [x] Tuple indexing (`t.0`, `t.1.0`) and fixed-size array types/repeat literals (`[T; N]`, `[v; N]`)
- [ ] Multi-file local modules (`mod` / `import` resolution across `.sr` files)

## Phase 3 — Rust Semantics *(Core Implemented; Expanding)*
- [x] Ownership, `borrow`, `borrow mutable`, explicit `lifetime` parameters and `&'a T` annotations
- [x] Generic functions/structs/enums, `try` error propagation (`?`), verified borrow-check rejections
- [ ] Trait definitions (`trait Foo:`) and `implement Trait for Type:` with associated types
- [ ] Closures (`|x| ...` / readable closure syntax) and iterator combinators
- [ ] Explicit `dynamic Trait` (`dyn Trait`) object tests

## Phase 4 — Ecosystem Compatibility *(Not Started)*
- [ ] Cargo project generation and `simplerust.toml` -> `Cargo.toml` dependency integration
- [ ] External crate testing (`serde`, `tokio`, `clap`, etc.)
- [ ] `async`/`await`, threads, attributes, `unsafe` blocks, FFI, declarative/procedural macro escape hatches

## Phase 5 — Reverse Compilation *(Experimental Prototype Started)*
- [x] Initial Rust-to-SimpleRust converter (`simplerust-reverse`) for core Rust subset + round-trip test
- [ ] Full Rust syntax coverage (traits, generics, macros, lifetimes, match arms)
- [ ] Comment and doc-comment preservation across complex files
- [ ] Repository-wide migration CLI (`simplerust migrate <dir>`)

## Phase 6 — Production Tooling *(Not Started)*
- [ ] Code formatter (`simplerust format`)
- [ ] Language Server Protocol (`simplerust lsp`) with go-to-definition and inline rustc diagnostics
- [ ] VS Code extension and TextMate grammar

## Phase 7 — Production Hardening *(Not Started)*
- [ ] Large-scale Rust Book & Rust By Example conformance corpus
- [ ] Continuous fuzzing (cargo-fuzz / LibFuzzer) and security audit
- [ ] Release engineering and production documentation
