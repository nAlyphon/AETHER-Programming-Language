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
