# AETHER 0.1.0 validation report

The run used Rust 1.100.1, LLVM 23.1.5, Python 3.12.10, Windows x64, an AMD Ryzen 7 7735HS and one execution thread. The standalone Rust and AETHER native executables used rustc optimization level 3. The VM executable was built with Cargo's Release profile. See [validation.json](validation.json) for exact versions and seven samples per workload.

| Workload | Median |
|---|---:|
| VM, checked integer loop with 80,000 iterations | 12.377 ms |
| VM, same loop without the local optimizer | 13.662 ms |
| Native scalar lowering, same loop | 43.0 µs |
| Handwritten Rust with checked arithmetic, same loop | 42.2 µs |
| Python integer reference, same loop | 10.722 ms |
| VM, 100,000 independent Monte Carlo payoff evaluations | 92.766 ms |

The integer workload produced 170,663,467,080,000 in each mode. Native and Rust timings are measured inside the executable, excluding process startup. AETHER native compilation took about 334 ms including subprocess startup and linking. The VM timings exclude parsing, checking, IR verification and process startup. The handwritten references omit AETHER fuel accounting. Python integers are arbitrary precision, and this workload stays within signed 64-bit bounds. These results are local measurements of specific implementations and workloads.

The European call estimate was 10.84275 against the Black–Scholes value 10.87056. The Monte Carlo standard error was 0.05566, giving a standardized difference of about −0.50. This is a fixed-seed demonstration and an analytical cross-check. The derivative of x³ + sin(x) at x=2 agrees with the analytical value within 1e−12 and a central difference within 1e−7.

Z3 proved the checked-in successor specification, found a negative argument refuting a nonnegative identity function, and reported the branching absolute-value contract as outside the supported fragment. Runtime checking remains active for all three examples. Formal guarantees are limited to the implemented translation and the trusted solver.

Native outputs match the VM on the benchmark, factorial, order fill, entropy, reservation-price and contract examples. Both paths trap on integer overflow and discard buffered output from the failed run. All examples yield identical output under optimized and unoptimized VM execution. Tests also cover lexical diagnostics, invalid IR, scoping, effect restrictions, checked arithmetic, seeded reproducibility and sample reuse.
