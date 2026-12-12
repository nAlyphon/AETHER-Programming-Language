# Standard library reference

Signatures list the available types. Real is interchangeable with Float in source.

| Function | Signature or overloads | Domain |
|---|---|---|
| Float | Int → Float | Explicit binary64 conversion |
| exp, sin, cos, abs | Float → Float | Finite result required |
| log | Float → Float | Positive argument |
| sqrt | Float → Float | Nonnegative argument |
| len | Array&lt;T&gt; → Int | Number of elements |
| at | Array&lt;T&gt;, Int → T | Zero-based valid index |
| dot | Array&lt;Float&gt;, Array&lt;Float&gt; → Float | Equal vector lengths |
| Normal | Float, Float → Distribution&lt;Float&gt; | Location, strictly positive standard deviation |
| Uniform | Float, Float → Distribution&lt;Float&gt; | Increasing endpoints with finite width |
| Bernoulli | Float → Distribution&lt;Float&gt; | Success probability in [0, 1] |
| Exponential | Float → Distribution&lt;Float&gt; | Positive rate |
| expectation, variance | Distribution&lt;Float&gt; or Sample&lt;Float&gt; → Float | Finite moment required |
| stderr | Sample&lt;Float&gt; → Float | Estimated standard error of the mean |
| cdf, density | Distribution&lt;Float&gt;, Float → Float | CDF includes atoms at the given value; density returns probability mass for Bernoulli |
| assert | Bool → Unit | False traps |
| print | any supported value → Unit | Entry code only; buffered until successful execution |

The Normal CDF uses a numerical approximation. A program can explicitly express an upper tail as one minus the CDF, subject to finite precision and loss of accuracy in extreme tails. Monte Carlo summaries contain the number of draws, the mean, and Bessel-corrected variance. Box–Muller uses two uniforms for each normal draw. References to previously drawn values never consume random numbers.

Use grad(f, x) with a deterministic unary Float function f. Differentiation evaluates the executed control-flow path. At a nondifferentiable point the implementation may return the selected branch derivative, or diagnose an unsupported tangent (for example active abs at zero). Higher derivatives and active probability parameters are unsupported. Float-to-Int conversion is intentionally unavailable.

Native scalar execution supports numerical and Boolean primitives, Unit, scalar functions and control flow, scalar printing, and assertions. Native mode has a fixed 100 million instruction budget. It rejects array, string, differentiation, distribution and inference instructions. The reference VM is the authoritative backend for the full initial language.

## Mathematical library (0.2)

`Vector` aliases `Array<Float>`; `Matrix` aliases `Array<Vector>`. Vectors contain 1–4096 items for the new operations; matrices are rectangular and have 1–256 rows and columns. Shapes are validated at runtime, not encoded in the type. The new library treats active derivatives as unsupported; the original `dot` still propagates dual numbers.

| Operation | Signature | Algorithm / restriction |
|---|---|---|
| vec_add, scale | (Vector, Vector) → Vector; (Float, Vector) → Vector | Element-wise sum and scalar multiplication |
| norm | Vector → Float | Euclidean norm |
| transpose | Matrix → Matrix | Rectangular transpose |
| matmul | (Matrix, Matrix) → Matrix | Compatible inner dimensions |
| matvec | (Matrix, Vector) → Vector | Compatible dimensions |
| solve | (Matrix, Vector) → Vector | Gaussian elimination with partial pivoting, square nonsingular system |
| sym_simplify | (String, String) → String | Normalize univariate polynomial |
| sym_diff | (String, String) → String | Polynomial derivative |
| sym_eval | (String, String, Float) → Float | Horner evaluation |
| rk4 | (fn(Float, Float) → Float, Float, Float, Float, Int) → Float | Fixed-step classical fourth-order Runge–Kutta: f, t0, y0, t1, steps |
| minimize | (fn(Float) → Float, Float, Float, Int) → Float | Golden-section search on an increasing finite interval, unimodal objective |
| par_map | (fn(Float) → Float, Vector, Int) → Vector | Pure ordered mapping with up to 16 workers; entry code only |

Symbolic strings support one named variable, binary64 coefficients, addition, subtraction, multiplication, constant division and integer powers from 0 to 32. Polynomial degree is limited to 32. This is not a general computer algebra system or exact rational arithmetic. `rk4` permits 1–100,000 steps and returns the final scalar state; it is not adaptive and does not solve systems or stiff equations. `minimize` permits 1–10,000 iterations and returns an approximate minimizer; it does not establish global optimality outside the unimodal case. Matrix solve rejects exact zero pivots; conditioning can affect numerical accuracy. Parallel functions cannot print or draw randomness; results have input order, an equal per-element share of remaining fuel, and no worker instruction trace. Mathematical work consumes execution fuel. The new operations execute in the reference VM, not the native scalar backend.
