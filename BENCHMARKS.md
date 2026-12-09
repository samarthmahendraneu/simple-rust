# SimpleRust Performance & Compile-Time Benchmarks

**Toolchain:** `rustc 1.91.1 (ed61e7d7e 2025-11-07)` on macOS (Apple Silicon / Darwin)
**Command:** `./target/release/simplerust benchmark benchmarks/fib.sr benchmarks/fib.rs --runs 5`
**Benchmark:** Recursive `fib(35)` (`benchmarks/fib.sr` vs `benchmarks/fib.rs`, output `9227465`)

## Measured Results (2026-12-08, v0.2.0)

| Metric | SimpleRust (`fib.sr`) | Reference Rust (`fib.rs`) | Delta |
|---|---:|---:|---:|
| Release compile time | 107.62 ms | 87.72 ms | +19.90 ms |
| Runtime median (5 runs) | 26.92 ms | 26.60 ms | +0.32 ms (parity) |
| Runtime mean (5 runs) | 52.18 ms | 52.99 ms | -0.81 ms (parity) |
| Binary size | 441,808 bytes | 441,760 bytes | +48 bytes |

Raw 5-run timings (ms):
- SimpleRust binary: `[151.56, 29.64, 26.92, 26.49, 26.27]`
- Reference Rust binary: `[158.92, 27.08, 26.22, 26.60, 26.15]`

*(Run 1 on both freshly linked binaries reflects macOS first-launch binary verification overhead (~151–159 ms); runs 2–5 measure steady-state execution at ~26–27 ms.)*

## Methodology & Findings

- SimpleRust lowers directly to standard Rust without runtime wrappers, GC, or silent clones/allocations, so LLVM (`rustc -O`) generates equivalent native code with zero measurable runtime overhead.
- Frontend transpilation (`lex` -> `parse` -> `codegen`) plus temp-file invocation adds ~20 ms to release build latency on this program.
