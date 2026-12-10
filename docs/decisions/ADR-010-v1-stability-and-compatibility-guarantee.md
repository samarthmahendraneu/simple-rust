# ADR-010: SimpleRust v1.0.0 General Availability & Long-Term Stability Guarantee

**Status:** Accepted (`v1.0.0`)  
**Date:** 2026-12-09  
**Owners:** Principal Language Architect, Independent Reviewer, Factory Orchestrator

## Context

Across releases `v0.1.0` through `v0.9.0`, SimpleRust progressed from a core AST/codegen prototype to full **19/19 Supported** Rust feature compatibility (`COMPATIBILITY.md`), bidirectional PR review & workspace ejection, semantic stdio LSP (`hover`, `definition`, `documentSymbol`, `completion`, `signatureHelp`, `references`, `rename`, `codeAction`, `didSave` `rustc` checks), column-accurate `SourceMap v2` & DWARF breakpoint tooling (`build --debug-map`, `bp`, LLDB helper), `10,000`-input fuzz verification + LibFuzzer harnesses, and **25/25 (100.0%)** standalone Rust behavioral round-trip parity (`tests/corpus/`).

Enterprise adoption at `1.0.0` requires formal SemVer stability guarantees, multi-OS release automation, and turnkey CI workflow templates.

## Decisions

1. **Freeze `1.x` Grammar, Sourcemap (`v1`/`v2`), and CLI Contracts:** Codified in [docs/STABILITY.md](../STABILITY.md).
2. **Multi-OS CI & Online Ecosystem Matrix (`.github/workflows/ci.yml`):** Verify every push/PR across Ubuntu, macOS, and Windows plus an explicit `online-ecosystem` job running `scripts/verify-online-ecosystem.sh`.
3. **Automated Multi-Platform Release Packaging (`.github/workflows/release.yml` & `scripts/package-release.sh`):** Produce reproducible release archives with `SHA256SUMS.txt` manifests on tagged releases across Linux `x86_64`, macOS `aarch64`/`x86_64`, and Windows `x86_64`.
4. **Enterprise Adoption CI Templates:** Provide drop-in GitHub Actions templates in `docs/ci-templates/github-review-pr.yml` (Stage 1 non-invasive PR review) and `docs/ci-templates/github-eject-gate.yml` (Stage 2/3 continuous zero-lock-in ejection gate).

## Consequences

- Teams can standardize on SimpleRust `1.x` with full Rust feature parity, zero compiler supply-chain risk (`std`-only, `#![forbid(unsafe_code)]`), guaranteed reversibility via `eject`, and zero-overhead native binaries (`rustc -O` parity verified).
