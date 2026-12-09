# Fuzz & Adversarial Input Suite

`crates/simplerust-cli/tests/adversarial.rs` exercises:
- Deep parenthesis nesting (500 levels)
- Deep indentation nesting (200 levels)
- NUL bytes and invalid escape sequences
- 1,000 deterministic PRNG-generated malformed inputs

Invariant: the lexer, parser, and code generator must never panic or overflow the stack.
