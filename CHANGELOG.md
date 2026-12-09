# Changelog

## Unreleased (auto/2026-12-08-tuple-index-array-type)
- Added fixed-size array type syntax (`[T; N]`) and repeat array literals (`[val; N]`).
- Added tuple field indexing (`pair.0`, including nested `pair.1.0`) across lexer, parser, AST, and codegen.
- Added conformance (`10_tuples_and_arrays`), differential (`tuples_arrays`), and borrow-checker (`mutate_immutable_tuple`) tests.

## 0.1.0-alpha (2026-12-08) — Phase 1 Bootstrap
- Initialized SimpleRust workspace with 7 zero-dependency Rust crates: `simplerust-diagnostics`, `simplerust-ast`, `simplerust-lexer`, `simplerust-parser`, `simplerust-codegen`, `simplerust-reverse`, `simplerust-cli`.
- Implemented Python-style indentation lexer, recursive-descent/Pratt parser with recursion depth caps, semantic-preserving Rust code generator, and line-level source-mapped `rustc` diagnostics.
- Implemented CLI commands: `transpile`, `check`, `build`, `run`, `new`, `convert`.
- Added conformance, differential (`rustc` equivalence), compile-fail (frontend + borrow-checker), regression, adversarial fuzz, and round-trip reverse tests.
- Added initial specification, grammar, architecture, roadmap, ADRs, tutorial, and benchmarks.
