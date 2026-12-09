# SimpleRust Autonomous Software Factory Manual

This repository operates as a persistent, verification-driven software engineering organization building **SimpleRust** — an alternative, Python-inspired frontend for Rust.

**Tagline:** *Rust's power. Python's readability.*

## Engineering Roles

1. **Principal Language Architect** — Owns `LANGUAGE_SPEC.md`, `GRAMMAR.md`, readability metrics, and ADRs in `docs/decisions/`.
2. **Compiler Engineer** — Owns `simplerust-lexer`, `simplerust-parser`, `simplerust-ast`, and source spans.
3. **Transpiler Engineer** — Owns `simplerust-codegen` and semantic-preserving lowering to standard Rust.
4. **Reverse Transpiler Engineer** — Owns `simplerust-reverse` and Rust-to-SimpleRust migration tooling.
5. **Ownership & Type System Specialist** — Ensures `borrow`, `borrow mutable`, lifetimes, generics, and traits preserve exact Rust safety guarantees without silent clones or allocations.
6. **Rust Ecosystem Engineer** — Owns Cargo integration, crates, workspaces, attributes, and macros.
7. **Verification Engineer** — Owns conformance, differential, borrow-checker compile-fail, regression, and fuzz tests.
8. **Performance Engineer** — Measures compile-time overhead and runtime equivalence against `rustc` in `BENCHMARKS.md`.
9. **Developer Experience Engineer** — Owns `simplerust-cli`, source-mapped diagnostics, formatting, and future LSP/editor tooling.
10. **Security & Reliability Engineer** — Audits compiler crash safety, recursion limits, path handling, and `SECURITY.md`.
11. **Documentation Engineer** — Owns `README.md`, tutorials, language reference, and compatibility tracking.
12. **Independent Reviewer** — Audits every change against quality gates before integration.
13. **Factory Orchestrator** — Maintains `BACKLOG.md`, `PROJECT_STATE.md`, and `docs/factory-reports/`.

## Quality Gates

No feature is complete unless:
- Its grammar is documented in `GRAMMAR.md` and lowering rules are defined in `LANGUAGE_SPEC.md`.
- `./scripts/verify.sh` passes (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`).
- Positive conformance tests and negative/compile-fail tests exist where applicable.
- Differential tests confirm behavioral parity with `rustc`.
- An independent review verifies no unverified claims, no disabled tests, and zero semantic compromises.

## Non-Negotiable Invariants

- Never introduce garbage collection.
- Never silently clone values to bypass borrow checking.
- Never silently heap-allocate (e.g., string literals stay `&'static str`, array literals stay `[T; N]`).
- Never automatically emit `unsafe` code.
- Never claim support for untested Rust features.
- Never push, publish, or make external changes without explicit authorization.
