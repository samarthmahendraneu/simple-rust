# ADR-004: Trait Definitions, Associated Types, and `dynamic Trait` Objects

- **Status:** Accepted
- **Date:** 2026-12-08
- **Owner:** Principal Language Architect (Agent 1) + Ownership Specialist (Agent 5)

## Decision

1. **Trait Definitions:** `public? trait Name[Generics]:` opens an indented trait block containing:
   - Associated type declarations: `type Item` (or `type Item: Bound1 + Bound2`).
   - Required method signatures (no `:` or body): `function next(borrow mutable self) -> Option[Self.Item]`.
   - Default method implementations (with `:` and indented body): `function greet(borrow self): ...`.
2. **Trait Implementations with Associated Types:** `implement Trait for Type:` allows `type Item = ConcreteType` lines alongside method definitions.
3. **Dynamic Dispatch:** `dynamic Trait` in type position lowers 1:1 to Rust `dyn Trait` (e.g., `borrow dynamic Printable` -> `&dyn Printable`, `Box[dynamic Printable]` -> `Box<dyn Printable>`), preserving explicit Rust fat-pointer dispatch without hidden boxing.
