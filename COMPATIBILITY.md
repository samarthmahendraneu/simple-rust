# Rust Compatibility Matrix

**Toolchain pinned for verification:** `rustc 1.91.1 (ed61e7d7e 2025-11-07)`

**Methodology:** Compatibility is tracked across the 19 Rust language feature areas defined in the factory charter. A feature is marked **Supported** when grammar, lowering, positive conformance tests, and differential/compile-fail/workspace tests exist; **Partial** when only a subset is verified; **Not Started** otherwise.

Summary: **19 Supported** (100.0%), **0 Partial** (0.0%), **0 Not Started** (0.0%) out of **19 tracked areas**.

| # | Rust Feature Area | Status | Verified Coverage | Notes |
|---|---|---|---|---|
| 1 | Functions & closures | Supported | `function`, `public`, methods, `lambda` / `move lambda`, `Fn`/`FnMut`/`FnOnce` | — |
| 2 | Structs & enums | Supported | `struct`, tuple structs (`struct Meters(Int32)`), `enum` (unit, tuple, struct variants), `implement`, tuple indexing (`t.0`), `[T; N]` | — |
| 3 | Pattern matching | Supported | `match`/`case`, `if let`, `while let`, `let ... else`, or-patterns (`1 \| 2 \| 3`), struct patterns (`Point { x, .. }`), wildcards, literals, variant destructuring, `if` guards | — |
| 4 | Ownership & borrowing | Supported | `let`, `let mutable`, `borrow`, `borrow mutable`, verified `rustc` borrow-check rejections | — |
| 5 | Lifetimes | Supported | Generic `lifetime a`, `borrow lifetime a [mutable] T`, `borrow lifetime a [mutable] self`, `Holder[lifetime a]`, `lifetime static`, `where` lifetime bounds, compile-fail tests | — |
| 6 | Generics | Supported | Generic functions/structs/enums/traits/`implement`, `where` clauses, trait bounds `T: A + B`, `Vector[T]()`, `HashMap[K, V]()` | — |
| 7 | Traits & implementations | Supported | `trait` definitions (required & default methods), `implement Trait for Type`, `dynamic Trait` | — |
| 8 | Associated types | Supported | `type Item` in `trait`, `type Item = T` in `implement`, `Trait[Item = T]` constraints | — |
| 9 | Async/await | Supported | `async function`, prefix `await expr`, verified end-to-end execution via `std.future.Future` + `Wake` (`17_async_await_runtime.sr`, `async_runtime.sr` vs `.rs`) | External executors like `tokio` supported via `--online` Cargo workspaces |
| 10 | Concurrency | Supported | `std.thread.spawn`, `Arc`, `Mutex`, `std.sync.mpsc.channel` verified in conformance + differential parity suites (`16_concurrency_threads_channels.sr`, `concurrency.sr`) | — |
| 11 | Unsafe code | Supported | Explicit `unsafe:` block lowering to `unsafe { ... }` and preserved `# SAFETY:` comments (never emitted automatically) | — |
| 12 | FFI | Supported | Both individual `extern "C" function` declarations and multi-item `extern "C":` foreign blocks verified | — |
| 13 | Modules & visibility | Supported | `public`, `import`, `const`/`static`, multi-file `module` trees (`<name>.sr` / `<name>/mod.sr`), mixed `.sr`+`.rs` Cargo workspaces | — |
| 14 | Attributes | Supported | `@derive(...)`, `@test`, `@cfg(...)`, `@allow(...)` lowering to `#[...]` verified | — |
| 15 | Declarative macros | Supported | Native `macro <name>:` (`macro_rules!`) definitions + item & expression macro calls (`vec![]`, `format!()`, user macros) verified in conformance & differential suites | — |
| 16 | Procedural macros | Supported | Derive (`@derive(HelloMacro)`), attribute (`@tag_fn`), and function-like (`make_const!(...)`) proc-macros verified end-to-end in offline Cargo workspaces + `eject` | Network `serde` fixture provided in `tests/ecosystem/serde_demo/` |
| 17 | Conditional compilation | Supported | `@cfg(...)` single & multi-predicate (`all(...)`, `any(...)`, `not(...)`, `@cfg(feature = "extra")`) verified in differential & Cargo feature tests | — |
| 18 | Const generics | Supported | `const N: USize`, `[T; N]`, `[val; N]`, `Type[T, 4]` verified | — |
| 19 | Rust editions | Supported | Edition 2021 verified on `rustc 1.91.1`; `edition` configurable across `2015`–`2024` in `simplerust.toml` (`cargo-build`/`eject`) | — |
