# SimpleRust Security Policy & Threat Model

## 1. Compiler Safety Guarantees

1. **Zero Unsafe Code:** The entire SimpleRust compiler workspace enforces `#![forbid(unsafe_code)]` at compile time.
2. **Zero External Dependencies:** All 8 workspace crates depend exclusively on the Rust standard library (`std`), eliminating third-party crate supply-chain risks.
3. **Adversarial Input Resilience:**
   - **Lexer:** Tabs (`\t`) outside strings/char literals/comments and NUL bytes (`\0`) are rejected cleanly with diagnostics (`E0001`, `E0005`). Indentation nesting is capped at 128 levels (`E0002`).
   - **Parser & Reverse Transpiler:** Recursive descent / Pratt parsing (`MAX_DEPTH = 64`, `E0100`) and reverse block nesting (`MAX_BLOCK_DEPTH = 128`) prevent stack overflow or OOM on deeply nested inputs.
   - **LSP & Diff Bounds:** `read_lsp_frame` caps header lines (8 KiB, max 64 headers) and frame size (16 MiB); `JsonParser` caps nesting at `MAX_JSON_DEPTH = 64`; `unified_diff` caps LCS DP matrix allocation.
   - **Fuzz & Adversarial Verified (`v0.9.0`):** Tested against deep nesting, invalid UTF-8 boundaries, 50,000 unary operators, security boundary assertions (workspace `..` path traversal, TOML injection, oversized LSP frames, `#![forbid(unsafe_code)]`), **10,000** deterministic PRNG inputs across `lex`/`parse`/`generate`/`format`/`reverse`/LSP with zero panics, plus standalone LibFuzzer (`cargo-fuzz`) targets in `tests/fuzz/`.

## 2. Filesystem & Process Security

- `simplerust new <name>`, workspace `members` validation (`validate_workspace_member_path`), and Cargo manifest validation restrict package names and paths (`[A-Za-z][A-Za-z0-9_-]*`, relative workspace paths without `..`), preventing path traversal and TOML injection.
- `simplerust eject` and `simplerust migrate` skip symlinks, track visited canonical directories to avoid symlink cycles, and exclude `.git`/`.simplerust`/`target` and nested destination directories.
- Temporary `.rs` and executable artifacts created by `simplerust check` and `simplerust run` are stored inside exclusively-created (`O_CREAT | O_EXCL` / `0700` on Unix) per-operation directories inside `std::env::temp_dir()` and removed automatically via RAII drop guards.
- SimpleRust never automatically injects `unsafe` blocks, silent `.clone()`, or hidden runtime wrappers when lowering user code.

## 3. Reporting Issues

Security issues or compiler panics on malformed input should be filed with a minimal `.sr` reproducer and added to `tests/regression/` or `tests/fuzz/`.
