# SimpleRust Security Policy & Threat Model

## 1. Compiler Safety Guarantees

1. **Zero Unsafe Code:** The entire SimpleRust compiler workspace enforces `#![forbid(unsafe_code)]` at compile time.
2. **Zero External Dependencies:** All 7 workspace crates depend exclusively on the Rust standard library (`std`), eliminating third-party crate supply-chain risks.
3. **Adversarial Input Resilience:**
   - **Lexer:** Leading tabs (`\t`) and NUL bytes (`\0`) are rejected cleanly with diagnostics (`E0001`, `E0005`). Indentation nesting is capped at 128 levels (`E0002`).
   - **Parser:** Recursive descent and Pratt parsing enforce an explicit nesting/recursion depth cap (`MAX_DEPTH = 64`, `E0100`) so deeply nested parentheses, unary chains, brackets, or blocks cannot trigger stack overflow or process crashes.
   - **Fuzz Verified:** Tested against deep nesting, invalid UTF-8 boundaries, and 1,000+ deterministic malformed inputs with zero panics.

## 2. Filesystem & Process Security

- `simplerust new <name>` strictly validates project names to `[A-Za-z0-9_-]` characters, preventing path traversal (`..`, `/`, `\`).
- Temporary `.rs` and executable artifacts created by `simplerust check` and `simplerust run` use unique per-process/counter filenames inside `std::env::temp_dir()` and are removed automatically via RAII drop guards.
- SimpleRust never automatically injects `unsafe` blocks, silent `.clone()`, or hidden runtime wrappers when lowering user code.

## 3. Reporting Issues

Security issues or compiler panics on malformed input should be filed with a minimal `.sr` reproducer and added to `tests/regression/` or `tests/fuzz/`.
