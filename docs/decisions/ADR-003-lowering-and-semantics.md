# ADR-003: Semantic Lowering Rules and Zero-Silent-Allocation Guarantee

- **Status:** Accepted
- **Date:** 2026-12-08
- **Owner:** Principal Language Architect (Agent 1) + Ownership Specialist (Agent 5)

## Decision

1. **Type Aliases:** Descriptive names (`Int32` -> `i32`, `Float64` -> `f64`, `Bool` -> `bool`, `Vector[T]` -> `Vec<T>`) map 1:1 to standard Rust types with zero wrapper types.
2. **No Silent Heap Allocations or Clones:**
   - String literals `"abc"` always remain `&'static str` (never `.to_string()`).
   - Array literals `[1, 2, 3]` always remain fixed-size `[T; N]` stack arrays (never `vec![]`).
   - Values are never implicitly cloned.
3. **Zero-Argument Generic Constructor Sugar:** `Type[A, B]()` lowers deterministically to `Type::<A, B>::new()`. Non-empty argument calls `f[T](x)` lower to `f::<T>(x)`.
4. **Unambiguous `.` to `::` Resolution:** Imported module names, declared `struct`/`enum` names, imported PascalCase symbols, and standard prelude types (`String`, `Vec`, `Vector`, `HashMap`, `HashSet`, `Option`, `Result`, `Box`, `File`, `Path`, `PathBuf`) lower `Name.member` to `Name::member` unless shadowed by a local variable binding in scope.
5. **`print` / `eprint`:** Lower directly to `println!` / `eprintln!`, automatically inserting `"{}"` placeholders only when the first argument is not a string literal.
