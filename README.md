# SimpleRust

**Rust's power. Python's readability.**

SimpleRust (`.sr`) is an indentation-based, readable frontend for the Rust programming language that compiles down to clean, semantic-preserving Rust source code and delegates ownership checking, type inference, LLVM optimization, and native code generation to `rustc` and Cargo.

## Why SimpleRust?

Rust's ownership model, zero-cost abstractions, and memory safety are unmatched, while its punctuation-dense syntax (`fn`, `pub`, `mut`, `&mut`, `::<>`, `{}`) adds cognitive friction. SimpleRust replaces noisy syntax with explicit, descriptive keywords and Python-style indentation while preserving **100% of Rust's semantics and zero runtime overhead**.

### Side-by-Side Example

**SimpleRust (`examples/ownership_borrow.sr`):**
```python
function append_greeting(message: borrow mutable String):
    message.push_str(" world")

public function main():
    let mutable text = String.from("hello")
    append_greeting(borrow mutable text)
    print("{}", text)
```

**Generated Rust:**
```rust
fn append_greeting(message: &mut String) {
    message.push_str(" world");
}

pub fn main() {
    let mut text = String::from("hello");
    append_greeting(&mut text);
    println!("{}", text);
}
```

## Compiler Pipeline

```text
SimpleRust (.sr) -> Lexer & Indent -> Parser -> AST -> Lowering -> Rust (.rs) -> rustc -> Native Binary
```

## Quick Start

Requires `rustc` and `cargo` (verified with `rustc 1.91.1`).

```bash
# Run verification suite (fmt, clippy, unit/integration/differential tests)
./scripts/verify.sh

# Run a SimpleRust program directly
cargo run -p simplerust-cli -- run examples/hello.sr

# Transpile to Rust
cargo run -p simplerust-cli -- transpile examples/ownership_borrow.sr

# Type-check & borrow-check with source-mapped diagnostics
cargo run -p simplerust-cli -- check examples/structs_and_control_flow.sr

# Build a native binary
cargo run -p simplerust-cli -- build examples/fibonacci.sr --release -o fib

# Experimental Rust -> SimpleRust reverse conversion
cargo run -p simplerust-cli -- convert tests/fixtures/roundtrip_basic.rs
```

## Project Documentation

- [LANGUAGE_SPEC.md](LANGUAGE_SPEC.md) — Syntax and semantic lowering rules
- [GRAMMAR.md](GRAMMAR.md) — Formal EBNF grammar
- [ARCHITECTURE.md](ARCHITECTURE.md) — Compiler architecture & workspace layout
- [ROADMAP.md](ROADMAP.md) — Milestone plan and exit criteria
- [PROJECT_STATE.md](PROJECT_STATE.md) — Live status, test counts, and next actions
- [COMPATIBILITY.md](COMPATIBILITY.md) — Rust feature compatibility matrix
- [BENCHMARKS.md](BENCHMARKS.md) — Compile-time and runtime measurements vs `rustc`
- [SECURITY.md](SECURITY.md) — Compiler security invariants
