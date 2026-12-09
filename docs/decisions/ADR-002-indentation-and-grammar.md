# ADR-002: Indentation Rules, Comments, and Block Grammar

- **Status:** Accepted
- **Date:** 2026-12-08
- **Owner:** Principal Language Architect (Agent 1)

## Decision

1. **Spaces-only indentation:** Leading tab characters (`\t`) are rejected (`E0001`) to avoid mixed-tab/space ambiguity across editors.
2. **Implicit line continuation:** Newlines and `INDENT`/`DEDENT` tokens are suppressed inside `()`, `[]`, and `{}`.
3. **Comments:** `#` begins a line comment; `##` begins a doc comment lowered to Rust `///`; `###...` is treated as a regular comment.
4. **Pattern matching:** `match expr:` contains indented `case <pattern>:` arms (eliminating `=>` and brace noise).
5. **Explicit empty blocks:** `pass` provides a readable empty statement marker inside blocks, lowering to a comment inside `{}` in Rust.
