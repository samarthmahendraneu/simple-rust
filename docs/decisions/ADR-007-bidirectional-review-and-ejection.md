# ADR-007: First-Class Bidirectional Review (`simplerust review`) and Standalone Ejection (`simplerust eject`)

- **Status:** Accepted (`v0.3.0`)
- **Owners:** Principal Language Architect, Reverse Transpiler Engineer, Transpiler Engineer, Rust Ecosystem Engineer

## Context

Feedback on enterprise adoption identified two structural bottlenecks:
1. **Rust -> SimpleRust Review Bottleneck:** Organizations with existing `.rs` codebases cannot justify rewriting millions of lines before seeing value, yet PR reviewers and polyglot teams struggle with Rust's dense surface syntax.
2. **SimpleRust -> Rust Ejection & Parity Bottleneck:** Adopting an alternative frontend is blocked if teams cannot cleanly inspect, verify, or permanently eject back to idiomatic, standalone Cargo Rust crates at any moment.

## Decision

Elevate both workflows to first-class CLI commands and roadmap phases:
1. **`simplerust review <file.rs> [<new.rs>]`:** Converts single `.rs` files or computes pure-std LCS unified diffs across `.rs -> .sr` conversions (`a/<file>.sr` vs `b/<file>.sr`) without altering the underlying Rust build.
2. **`simplerust eject <src_dir> -o <dst_dir> [--no-fmt]`:** Exports any `.sr` project into an independent Cargo crate (`Cargo.toml` + `src/**/*.rs`) with zero `.simplerust` indirection, zero SimpleRust dependency, and automatic `rustfmt` formatting when available.
3. **Long-Term Roadmap (Phases 8–10):** Dedicate formal milestone tracks (`v0.3.0`–`v1.0.0`) to lossless CST/trivia preservation in `simplerust-reverse`, full Rust parity (including `where` clauses, Cargo workspaces, DWARF source maps, and native-Rust escape blocks) in `simplerust-codegen`.

## Consequences

- Teams gain day-one value via `simplerust review` with zero migration cost.
- Every `.sr` codebase retains a CI-verifiable zero-lock-in escape hatch via `simplerust eject`.
- Both compiler (`SimpleRust -> Rust`) and reverse transpiler (`Rust -> SimpleRust`) share explicit quality gates and compatibility metrics in `ROADMAP.md` and `BACKLOG.md`.
