# ADR-001: Source-to-Source Compiler Targeting `rustc` and Cargo

- **Status:** Accepted
- **Date:** 2026-12-08
- **Owner:** Principal Language Architect (Agent 1)

## Context

SimpleRust aims to deliver Python-like readability with Rust's exact memory safety, ownership/borrowing guarantees, zero runtime overhead, and Cargo ecosystem compatibility.

## Decision

Implement SimpleRust initially as a source-to-source compiler (`.sr` -> `.rs`) written in Rust with zero external dependencies, delegating borrow checking, lifetime validation, trait resolution, type inference, LLVM optimization, and native binary generation to `rustc` (and Cargo in Phase 4).

## Consequences

- **Positive:** Zero semantic divergence on memory safety, full compatibility with Rust's borrow checker and optimizer, rapid iteration without reimplementing LLVM/borrowck.
- **Negative:** Compiler diagnostics from `rustc` must be source-mapped back to `.sr` lines; Rust macro token semantics require explicit design in Phase 4.
