# SimpleRust Developer Tooling

Implemented Phase 6 tools:
- `simplerust format [--check] <file.sr>` (`crates/simplerust-format`) — Canonical 4-space formatter with parse verification
- `simplerust lsp` (`crates/simplerust-cli/src/lsp.rs`) — Language Server Protocol over stdio (`initialize`, `didOpen`/`didChange`/`didSave`/`didClose` diagnostics, `formatting`, `shutdown`)
- `simplerust benchmark <file.sr> <ref.rs> [--runs N]` — Release compile-time & runtime parity benchmarking against `rustc -O`
- `tooling/vscode-simplerust/` — VS Code extension with TextMate grammar and `.sr` indentation configuration
- `tooling/jetbrains-simplerust/` — JetBrains TextMate bundle (`simplerust.tmbundle`) and LSP4IJ setup guide for RustRover, CLion, IntelliJ IDEA, and PyCharm
