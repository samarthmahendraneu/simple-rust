# SimpleRust

**Rust's power. Python's readability.**

[![CI](https://github.com/samarthmahendraneu/simple-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/samarthmahendraneu/simple-rust/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](Cargo.toml)

**Website & Docs:** https://samarthmahendraneu.github.io/simple-rust/

SimpleRust (`.sr`) is an indentation-based, readable frontend for Rust that lowers cleanly to semantic-preserving Rust source code and delegates borrow checking, lifetime validation, trait resolution, LLVM optimization, and native code generation to `rustc` and Cargo.

---

## Side-by-Side Comparison

| SimpleRust (`.sr`) | Lowered Rust (`.rs`) |
|---|---|
| ```python
import std.collections: HashMap

function update(msg: borrow mutable String):
    msg.push_str("!")

public function main():
    let mutable users = HashMap[borrow str, Int32]()
    users.insert("Alice", 25)
    let mutable s = String.from("hi")
    update(borrow mutable s)
    print("{} {}", s, users.len())
``` | ```rust
use std::collections::HashMap;

fn update(msg: &mut String) {
    msg.push_str("!");
}

pub fn main() {
    let mut users = HashMap::<&str, i32>::new();
    users.insert("Alice", 25);
    let mut s = String::from("hi");
    update(&mut s);
    println!("{} {}", s, users.len());
}
``` |

---

## Architecture & Workspace

```text
SimpleRust (.sr) ─▶ [Lexer & Indent] ─▶ [Parser] ─▶ [AST] ─▶ [Lowering] ─▶ Rust (.rs) ─▶ [rustc / Cargo] ─▶ Native Binary
```

All 8 workspace crates enforce `#![forbid(unsafe_code)]` and depend exclusively on Rust `std` (zero third-party crates):

- [`simplerust-diagnostics`](crates/simplerust-diagnostics) — `Span`, `LineCol`, `SourceFile`, rustc-style diagnostics
- [`simplerust-ast`](crates/simplerust-ast) — Spanned AST for modules, traits, closures, attributes, generics, and control flow
- [`simplerust-lexer`](crates/simplerust-lexer) — Spaces-only Python indentation (`INDENT`/`DEDENT`), `@attr`, `##` doc comments
- [`simplerust-parser`](crates/simplerust-parser) — Recursive-descent + Pratt parser (`MAX_DEPTH = 64`)
- [`simplerust-codegen`](crates/simplerust-codegen) — Semantic-preserving Rust lowering & `SourceMap`
- [`simplerust-reverse`](crates/simplerust-reverse) — Rust → SimpleRust converter & directory migration tool
- [`simplerust-format`](crates/simplerust-format) — Canonical 4-space formatter with parse verification
- [`simplerust-cli`](crates/simplerust-cli) — CLI driver, `rustc` error remapping, Cargo bridge, benchmark runner, and stdio LSP

Editor support lives in [`tooling/vscode-simplerust/`](tooling/vscode-simplerust/) (VS Code) and [`tooling/jetbrains-simplerust/`](tooling/jetbrains-simplerust/) (JetBrains RustRover, CLion, IntelliJ IDEA, PyCharm).

---

## Quick Start & CLI Commands

Requires `rustc` and `cargo` (verified on `rustc 1.91.1`).

```bash
# Run full verification suite (fmt, clippy -D warnings, all unit & integration tests)
bash scripts/verify.sh
```

| Command | Purpose |
|---|---|
| `simplerust run <file.sr> [--release] [-- <args>...]` | Transpile, compile via `rustc`, and run |
| `simplerust build <file.sr> [-o <out>] [--release] [--debug-map <map.json>]` | Compile native executable (`-g` DWARF + optional SourceMap v2) |
| `simplerust check <file.sr>` | Type-check & borrow-check with `.sr` line/column remapping |
| `simplerust test <file.sr>` | Compile & run `@test` functions via `rustc --test` |
| `simplerust transpile <file.sr> [-o <out.rs>] [--emit-sourcemap <map.json>]` | Emit lowered Rust source & optional SourceMap v2 JSON |
| `simplerust cargo-build [dir] [--release] [--online] [-- <cargo args>]` | Build Cargo package or mixed `.sr`/`.rs` workspace |
| `simplerust new <project_name>` | Scaffold a new `.sr` project |
| `simplerust format [--check] <file.sr>` | Format `.sr` source canonically |
| `simplerust convert <file.rs> [-o <out.sr>]` | Convert a Rust file to SimpleRust |
| `simplerust migrate <src_dir> -o <dst_dir>` | Recursively convert `.rs` directories to `.sr` |
| `simplerust review <file.rs> [<new.rs>] \| --git [<rev>] [--format diff\|markdown\|sarif]` | Render `.rs` file, diff pair, or Git commit in SimpleRust / SARIF 2.1.0 |
| `simplerust eject <src_dir> -o <dst_dir> [--no-fmt] [--no-sourcemap]` | Export standalone Rust package or workspace (zero lock-in) |
| `simplerust symbolize <sourcemap.json> [<log_file>]` | Remap Rust backtraces/panics to `.sr:<line>:<col>` |
| `simplerust bp <sourcemap.json> <file.sr>:<line>` | Resolve `.sr` line breakpoints to Rust lines for `rustc -g` / LLDB |
| `simplerust roundtrip-check <file.rs>` | Verify `rs -> sr -> rs` compilation via `rustc` |
| `simplerust benchmark <file.sr> <ref.rs> [--runs N]` | Compare release compile time & runtime vs `rustc -O` |
| `simplerust lsp` | Run JSON-RPC 2.0 Language Server (`hover`, `signatureHelp`, `definition`, `references`, `rename`, `codeAction`, `didSave` diagnostics) |

---

## Compatibility & Benchmarks

- **Rust Feature Compatibility ([COMPATIBILITY.md](COMPATIBILITY.md)):** **19/19** Supported (**100.0%**, 0 Partial, 0 Not Started), covering declarative `macro <name>:` blocks (`ADR-009`), procedural macros (`derive`/`attribute`/`function-like`), async/await runtime execution, concurrency, `unsafe:`/`extern "C":`, lifetimes, generics, traits, and mixed Cargo workspaces.
- **Scale & Security Verification ([SECURITY.md](SECURITY.md)):** `25/25 (100.0%)` behavioral round-trip parity across [tests/corpus/](tests/corpus/), `10,000` adversarial mutated inputs per fuzz run with zero panics, and standalone LibFuzzer targets in [tests/fuzz/](tests/fuzz/).
- **Performance ([BENCHMARKS.md](BENCHMARKS.md)):** On recursive `fib(35)` (`-O` / `--release`, `rustc 1.91.1`), SimpleRust produces an identical `441,744`-byte native binary with steady-state runtime parity (**28.44 ms** median / **60.43 ms** mean vs **27.33 ms** / **61.11 ms** for `rustc -O`).

---

## Project Documentation

- [docs/STABILITY.md](docs/STABILITY.md) — `v1.0.0` General Availability stability & backwards-compatibility guarantee
- [LANGUAGE_SPEC.md](LANGUAGE_SPEC.md) — Language specification & exact lowering rules
- [GRAMMAR.md](GRAMMAR.md) — Frozen `1.x` EBNF grammar
- [ARCHITECTURE.md](ARCHITECTURE.md) — Compiler pipeline & security invariants
- [ROADMAP.md](ROADMAP.md) — Phases 1–10 exit criteria, enterprise milestones & `v1.0.0` completion
- [docs/ENTERPRISE_ADOPTION.md](docs/ENTERPRISE_ADOPTION.md) — Company adoption strategy, two-bottleneck solution (`review` + `eject`), CI templates & 3-stage rollout
- [PROJECT_STATE.md](PROJECT_STATE.md) — Current test counts, metrics & verification ledger
- [SECURITY.md](SECURITY.md) — Compiler security & threat model
- [CHANGELOG.md](CHANGELOG.md) — Release history (`v0.1.0` – `v1.0.0`)
- [docs/tutorials/getting-started.md](docs/tutorials/getting-started.md) — Quickstart tutorial
- [docs/factory-reports/](docs/factory-reports/) — Autonomous Software Factory reports
