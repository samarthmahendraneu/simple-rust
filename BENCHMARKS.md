# SimpleRust Performance & Compile-Time Benchmarks

**Toolchain:** `rustc 1.91.1 (ed61e7d7e 2025-11-07)` on macOS (Apple Silicon / Darwin)
**Build flags:** `simplerust build --release` (using `target/release/simplerust`) vs `rustc -O --edition=2021`
**Benchmark:** Recursive `fib(35)` (`benchmarks/fib.sr` vs `benchmarks/fib.rs`, output `9227465`)

## Measured Results (2026-12-08)

| Metric | SimpleRust (`fib.sr`) | Reference Rust (`fib.rs`) | Delta |
|---|---:|---:|---:|
| Release compile time | 92.84 ms | 90.13 ms | +2.71 ms (+3.0%) |
| Runtime median (5 runs) | 29.46 ms | 29.69 ms | -0.23 ms (parity) |
| Runtime mean (5 runs) | 59.28 ms | 58.82 ms | +0.46 ms (parity) |
| Binary size | 441,792 bytes | 441,744 bytes | +48 bytes |

Raw 5-run timings (ms):
- SimpleRust binary: `[177.02, 31.65, 29.29, 29.46, 28.99]`
- Reference Rust binary: `[177.03, 29.69, 29.99, 28.87, 28.54]`

*(Note: Run 1 on both freshly linked binaries reflects macOS first-launch binary verification overhead (~177 ms); runs 2–5 measure steady-state execution at ~29 ms.)*

## Methodology & Findings

- SimpleRust lowers directly to standard Rust without runtime wrappers, GC, or silent clones/allocations, so LLVM (`rustc -O`) generates equivalent native code with zero measurable runtime overhead.
- Frontend transpilation (`lex` -> `parse` -> `codegen`) adds ~2.7 ms on this benchmark.
