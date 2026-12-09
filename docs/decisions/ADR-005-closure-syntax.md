# ADR-005: Readable Closure Syntax (`lambda` / `move lambda`)

- **Status:** Accepted
- **Date:** 2026-12-08
- **Owner:** Principal Language Architect (Agent 1)

## Decision

Instead of Rust's `|x| expr` pipe syntax (which visually collides with bitwise OR and vertical-bar tokens), SimpleRust introduces explicit closure expressions:

- `lambda(x) => x + 1` -> `|x| x + 1`
- `lambda(x: Int32, y: Int32) => x + y` -> `|x: i32, y: i32| x + y`
- `lambda() => 42` -> `|| 42`
- `move lambda(x) => x + captured` -> `move |x| x + captured`

## Rationale

- Preserves Python-like `lambda` readability while retaining explicit `move` capture semantics and optional parameter type annotations.
- Lowers 1:1 to Rust closures with zero allocations or boxing.
