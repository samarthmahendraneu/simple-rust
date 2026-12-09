# Getting Started with SimpleRust

## 1. Hello World

Create `hello.sr`:

```python
public function main():
    print("Hello from SimpleRust!")
```

Run it:

```bash
cargo run -p simplerust-cli -- run examples/hello.sr
```

## 2. Ownership & Borrowing

SimpleRust uses explicit `borrow` and `borrow mutable` keywords instead of `&` and `&mut`:

```python
function add_suffix(text: borrow mutable String):
    text.push_str("!")

public function main():
    let mutable msg = String.from("Memory safe")
    add_suffix(borrow mutable msg)
    print("{}", msg)
```

Notice that `msg` is still checked by Rust's borrow checker. Attempting to mutate an immutable binding or hold two mutable borrows simultaneously fails compilation with source-mapped diagnostics.

## 3. Collections, Structs, and Pattern Matching

See [examples/structs_and_control_flow.sr](../../examples/structs_and_control_flow.sr) and [examples/hashmap_users.sr](../../examples/hashmap_users.sr) for complete runnable programs.
