# SimpleRust Enterprise Adoption Strategy

Companies do not adopt a new systems language syntax simply because it looks cleaner — they adopt it when **adoption risk approaches zero**, **engineering velocity increases measurably**, and **reversibility is guaranteed**.

## Why Companies Hesitate (and How SimpleRust Solves Both)

Two structural bottlenecks govern enterprise adoption of any alternative frontend to Rust:

1. **Bottleneck 1 (`Rust → SimpleRust`): Review & Onboarding Friction**
   - Teams already have large Rust repositories, third-party crates, and reviewers who may be stronger in Python/Go/TypeScript than terse Rust punctuation (`&mut`, `'a`, `dyn`, `impl`, `::`, `::<T>`).
   - **Solution:** `simplerust review` (`simplerust review <old.rs> <new.rs>` or `<file.rs>`) creates a **zero-migration wedge**. Teams keep `.rs` as their source of truth while PR reviewers, security auditors, and cross-functional engineers read clean SimpleRust views and diffs.

2. **Bottleneck 2 (`SimpleRust → Rust`): Production Lock-In & Rust Parity**
   - CTOs reject any tool whose failure could strand production services on a bespoke toolchain.
   - **Solution:** `simplerust eject <src_dir> -o <dst_dir>` exports any `.sr` project into a **standalone, `rustfmt`-formatted Cargo crate** with zero SimpleRust runtime, zero SimpleRust crate dependency, and full preservation of `[dependencies]`, `[dev-dependencies]`, and `[features]`. CI can run `simplerust eject` continuously to prove reversibility on every commit.

---

## Six Pillars of Enterprise Adoption

| Pillar | What Enterprise Teams Require | How SimpleRust Delivers |
|---|---|---|
| **1. Zero Lock-In (One-Command Ejection)** | Guaranteed exit ramp back to upstream Rust/Cargo without rewrites | `simplerust eject` outputs idiomatic, compilable Rust + standard `Cargo.toml` |
| **2. Non-Invasive PR Review Wedge** | Value on day one without rewriting existing `.rs` repos | `simplerust review` converts files or `git diff` pairs into readable `.sr` hunks |
| **3. Bidirectional Fidelity** | Comments, docstrings, attributes, and formatting survive `Rust ↔ SimpleRust` | Spanned AST/trivia preservation & continuous round-trip CI verification |
| **4. 100% Cargo & Macro Ecosystem Parity** | Real crates (`tokio`, `serde`, `axum`, `sqlx`) and procedural macros must work out of the box | Native Cargo bridge, workspace pass-through, `rust {}` escape blocks for unsupported edge macros |
| **5. IDE, LSP & Debugger Parity** | Zero false warnings in JetBrains/VS Code, go-to-definition, hover, source-mapped breakpoints | TextMate bundles (`vscode-simplerust`, `jetbrains-simplerust`), stdio LSP, source-mapped `rustc` errors |
| **6. Supply-Chain & Zero-Overhead Trust** | Zero runtime cost, no silent clones/heap allocations, minimal compiler attack surface | Zero external crates in the compiler (`std`-only), `#![forbid(unsafe_code)]`, verified `rustc -O` parity |

---

## 3-Stage Enterprise Rollout Playbook

### Stage 1 — Read-Only Review Mode (Week 1, Zero Risk)
- **Repo state:** 100% `.rs` (unchanged build, unchanged binary output).
- **Workflow:** Run `simplerust review <old.rs> <new.rs>` locally or in PR automation so reviewers inspect ownership, lifetimes, and control flow in Pythonic `.sr` syntax.
- **Exit criterion:** Faster PR comprehension and review turnaround with zero build impact.

### Stage 2 — Hybrid Leaf Modules & Services (Month 1–2)
- **Repo state:** New leaf services, CLI tools, or isolated modules authored in `.sr` alongside existing `.rs` workspaces via `simplerust cargo-build`.
- **Safety net:** CI runs `simplerust eject <src> -o target/ejected && cargo check --manifest-path target/ejected/Cargo.toml` on every pull request to verify standalone Rust output compiles cleanly.
- **IDE ergonomics:** Install `tooling/jetbrains-simplerust/simplerust.tmbundle` + LSP4IJ (`simplerust lsp`) or `tooling/vscode-simplerust/`.

### Stage 3 — Workspace-Wide Bilingual Engineering (Quarter 2+)
- **Repo state:** Full Cargo workspaces mixing `.sr` and `.rs` crates seamlessly; engineers write and review in whichever representation fits the task, backed by verified source-mapped debugging (`DWARF` / `.sr` line maps) and 99%+ round-trip fidelity.

---

## Measurable KPIs for Enterprise Readiness

- **Reversibility Guarantee:** `100%` of `.sr` workspace commits compile as ejected standalone Rust crates under `cargo test`.
- **Rust Corpus Fidelity:** `>= 98%` automated conversion + check pass rate across top downloaded `crates.io` libraries without manual edits.
- **Zero-Overhead Parity:** `0%` unexpected heap allocations/clones and `< 1%` runtime variance vs upstream `rustc -O`.
- **Developer Onboarding Time:** Measurable reduction in review errors and time-to-first-PR for Python/Go/TypeScript engineers joining Rust teams.
