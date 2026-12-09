# SimpleRust Engineering Backlog

Ordered by priority and mapped to owning factory roles.

## P0 — Immediate Next Cycle (Phase 2/3 Completion)
1. **Tuple indexing & fixed-size array types** (`t.0`, `[Int32; 4]`) — *Compiler Engineer + Transpiler Engineer*
2. **Trait definitions (`trait Name:`)** with required/default methods — *Principal Language Architect + Ownership Specialist*
3. **Readable closure syntax** (e.g., `fn(x) => expr` or `lambda x: expr` with ADR evaluation) — *Principal Language Architect*
4. **Multi-file `.sr` module compilation** (`simplerust build` compiling module trees) — *Rust Ecosystem Engineer*
5. **Associated types & `dynamic Trait` end-to-end tests** — *Ownership Specialist + Verification Engineer*

## P1 — Cargo & Ecosystem Integration (Phase 4)
6. **`simplerust.toml` -> `Cargo.toml` generator** for external crate dependencies — *Rust Ecosystem Engineer*
7. **Attributes (`#[derive(...)]` / `@derive(...)` ADR)** — *Principal Language Architect + Transpiler Engineer*
8. **`async`/`await` syntax and lowering** — *Transpiler Engineer*
9. **Native Rust escape blocks (`rust:` or `raw_rust:`)** tracked separately from native `.sr` syntax — *Principal Language Architect*

## P2 — Reverse Transpilation & DX (Phases 5–6)
10. **Expand `simplerust-reverse`** to handle `struct`, `enum`, `impl`, `match`, `Result`/`?`, and comment preservation — *Reverse Transpiler Engineer*
11. **`simplerust format`** canonical `.sr` formatter — *Developer Experience Engineer*
12. **`simplerust test`** command bridging to `rustc --test` / `cargo test` — *Developer Experience Engineer*
13. **Column-accurate SourceMap spans** (currently line-level remapping) — *Developer Experience Engineer*
