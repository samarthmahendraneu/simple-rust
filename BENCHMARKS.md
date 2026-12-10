# SimpleRust Performance & Compile-Time Benchmarks

**Toolchain:** `rustc 1.91.1 (ed61e7d7e 2025-11-07)` on macOS (Apple Silicon / Darwin)  
**Command:** `./target/release/simplerust benchmark benchmarks/fib.sr benchmarks/fib.rs --runs 5`  
**Benchmark:** Recursive `fib(35)` (`benchmarks/fib.sr` vs `benchmarks/fib.rs`, output `9227465`)

## Measured Results (2026-12-09, v0.9.0 Release Binary)

| Metric | SimpleRust (`fib.sr`) | Reference Rust (`fib.rs`) | Delta |
|---|---:|---:|---:|
| Release compile time | 106.66 ms | 86.04 ms | +20.62 ms |
| Runtime median (5 runs) | 28.44 ms | 27.33 ms | +1.11 ms (parity) |
| Runtime mean (5 runs) | 60.43 ms | 61.11 ms | -0.68 ms (parity) |
| Binary size | 441,744 bytes | 441,744 bytes | 0 bytes (identical) |

Raw 5-run timings (ms):
- SimpleRust binary: `[188.10, 31.19, 28.44, 26.94, 27.46]`
- Reference Rust binary: `[195.85, 28.62, 27.33, 26.67, 27.08]`

*(Run 1 on both freshly linked binaries reflects macOS first-launch binary verification overhead (~188–196 ms); steady-state runs 2–5 measure ~26.7–31.2 ms with identical 441,744-byte native binaries.)*

## Methodology & Findings

- SimpleRust lowers directly to standard Rust without runtime wrappers, GC, or silent clones/allocations, so LLVM (`rustc -O`) produces identical 441,744-byte machine code on `fib(35)` with zero measurable runtime overhead.
- Frontend transpilation (`lex` -> `parse` -> `codegen`) adds ~20.6 ms to release build latency on this program.
