# Fuzz & Adversarial Input Suite

## In-Workspace Continuous Suite (`crates/simplerust-cli/tests/adversarial.rs`)
Runs in every CI invocation via `bash scripts/verify.sh`:
- Deep parenthesis nesting (500 levels) & deep indentation (200 levels)
- NUL bytes, invalid escapes, and 50,000 chained unary operators
- **10,000** deterministic PRNG-generated & grammar-mutated inputs exercised across:
  - `simplerust-lexer`
  - `simplerust-parser`
  - `simplerust-codegen`
  - `simplerust-format`
  - `simplerust-reverse`
  - `simplerust-cli` LSP JSON-RPC stdio framing
- Security boundary assertions (TOML/package-name injection rejection, workspace `members` `..` traversal rejection, symlink-cycle skipping in `eject`, LSP header/frame caps, `#![forbid(unsafe_code)]` audit)

## External LibFuzzer (`cargo-fuzz`) Harnesses
Standalone `libfuzzer-sys` harnesses live alongside this README:
- `fuzz_lexer.rs`
- `fuzz_parser.rs`
- `fuzz_codegen.rs`
- `fuzz_reverse.rs`
- `fuzz_lsp.rs`
