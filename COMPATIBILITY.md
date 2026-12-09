# Rust Compatibility Matrix

**Toolchain pinned for verification:** `rustc 1.91.1 (ed61e7d7e 2025-11-07)`

**Methodology:** Compatibility is tracked across the 19 Rust language feature areas defined in the factory charter. A feature is marked **Supported** only when grammar, lowering, positive conformance tests, and differential/compile-fail tests exist; **Partial** when a working subset is verified; **Not Started** otherwise.

Summary: **3 Supported**, **7 Partial**, **9 Not Started** out of **19 tracked areas** (15.8% fully supported, 52.6% with at least partial verified support).

| # | Rust Feature Area | Status | Verified Coverage | Gaps / Notes |
|---|---|---|---|---|
| 1 | Functions & closures | Partial | `function`, `public`, methods (`self`, `borrow self`, `borrow mutable self`), return types, recursion | Closures not yet supported |
| 2 | Structs & enums | Supported | `struct` (fields, visibility), `enum` (unit, tuple, struct variants), `implement` blocks | Tuple structs (`struct Foo(T)`) pending |
| 3 | Pattern matching | Partial | `match`/`case`, wildcards, literals, variant destructuring, tuples, `if` guards | Or-patterns (`a \| b`), struct pattern fields pending |
| 4 | Ownership & borrowing | Supported | `let`, `let mutable`, `borrow`, `borrow mutable`, verified `rustc` borrow-check failures | Raw pointers / interior mutability helpers via std only |
| 5 | Lifetimes | Partial | Generic `lifetime a` params and `borrow lifetime a [mutable] T` (including `lifetime static`) | Struct lifetime bounds & elision edge-case tests pending |
| 6 | Generics | Partial | Generic functions, structs, enums, `Vector[T]()`, `HashMap[K, V]()` | `where` clauses pending |
| 7 | Traits & implementations | Partial | `implement Trait for Type:` blocks and type bounds | `trait Name:` definition blocks pending |
| 8 | Associated types | Not Started | — | Planned Phase 3 |
| 9 | Async/await | Not Started | — | Planned Phase 4 |
| 10 | Concurrency | Not Started | — | `std::thread` partially usable via imports; untested |
| 11 | Unsafe code | Not Started | — | Intentionally omitted in Phase 1–3; planned Phase 4 |
| 12 | FFI | Not Started | — | Planned Phase 4 |
| 13 | Modules & visibility | Partial | `public`, `import a.b`, `import a.b as c`, `import a.b: X, Y` | Multi-file `.sr` module trees (`mod`) pending |
| 14 | Attributes | Not Started | — | Planned Phase 4 (`derive`, `cfg`, etc.) |
| 15 | Declarative macros | Partial | `print` -> `println!`, `eprint` -> `eprintln!` builtin lowering | User-defined `macro_rules!` & general `!` calls pending |
| 16 | Procedural macros | Not Started | — | Planned Phase 4 |
| 17 | Conditional compilation | Not Started | — | Planned Phase 4 |
| 18 | Const generics | Not Started | — | Planned Phase 4 |
| 19 | Rust editions | Supported | Workspace pinned to Rust Edition 2021 (`rustc 1.91.1`) | Edition flag pass-through configurable |
