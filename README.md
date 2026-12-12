# AETHER

AETHER is an independent statically typed mathematical and probabilistic language. The compiler and reference VM are written in Rust. A restricted native backend lowers verified scalar IR to compiled Rust control flow. AETHER has its own frontend, type checker, effect rules, IR and optimizer. rustc and LLVM provide machine code generation and linking.

Version 0.2 adds linear algebra, symbolic polynomials, numerical ODEs, optimization, file modules, local packages and ordered parallel mapping.

[![Verification](https://github.com/nAlyphon/AETHER-Programming-Language/actions/workflows/ci.yml/badge.svg)](https://github.com/nAlyphon/AETHER-Programming-Language/actions/workflows/ci.yml)

```text
model signal(mu: Float) -> Float {
    let noise ~ Normal(0.0, 1.0);
    return mu + noise;
}

let estimate = infer signal(2.0) using MonteCarlo { samples: 20_000, seed: 42 };
print(expectation(estimate));
```

## Build and run

### Visual Studio Code

AETHER has a [VS Code extension](vscode/README.md) with syntax highlighting, snippets, built-in completion, hover information, live compiler diagnostics, local package commands and execution of `.ae` programs. The extension is listed on the [Visual Studio Marketplace](https://marketplace.visualstudio.com/items?itemName=nalyphon.nalyphon-aether-math). Download the latest VSIX for your platform from [Releases](https://github.com/nAlyphon/AETHER-Programming-Language/releases), then select **Install from VSIX…** in the Extensions panel (also supported by VSCodium). The compiler and reference VM are bundled; Rust is not required to run programs.

### Command line

```sh
cargo test --locked
cargo build --release --locked
target/release/aether run examples/factorial.ae
target/release/aether run examples/monte_carlo.ae
target/release/aether run examples/math_suite.ae
target/release/aether build examples/factorial.ae -o factorial
target/release/aether verify examples/contracts.ae --solver z3
```

Use target/release/aether.exe and an .exe output path on Windows. The VM requires no third-party runtime. Building a native executable requires rustc on PATH and a working system linker. Formal checks require Z3, and a missing solver yields Unknown. The REPL evaluates independent lines, with :quit to exit.

## Compiler stages

```mermaid
flowchart LR
    A[Source] --> B[Tokens and AST]
    B --> C[Types and effects]
    C --> D[Typed control-flow bytecode]
    D --> V[Stack and definite assignment verifier]
    V --> O[Block-local optimizer]
    O --> P[Post-optimization verifier]
    P --> VM[Reference VM]
    P --> N[Scalar Rust lowering]
    N --> LLVM[rustc and LLVM]
    B --> SMT[Restricted SMT obligations]
```

Use lex and ast to inspect the frontend. The emit-ir and disassemble commands dump source-spanned instructions. emit-cfg generates a Graphviz DOT graph. emit-native prints the scalar backend output. run --trace records up to 8,192 executed instructions, and run --fuel caps execution. check verifies types and IR without running the program. bench measures compiled VM execution with a warmup. --no-opt is available for VM differential testing.

## Examples

| Program | Demonstration |
|---|---|
| [factorial](examples/factorial.ae) | Recursion and runtime contracts |
| [monte_carlo](examples/monte_carlo.ae) | Risk-neutral European option estimation with a fixed seed |
| [gradient](examples/gradient.ae) | Forward-mode derivatives and a dot product |
| [contracts](examples/contracts.ae) | Proven, disproven and unsupported Z3 outcomes |
| [entropy](examples/entropy.ae) | Shannon entropy in bits |
| [inventory](examples/inventory.ae) | A market maker's stylized reservation-price adjustment |
| [matching](examples/matching.ae) | Quantity bounds on a single integer-price fill |
| [math suite](examples/math_suite.ae) | Linear systems, symbolic calculus, RK4, minimization and parallel mapping |

## Mathematical and project features (0.2)

```aether
let a: Matrix = [[3.0, 1.0], [1.0, 2.0]];
print(solve(a, [9.0, 8.0])); // [2, 3]
print(sym_diff("x^3 + 2*x", "x")); // 3.0*x^2 + 2.0
```

Use `Vector` and `Matrix` for Float collections, `rk4(f, t0, y0, t1, steps)` for scalar initial-value ODEs, `minimize(f, a, b, iterations)` for bounded unimodal objectives, and `par_map(f, values, workers)` for pure ordered parallel mapping. See the [library reference](specification/library.md) for signatures and numerical limitations.

The CLI supports leading `import "relative/module.ae";` and `import "pkg:name";` declarations. Local packages are installed from single-file libraries, not downloaded from a public registry:

```sh
aether pkg init
aether pkg add helpers examples/math_helpers.ae
aether pkg list
aether pkg remove helpers
```

The project marker is `Aether.toml`; installed modules are copied to `.aether/packages/`. The VS Code extension exposes the same commands in the Command Palette.

These are selected mathematical examples. They do not reproduce the full behavior of the original project engines.

## Scientific validation

Run python research/validate.py target/release/aether --require-solver --out reports/validation.json, adjusting the executable path for Windows. The script compares optimized and unoptimized VM outputs, checks native equivalence for scalar examples and traps, compares Monte Carlo with closed-form Black–Scholes, compares dual numbers with analytic and finite-difference derivatives, and times matched workloads. The [measured JSON](reports/validation.json) contains raw samples, results and environment. The [research notes](reports/RESULTS.md) describe the comparisons.

The [Compiler Lab](https://nalyphon.github.io/AETHER-Programming-Language/) and its [standalone HTML](docs/index.html) display recorded lexer, AST, IR, CFG, VM, native and Z3 outputs. Regenerate the viewer with python research/lab.py target/release/aether docs/index.html --solver z3.

## Scope

See the [language specification](specification/language.md) and [standard library reference](specification/library.md) for grammar, numeric semantics, effects and resource limits. The core supports Int, Float (also spelled Real), Bool, String, Unit, homogeneous arrays, Float distributions and Monte Carlo summaries. The optimizer only performs verified local rewrites. The native backend supports deterministic scalar values and fails early on unsupported operations. Z3 checks a bounded, single-return Int/Bool fragment and reports Proven, Disproven or Unknown. Runtime contracts remain independent of Z3.

The [research paper PDF](paper/aether.pdf) describes the design, semantics and measured validation. Build it from [the LaTeX source](paper/aether.tex) with tectonic paper/aether.tex.

SSA, namespaced/remote versioned packages, shape-typed matrices, arbitrary precision, general symbolic algebra (beyond univariate polynomials), systems and adaptive ODE solvers, high-dimensional optimization, reverse-mode AD, posterior inference, direct LLVM/Cranelift emission, WebAssembly, an LSP and self-hosting are outstanding. The VM uses one thread except for explicit ordered `par_map` calls; the scalar native backend does not yet lower the new advanced math operations. Existing measurements apply to the recorded workloads.

[MIT license](LICENSE).
