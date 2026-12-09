# SimpleRust Language Specification (v0.2.0)

This specification defines the currently implemented syntax and exact Rust lowering rules for SimpleRust. Every construct has a deterministic, zero-overhead Rust representation.

## 1. Lexical Structure & Indentation

- **Encoding:** Valid UTF-8 source files with `.sr` extension. NUL bytes (`\0`) are rejected (`E0005`).
- **Line Endings:** Both LF (`\n`) and CRLF (`\r\n`) are supported.
- **Indentation:** Python-style `INDENT` and `DEDENT` tokens track block structure.
  - **Spaces only:** Tab characters (`\t`) in leading indentation are rejected (`E0001`).
  - **Depth limit:** Maximum indentation nesting is 128 levels (`E0002`).
  - **Dedent matching:** Dedents must match an active indentation level on the stack (`E0003`).
- **Implicit Line Continuation:** Inside `(...)`, `[...]`, or `{...}`, newlines and indentation changes are suppressed so multi-line expressions, parameter lists, and struct literals require no backslashes.
- **Comments:**
  - `# ...` — Line comment (ignored).
  - `## ...` — Documentation comment (lowered to Rust `/// ...`). `###...` is treated as a regular comment.

## 2. Keywords & Type Aliases

### Keyword Mapping

| SimpleRust | Rust | Notes |
|---|---|---|
| `function` | `fn` | Function declaration |
| `public` | `pub` | Visibility modifier |
| `let` | `let` | Binding |
| `mutable` | `mut` | Mutability modifier |
| `borrow T` | `&T` | Shared reference type / borrow expression |
| `borrow mutable T` | `&mut T` | Exclusive mutable reference / borrow |
| `lifetime a` | `'a` | Explicit lifetime parameter or reference annotation |
| `implement` | `impl` | Inherent or trait implementation block |
| `trait` | `trait` | Trait definition block (associated types, required and default methods) |
| `type` | `type` | Associated type declaration (`trait`) or binding (`implement`) |
| `dynamic` | `dyn` | Dynamic trait object prefix (`dynamic Trait` -> `dyn Trait`) |
| `lambda` / `move lambda` | `\|...\|` / `move \|...\|` | Closure expression (`lambda(x) => x + 1`) |
| `@attr(...)` | `#[attr(...)]` | Item or method attribute (`@derive(Debug)`, `@test`, `@cfg(...)`) |
| `async` / `await` | `async` / `.await` | Async function and prefix await expression |
| `unsafe:` | `unsafe { ... }` | Explicit unsafe block (never emitted automatically) |
| `const N: T` | `const N: T` | Const generic parameter |
| `extern "C"` | `extern "C"` | ABI function declaration for FFI |
| `assert` / `panic` | `assert!` / `panic!` | Assertion and panic builtin lowering |
| `import` | `use` | Module/item import |
| `module` | `mod` | Submodule declaration (resolves `<name>.sr` or `<name>/mod.sr`) |
| `as` | `as` | Import aliasing or type cast |
| `try expr` | `expr?` | Fallible error propagation |
| `and` / `or` / `not` | `&&` / `\|\|` / `!` | Logical operators |
| `elif` | `else if` | Chained conditional branch |
| `case` | `<arm> =>` | Pattern arm inside `match` |
| `pass` | `/* pass */` | Explicit empty block marker |

### Built-in Type Name Lowering

SimpleRust provides descriptive aliases for Rust primitive and standard collection types:

| SimpleRust | Rust |
|---|---|
| `Int8`, `Int16`, `Int32`, `Int64`, `Int128`, `ISize` | `i8`, `i16`, `i32`, `i64`, `i128`, `isize` |
| `UInt8`, `UInt16`, `UInt32`, `UInt64`, `UInt128`, `USize` | `u8`, `u16`, `u32`, `u64`, `u128`, `usize` |
| `Float32`, `Float64` | `f32`, `f64` |
| `Bool`, `Char` | `bool`, `char` |
| `Vector[T]` | `Vec<T>` |
| `Type[A, B]` | `Type<A, B>` |
| `[T; N]` | `[T; N]` |
| `[T]` | `[T]` |
| `()` | `()` |

## 3. Exact Lowering Rules

### 3.1 Zero-Silent-Allocation & Zero-Silent-Clone Guarantee

- String literals `"hello"` ALWAYS lower to `"hello"` (`&'static str`), never `String::from(...)`.
- Array literals `[1, 2, 3]` and repeat literals `[0; 4]` ALWAYS lower to fixed-size stack arrays (`[1, 2, 3]` / `[0; 4]`), never `vec![...]`.
- Tuple indexing `pair.0` (including nested `pair.1.0`) lowers directly to Rust tuple field access (`pair.0`, `pair.1.0`).
- Values are NEVER cloned automatically; ownership moves and borrow-checker errors surface directly from `rustc`.

### 3.2 Generic Constructor Sugar

When a generic type is invoked with zero value arguments — `Type[T1, T2]()` — it lowers to `Type::<T1, T2>::new()`:

```python
let mutable map = HashMap[String, Int32]()
# lowers to:
let mut map = HashMap::<String, i32>::new();
```

When invoked with arguments `func[T](x, y)`, it lowers to `func::<T>(x, y)`.

### 3.3 Path vs. Member Resolution (`.` vs `::`)

SimpleRust uses `.` for both module/type paths and field/method access where unambiguous:

1. Explicit `a::b` is always preserved as `a::b`.
2. During codegen, the compiler tracks:
   - Imported module aliases/leaf names (`import std.fs` registers `fs`, `import std.io as io` registers `io`).
   - Declared/imported type names (`struct`, `enum`, PascalCase imported items, and standard Rust/SimpleRust prelude types: `String`, `Vec`, `Vector`, `HashMap`, `HashSet`, `Option`, `Result`, `Box`, `File`, `Path`, `PathBuf`).
   - Scoped local variable bindings (`let`, parameters, `for` patterns, `case` patterns).
3. For `base.member`: if the root identifier of `base` is a registered module or type name **and is NOT shadowed by a local variable binding**, `.` lowers to `::` (`std.fs.read_to_string` -> `std::fs::read_to_string`, `String.from` -> `String::from`, `MyEnum.Variant` -> `MyEnum::Variant`). Otherwise it lowers to `.` (`user.name`).

### 3.4 `print` and `eprint` Lowering

Because SimpleRust avoids sigil-heavy `!` macro syntax for standard printing:
- `print()` -> `println!()`
- `print("fmt {}", x)` (first argument is a string literal) -> `println!("fmt {}", x)`
- `print(x)` or `print(x, y)` (first argument is non-literal) -> `println!("{}", x)` / `println!("{} {}", x, y)`
- `eprint(...)` lowers identically to `eprintln!(...)`.

### 3.5 `try` Error Propagation

- `try expr` lowers to `expr?` (wrapped in parentheses `(expr)?` if `expr` is a compound binary, unary, or range expression to preserve precedence).

### 3.6 `borrow` and `lifetime`

- Type position:
  - `borrow T` -> `&T`
  - `borrow mutable T` -> `&mut T`
  - `borrow lifetime a T` -> `&'a T`
  - `borrow lifetime a mutable T` -> `&'a mut T`
- Expression position:
  - `borrow expr` -> `&expr`
  - `borrow mutable expr` -> `&mut expr`
- Generic parameters:
  - `function foo[lifetime a, T](x: borrow lifetime a T)` -> `fn foo<'a, T>(x: &'a T)`

## 4. Currently Unsupported Rust Features

The following Rust capabilities remain unsupported in v0.2.0 and are tracked in [BACKLOG.md](BACKLOG.md) and [COMPATIBILITY.md](COMPATIBILITY.md):
- `where` clauses on generic bounds and tuple structs (`struct Wrapper(Int32)`)
- Or-patterns (`case 1 | 2:`) and struct field pattern destructuring (`case Point { x, y }:`)
- User-defined declarative macros (`macro_rules!`) and procedural macro syntax adapters
- Foreign library `extern "C" { ... }` blocks (individual `extern "C" function` declarations are supported)
- Dedicated `std.thread` concurrency test suite and external online crate corpus (`serde`, `tokio`)
