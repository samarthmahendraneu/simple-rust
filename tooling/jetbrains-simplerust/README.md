# SimpleRust for JetBrains IDEs (RustRover, CLion, IntelliJ IDEA, PyCharm, etc.)

This directory provides syntax highlighting, `.sr` file-type recognition, comment toggling, and optional live diagnostics/formatting via `simplerust lsp` for JetBrains IDEs.

## 1. Install `simplerust` CLI

From the repository root:

```bash
cargo install --path crates/simplerust-cli
```

Confirm `simplerust` is on your `PATH`:

```bash
simplerust --version
```

## 2. Register the TextMate Bundle (Syntax Highlighting & `.sr` Association)

1. Open **Settings / Preferences -> Editor -> TextMate Bundles**.
2. Click **+** and select:
   `tooling/jetbrains-simplerust/simplerust.tmbundle`
3. Click **Apply** / **OK**.

This gives `.sr` files full SimpleRust syntax highlighting, char/string/comment rules, and `#` line-comment toggling without false IDE syntax warnings.

## 3. Optional: Live Diagnostics & Formatting via LSP4IJ

To get live SimpleRust parse/lex diagnostics and `Reformat Code` support inside JetBrains:

1. Install the **LSP4IJ** plugin from **Settings -> Plugins -> Marketplace**.
2. Go to **Settings -> Languages & Frameworks -> Language Servers** and click **+**.
3. Configure:
   - **Name**: `SimpleRust`
   - **Command**: `simplerust lsp` (or the full path to `~/.cargo/bin/simplerust lsp`)
   - **Mappings -> File name patterns**: `*.sr` (Language ID: `simplerust`)
4. Click **Apply** / **OK**.

## Generated `.rs` Files in `.simplerust/`

SimpleRust stores intermediate generated Rust crates inside `.simplerust/`. That directory is listed in `.gitignore`, and generated `.rs` files include `#![allow(unused_parens, clippy::needless_return)]` so RustRover/CLion Clippy inspections stay clean if you inspect generated output.

## 4. Source-Mapped Debugging (LLDB)

```bash
simplerust build app.sr -o target/app --debug-map target/app.sourcemap.json
simplerust bp target/app.sourcemap.json app.sr:12
lldb -o "command script import tooling/debug/simplerust_lldb.py" target/app
```

