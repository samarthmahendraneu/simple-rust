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
| `simplerust build <file.sr> [-o <out>] [--release]` | Compile native executable |
| `simplerust check <file.sr>` | Type-check & borrow-check with `.sr` line remapping |
| `simplerust test <file.sr>` | Compile & run `@test` functions via `rustc --test` |
| `simplerust transpile <file.sr> [-o <out.rs>] [--emit-sourcemap <map.json>]` | Emit lowered Rust source & optional JSON sourcemap |
| `simplerust cargo-build [dir] [--release] [--online]` | Build Cargo package or mixed `.sr`/`.rs` workspace |
| `simplerust new <project_name>` | Scaffold a new `.sr` project |
| `simplerust format [--check] <file.sr>` | Format `.sr` source canonically |
| `simplerust convert <file.rs> [-o <out.sr>]` | Convert a Rust file to SimpleRust |
| `simplerust migrate <src_dir> -o <dst_dir>` | Recursively convert `.rs` directories to `.sr` |
| `simplerust review <file.rs> [<new.rs>] \| --git [<rev>]` | Render `.rs` file, diff pair, or Git commit in readable SimpleRust |
| `simplerust eject <src_dir> -o <dst_dir> [--no-fmt] [--no-sourcemap]` | Export standalone Rust package or workspace (zero lock-in) |
| `simplerust symbolize <sourcemap.json> [<log_file>]` | Remap Rust backtraces/panics to `.sr:<line>:<col>` |
| `simplerust roundtrip-check <file.rs>` | Verify `rs -> sr -> rs` compilation via `rustc` |
| `simplerust benchmark <file.sr> <ref.rs> [--runs N]` | Compare release compile time & runtime vs `rustc -O` |
| `simplerust lsp` | Run JSON-RPC 2.0 Language Server (`hover`, `definition`, `documentSymbol`, `completion`, formatting) |

---

## Compatibility & Benchmarks

- **Rust Feature Compatibility ([COMPATIBILITY.md](COMPATIBILITY.md)):** **15/19** Supported (78.9%), **4/19** Partial (21.1%), **0/19** Not Started (0.0%) across the 19 tracked Rust areas (**19/19** with verified working support). Remaining boundaries (`--online` crates.io external CI verification and native DWARF debuginfo) are explicitly tracked in [ADR-008](docs/decisions/ADR-008-tier0-syntax-macros-and-escape-blocks.md).
- **Performance ([BENCHMARKS.md](BENCHMARKS.md)):** On recursive `fib(35)` (`-O` / `--release`), SimpleRust median runtime is **26.92 ms** vs **26.60 ms** for `rustc -O` (runtime parity, zero overhead).

---

## Project Documentation

- [LANGUAGE_SPEC.md](LANGUAGE_SPEC.md) — Language specification & exact lowering rules
- [GRAMMAR.md](GRAMMAR.md) — EBNF grammar
- [ARCHITECTURE.md](ARCHITECTURE.md) — Compiler pipeline & security invariants
- [ROADMAP.md](ROADMAP.md) — Phases 1–10 exit criteria, enterprise milestones & completion status
- [docs/ENTERPRISE_ADOPTION.md](docs/ENTERPRISE_ADOPTION.md) — Company adoption strategy, two-bottleneck solution (`review` + `eject`) & 3-stage rollout
- [PROJECT_STATE.md](PROJECT_STATE.md) — Current test counts, metrics & next actions
- [SECURITY.md](SECURITY.md) — Compiler security & threat model
- [CHANGELOG.md](CHANGELOG.md) — Release history
- [docs/tutorials/getting-started.md](docs/tutorials/getting-started.md) — Quickstart tutorial
- [docs/factory-reports/](docs/factory-reports/) — Autonomous Software Factory reports
