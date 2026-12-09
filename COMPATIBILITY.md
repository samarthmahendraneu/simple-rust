# Rust Compatibility Matrix

**Toolchain pinned for verification:** `rustc 1.91.1 (ed61e7d7e 2025-11-07)`

**Methodology:** Compatibility is tracked across the 19 Rust language feature areas defined in the factory charter. A feature is marked **Supported** when grammar, lowering, positive conformance tests, and differential/compile-fail tests exist; **Partial** when a working subset is verified; **Not Started** otherwise.

Summary: **10 Supported** (52.6%), **7 Partial** (36.8%), **2 Not Started** (10.5%) out of **19 tracked areas** (**17/19 = 89.5%** with verified working support).

| # | Rust Feature Area | Status | Verified Coverage | Gaps / Notes |
|---|---|---|---|---|
| 1 | Functions & closures | Supported | `function`, `public`, methods, `lambda` / `move lambda`, `Fn`/`FnMut`/`FnOnce` | — |
| 2 | Structs & enums | Supported | `struct`, `enum` (unit, tuple, struct variants), `implement`, tuple indexing (`t.0`), `[T; N]` | Tuple structs (`struct Foo(T)`) pending |
| 3 | Pattern matching | Partial | `match`/`case`, wildcards, literals, variant destructuring, tuples, `if` guards | Or-patterns (`a \| b`), struct pattern fields pending |
| 4 | Ownership & borrowing | Supported | `let`, `let mutable`, `borrow`, `borrow mutable`, verified `rustc` borrow-check rejections | — |
| 5 | Lifetimes | Partial | Generic `lifetime a`, `borrow lifetime a [mutable] T`, `lifetime static` | Struct lifetime bounds & elision edge-case tests pending |
| 6 | Generics | Partial | Generic functions/structs/enums, trait bounds `T: A + B`, `Vector[T]()`, `HashMap[K, V]()` | `where` clauses pending |
| 7 | Traits & implementations | Supported | `trait` definitions (required & default methods), `implement Trait for Type`, `dynamic Trait` | — |
| 8 | Associated types | Supported | `type Item` in `trait`, `type Item = T` in `implement`, `Trait[Item = T]` constraints | — |
| 9 | Async/await | Partial | `async function`, prefix `await expr` verified with `rustc --emit=metadata` | Runtime execution requires an async executor crate |
| 10 | Concurrency | Not Started | `std.thread` importable | Dedicated concurrency conformance tests pending |
| 11 | Unsafe code | Supported | Explicit `unsafe:` block lowering to `unsafe { ... }` (never emitted automatically) | — |
| 12 | FFI | Partial | `extern "C" function` declarations verified | `extern "C"` foreign import blocks pending |
| 13 | Modules & visibility | Supported | `public`, `import`, multi-file `module` trees (`<name>.sr` / `<name>/mod.sr`) verified | — |
| 14 | Attributes | Supported | `@derive(...)`, `@test`, `@cfg(...)`, `@allow(...)` lowering to `#[...]` verified | — |
| 15 | Declarative macros | Partial | `print`, `eprint`, `assert`, `panic` builtin lowering | User-defined `macro_rules!` & general `!` calls pending |
| 16 | Procedural macros | Not Started | Cargo bridge supports `[dependencies]` passthrough | Proc-macro syntax adapter pending |
| 17 | Conditional compilation | Partial | `@cfg(...)` attribute lowering verified | Multi-target `@cfg` test matrix pending |
| 18 | Const generics | Supported | `const N: USize`, `[T; N]`, `[val; N]`, `Type[T, 4]` verified | Arbitrary const expressions in type position pending |
| 19 | Rust editions | Supported | Edition 2021 verified on `rustc 1.91.1`; `edition` configurable in `simplerust.toml` (`cargo-build`/`eject`) | Single-file CLI commands pin `--edition=2021` |
