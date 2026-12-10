# SimpleRust VS Code Extension

Provides `.sr` language registration, auto-indentation rules, TextMate syntax highlighting, and pairs with `simplerust lsp` (`documentSymbol`, `hover`, `definition`, `completion`, `signatureHelp`, `references`, `rename`, `codeAction`, formatting, and `didSave` `rustc` diagnostics).

## Source-Mapped Debugging (LLDB / CodeLLDB)

Build with DWARF debuginfo and a `v2` JSON sourcemap:

```bash
simplerust build app.sr -o target/app --debug-map target/app.sourcemap.json
simplerust bp target/app.sourcemap.json app.sr:12
lldb -o "command script import tooling/debug/simplerust_lldb.py" target/app
```
