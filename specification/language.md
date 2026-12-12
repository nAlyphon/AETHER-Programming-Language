# AETHER 0.2 language specification

A program is a UTF-8 source file. Identifiers are case-sensitive ASCII letters or underscores followed by ASCII letters, underscores or digits. Decimal digits may be separated by underscores. Float literals contain a decimal point or exponent. Strings support double quotes and the escapes for newline, tab, backslash and quote. Whitespace and line comments beginning with two slashes are insignificant. Spans are zero-based byte intervals. The CLI reports one diagnostic per failed compilation.

```ebnf
program    = { import } { function | statement } ;
import     = "import" string ";" ;
function   = ("fn" | "model") id "(" [ id ":" type { "," id ":" type } ] ")"
             "->" type { ("requires" | "ensures") expression } block ;
type       = "Int" | "Float" | "Real" | "Bool" | "String" | "Unit" | "Vector" | "Matrix"
             | "Array" "<" type ">" | "Distribution" "<" ("Float" | "Real") ">"
             | "Sample" "<" ("Float" | "Real") ">" ;
block      = "{" { statement } "}" ;
statement  = ("let" | "var") id [ ":" type ] ("=" | "~") expression ";"
             | id "=" expression ";"
             | "if" expression block [ "else" block ]
             | "while" expression block
             | "return" [ expression ] ";"
             | expression ";" ;
atom       = literal | id | call | "[" expression { "," expression } "]"
             | "(" expression ")"
             | "infer" call "using" "MonteCarlo" "{" "samples" ":" expression "," "seed" ":" expression "}" ;
call       = id "(" [ expression { "," expression } ] ")" ;
```

In descending precedence, calls and parenthesized atoms bind first, then exponentiation, prefix minus and not, multiplication and division, addition and subtraction, comparisons, equality, logical AND, and logical OR. Exponentiation is right-associative. Other binary operators associate left. Logical operators short-circuit. Other operands and call arguments evaluate left to right. Comparisons consume equal numeric types and equality consumes equal scalar types.

Functions are globally named, signatures are collected before bodies, and mutual recursion is allowed. Top-level statements are entry code, executed in source order. Functions cannot capture top-level locals. Names resolve to the innermost lexical block. Same-block duplicate declarations are rejected. Only variables declared with var may be assigned. Scalar arguments are passed by value. Heap-backed arrays and strings are immutable values. There are no user pointers or observable allocation identities. Distribution values describe laws and consume no random draws until sampling.

Int is a signed 64-bit value with checked arithmetic. Division truncates toward zero. Float is IEEE binary64 with finite inputs and results. Operations producing infinity or NaN trap; zero division traps, including signed zero. Real is a spelling alias for Float, separate from ideal mathematical reals. There are no implicit numerical conversions. Float(x) explicitly rounds an Int to binary64. Integer exponentiation needs a nonnegative Int exponent. Float exponentiation supports finite real results. Array element types must agree and empty literals are unsupported. No statement-level coercions are performed.

The checker distinguishes deterministic functions, random models, and the entry point. Sampling is permitted in model bodies, and model calls are permitted within models or as infer targets. The entry point can run isolated seeded inference and print. Runtime contracts evaluate deterministically in declaration order. Preconditions can read parameters; postconditions can read parameters and result. An assertion or arithmetic trap terminates execution. The VM bounds fuel, recursion, and samples per inference. Tail-call optimization, modules, standalone blocks, general generics, structures, pattern matching, matrices, and arbitrary precision are outside this version.

Monte Carlo evaluates choice-independent arguments once, then runs the model repeatedly using an isolated PRNG stream. Each sampling statement advances that stream. Reading the same bound value does not draw again. Inference returns an empirical summary with unbiased sample variance and standard error. Program output is deterministic for fixed seeds and the same binary/platform. Floating-point transcendental results may vary across platforms.

## File modules and packages

`import "relative/path.ae";` is a leading CLI project directive. Imported files may declare functions and models, not entry statements; functions share the same global namespace and duplicates are rejected. Repeated imports load a file once. Cycles, paths escaping the project root, and excessive import depth or count are rejected. The project root is the nearest ancestor containing `Aether.toml` or the entry file's directory. `import "pkg:name";` refers to an installed single-file module at `.aether/packages/name.ae`. The CLI provides `pkg init`, `pkg add NAME FILE`, `pkg list` and `pkg remove NAME`. Package files may refer to other installed packages, but there is no remote registry, semver resolver, or namespace/alias syntax. The in-memory compiler API accepts the resolved source text; call `project::load` for file-based compilation.

`Vector` and `Matrix` are Float array aliases, and runtime library checks enforce rectangularity/dimensions. See the standard library reference for math and parallel computation.
