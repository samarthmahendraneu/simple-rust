# Syntax Overview & Readability Comparison

## Side-by-Side: Ownership + Error Handling + Iteration

### Rust
```rust
use std::collections::HashMap;

pub fn summarize(scores: &HashMap<&str, i32>) -> Result<i32, &'static str> {
    let mut total = 0;
    for (&name, &score) in scores {
        if score < 0 {
            return Err("negative score");
        }
        println!("{}: {}", name, score);
        total += score;
    }
    Ok(total)
}
```

### SimpleRust
```python
import std.collections: HashMap

public function summarize(scores: borrow HashMap[borrow str, Int32]) -> Result[Int32, borrow lifetime static str]:
    let mutable total = 0
    for (name, score) in scores:
        if score < 0:
            return Err("negative score")
        print("{}: {}", name, score)
        total += score
    return Ok(total)
```

### Readability Evaluation (Section 10 Criteria)

In the snippet above:
- **Structural punctuation removed:** Eliminates 6 curly braces (`{}`), 7 statement-ending semicolons (`;`), 3 `::` path sigils, and 1 `!` macro sigil.
- **Explicit concepts:** `&HashMap<&str, i32>` becomes `borrow HashMap[borrow str, Int32]`; `fn` / `pub` / `mut` become pronounceable words (`function`, `public`, `mutable`).
- **Zero semantic drift:** Lowers to identical Rust AST/types with identical borrow checking and LLVM output.
