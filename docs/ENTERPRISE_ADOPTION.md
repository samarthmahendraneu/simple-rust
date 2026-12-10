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

| Pillar | What Enterprise Teams Require | How SimpleRust `v1.0.0` Delivers |
|---|---|---|
| **1. Zero Lock-In (One-Command Ejection)** | Guaranteed exit ramp back to upstream Rust/Cargo without rewrites | **`v1.0.0`:** `simplerust eject` exports compilable standalone Rust packages and multi-crate `[workspace]` graphs (`.sr` + `.rs` members, `build.sr`/`build.rs`, `tests/*.sr`, external relative `path` rewriting, `.simplerust-sourcemap.json`), ready for continuous gating via [docs/ci-templates/github-eject-gate.yml](ci-templates/github-eject-gate.yml) |
| **2. Non-Invasive PR Review Wedge** | Value on day one without rewriting existing `.rs` repos | **`v1.0.0`:** `simplerust review` converts `.rs` files, diff pairs, and Git commits (`--git [<rev>] --format diff|markdown|sarif`) into readable `.sr` hunks & SARIF 2.1.0 alerts ([docs/ci-templates/github-review-pr.yml](ci-templates/github-review-pr.yml)), plus `roundtrip-check` (`rustc --emit=metadata`, **25/25** corpus behavioral parity) |
| **3. Bidirectional Fidelity** | Comments, docstrings, attributes, and formatting survive `Rust ↔ SimpleRust` | **`v1.0.0`:** Standalone `# SAFETY:` -> `// SAFETY:` comment preservation in `transpile`/`eject`, inline parameter comment hoisting, `/* ... */` block-comment conversion, and multi-line signatures/`where` joining |
| **4. 100% Cargo & Macro Ecosystem Parity** | Real crates (`tokio`, `serde`, `axum`, `sqlx`) and procedural macros must work out of the box | **`v1.0.0`:** Mixed `.sr`/`.rs` Cargo `[workspace]` bridge (`--online` opt-in), native `macro <name>:` declarative macro blocks (`ADR-009`), offline derive/attr/bang procedural macro workspace verification, balanced macro calls, `rust:` raw escape blocks, `@cfg`, concurrency (`std.thread`/`Arc`/`Mutex`/`mpsc`), and async runtime parity (**19/19** Supported) |
| **5. IDE, LSP & Debugger Parity** | Zero false warnings in JetBrains/VS Code, go-to-definition, hover, source-mapped diagnostics | **`v1.0.0`:** TextMate bundles (`vscode-simplerust`, `jetbrains-simplerust`), semantic stdio LSP (`hover`, `signatureHelp`, `definition`, `references`, `rename`, `codeAction`, `documentSymbol`, `completion`, `didSave` `rustc` diagnostics, formatting), column-accurate `SourceMap` v2, `build --debug-map`, `simplerust bp`, `simplerust symbolize`, and [tooling/debug/simplerust_lldb.py](../tooling/debug/simplerust_lldb.py) |
| **6. Supply-Chain & Zero-Overhead Trust** | Zero runtime cost, no silent clones/heap allocations, minimal compiler attack surface | **`v1.0.0`:** Zero external crates in the compiler (`std`-only), `#![forbid(unsafe_code)]`, 10,000-input adversarial fuzzing + LibFuzzer targets, identical `441,744`-byte `fib(35)` binary vs `rustc -O`, and frozen 1.x stability in [docs/STABILITY.md](STABILITY.md) |

---

## 3-Stage Enterprise Rollout Playbook

### Stage 1 — Read-Only Review Mode (Week 1, Zero Risk)
- **Repo state:** 100% `.rs` (unchanged build, unchanged binary output).
- **Workflow:** Enable [docs/ci-templates/github-review-pr.yml](ci-templates/github-review-pr.yml) or run `simplerust review <old.rs> <new.rs>` / `--git` locally so reviewers inspect ownership, lifetimes, and control flow in Pythonic `.sr` syntax.
- **Exit criterion:** Faster PR comprehension and review turnaround with zero build impact.

### Stage 2 — Hybrid Leaf Modules & Services (Month 1–2)
- **Repo state:** New leaf services, CLI tools, or isolated `.sr` packages built via `simplerust cargo-build` alongside existing `.rs` workspace crates.
- **Safety net:** Wire [docs/ci-templates/github-eject-gate.yml](ci-templates/github-eject-gate.yml) in CI to run `simplerust eject` + `cargo check` on every pull request so standalone Rust output stays continuously verified.
- **IDE ergonomics:** Install `tooling/jetbrains-simplerust/simplerust.tmbundle` + LSP4IJ (`simplerust lsp`) or `tooling/vscode-simplerust/`.

### Stage 3 — Workspace-Wide Bilingual Engineering (Quarter 2+)
- **Repo state:** Full Cargo workspaces mixing `.sr` and `.rs` crates seamlessly under the `v1.0.0` [stability guarantee](STABILITY.md); engineers write and review in whichever representation fits the task, backed by verified source-mapped debugging (`build --debug-map`, `simplerust bp`, `symbolize`) and `100%` corpus behavioral parity.

---

## Measurable KPIs for Enterprise Readiness

- **Reversibility Guarantee:** `100%` of `.sr` workspace commits compile as ejected standalone Rust crates under `cargo test`.
- **Rust Corpus Fidelity:** `>= 98%` automated conversion + check pass rate across top downloaded `crates.io` libraries without manual edits.
- **Zero-Overhead Parity:** `0%` unexpected heap allocations/clones and `< 1%` runtime variance vs upstream `rustc -O`.
- **Developer Onboarding Time:** Measurable reduction in review errors and time-to-first-PR for Python/Go/TypeScript engineers joining Rust teams.
