# calq scientific: functions, numeric calculus and ODEs

Design, 17 Dec 2026. Status: draft for Alex's approval, after the builder check. Extends the v0.1 design in
`docs/specs/2026-12-15-calq-design.md`, whose answer contract, anti-goals and MCP
surface still apply. It lifts that design's non-goal "no roots, logs or trig; no calculus".

## Intent and why

Alex wants calq to become a full scientific calculator: logarithms, exponents, roots,
trigonometry, constants, and differential equations. Two reasons, in his words:

1. He is about to start studying and will meet differential equations. He wants to check
   his own work.
2. calq should be a finished open-source product, not a toy.

The split of work follows from the first reason. Deriving a formula (a general solution,
an antiderivative) is something the model, or Alex, does. calq does what models are bad
at: many exact digits, numeric solutions, and checking that a proposed formula really is
a solution. It says how accurate each number is.

## Goals

1. **Functions and constants**
   - `sqrt`, `cbrt`, `root(x, n)`, fractional powers through `^` (`2^0.5`, `8^(1/3)`).
   - `exp`, `ln`, `log10`, `log2`, `log(x, base)`.
   - `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2(y, x)`, and `sinh`, `cosh`,
     `tanh`, `asinh`, `acosh`, `atanh`.
   - `floor`, `ceil`, `sign`, `mod(a, b)`.
   - Exact integer combinatorics: `n!` or `factorial(n)`, `binom(n, k)`, `perm(n, k)`.
     These become approximate when the result leaves the exact range (see Number model).
   - Constants `pi` and `e`. `let pi = …` and `let e = …` are an error: these names are
     reserved.
   - Angle units `rad` and `deg` (also `°`), convertible both ways (`1 rad -> deg`).
2. **Numeric calculus.** Every result reports an error estimate:
   - `diff(expr, x, at)`: the derivative at a point. An optional 4th argument gives the
     order, 1 to 4.
   - `integral(expr, x, a, b)`: a definite integral. Infinite bounds use `inf` / `-inf`.
   - `solve(lhs = rhs, x)`: real roots. An optional range is given as `solve(…, x, 1..2)`.
     It returns every root it finds in the range, as a list.
3. **ODEs (initial value problems), numeric**
   - First order: `ode(y' = -2*y, y(0) = 1, y(3))` → y(3) with an error estimate.
   - Higher order: `ode(y'' = -y, y(0) = 0, y'(0) = 1, y(pi))`.
   - Systems: `ode(x' = y, y' = -x, x(0) = 1, y(0) = 0, x(5))`.
   - Table output: ask for the value at evenly spaced points over a range, e.g.
     `y(0..3 by 0.5)`. The result is a list of (point, value) pairs.
4. **Checking a proposed solution:**
   `check(y = C*e^(-2*x), y' = -2*y)`, optionally with initial conditions
   (`…, y(0) = 1`).
   - calq substitutes the formula into the equation at sample points and answers
     true/false.
   - On false, the trace names the worst point and its residual. On true, the trace says
     how many points were checked and over what range.
   - Free constants (`C`, `C1`, `C2`) are tried at several values, and the assumptions say
     which.
   - When initial conditions are given, the constants must satisfy them, so they are
     solved for first. If that is impossible, the answer is false and says why.
5. **Documentation and discovery:**
   - `explain` gets topics `math` (functions, constants, angles, accuracy) and `calculus`
     (diff, integral, solve, ode, check).
   - The cheat sheet gets a few lines.
   - The MCP tool descriptions stay within the existing budget of about 1,000 tokens.
6. **Benchmark:**
   - Add a `science` category of about 15 tasks to `bench/tasks.jsonl`: function values
     to many digits, an integral, a root, two ODE values, and a check of a wrong solution.
     Ground truth comes from closed forms.
   - Run the three conditions (no tools, python, calq) on that category and add the
     numbers to the README, the same way as the existing ones.

## Non-goals

- Symbolic algebra:
  - no general solutions;
  - no antiderivatives;
  - no simplification or symbolic derivatives.
  The model does these, and calq checks the result (goal 4).
- Complex numbers. `sqrt(-1)` and `ln(-1)` are errors with a hint.
- Matrices, linear algebra, statistics, plotting.
- PDEs, boundary value problems, stiff ODE solvers (see the stiffness rule below).
- Arbitrary precision beyond what a 64-bit floating-point number gives.

## Anti-goals

- An approximate number that looks exact. Every approximate result says so.
- A numeric answer whose error estimate is missing, or claims more accuracy than it has.
- Any regression in the exact parts: money, units, dates, finance. `0.1 + 0.2` stays
  exactly `0.3`.
- New MCP tools. Everything goes through `eval`.

## Approaches considered (Alex chose 1 on 17 Dec 2026)

1. **64-bit floating point for everything inexact, about 15 significant digits (chosen).**
   Simple and fast, with no new dependencies, so the musl and Windows builds stay as they
   are. 15 digits is far more than study or engineering needs.
2. `rust_decimal`'s `maths` feature. It keeps decimals, but its precision is uneven across
   ln, exp and trig, and an honest error bound is hard to state. Rejected.
3. An arbitrary-precision crate (30+ digits). Heavier, a bigger binary, more work, and
   accuracy nobody here needs. Rejected.

## Number model (Claude's call, following from approach 1)

A number is either **exact** (today's `Decimal`, 28 significant digits) or
**approximate** (an `f64`).

- Exact stays exact wherever it can. `sqrt(16) = 4` and `sqrt(16 m^2) = 4 m` are exact,
  because the result squared gives back the input exactly. `2^10`, `10!` and
  `binom(50, 25)` are exact.
- Any inexact function result is approximate, and so is anything computed from an
  approximate operand.
- Approximate values keep the full `f64` range (about 1e±308). Exact decimals stop at
  about 7.9e28 and 1e-28, so `exp(100)` and Planck's constant would not fit in them.
- An exact literal outside the decimal range (`1e30`, `6.626e-34`) becomes approximate,
  with an assumption saying so. Today this is an error.
- Money, finance functions and rates need exact numbers.
  - An approximate value in the exact range is converted to a decimal, and the result
    stays marked approximate.
  - Outside that range it is an error.
- Display:
  - Approximate results are shown to 15 significant digits.
  - Scientific notation (`6.62607015e-34`) is used when |x| ≥ 1e15 or < 1e-6.
  - `text` starts with `≈`.
  - An assumption reads "approximate: about 15 significant digits (64-bit floating
    point)".
  - The JSON field set does not change.
- **Error bound (Claude's call after the builder check).** An approximate number is an
  `f64` plus an estimated absolute error, not a bare `f64`.
  - Each operation propagates the error to first order:
    - add/sub: the errors add;
    - mul: |a|·eb + |b|·ea;
    - a function f: |f'(x)|·e + the rounding of f(x).
  - Every result also gets its own rounding error.
  - Display shows only the digits the bound supports, so the blanket "15 digits" claim
    goes away:
    - `sin(pi)` → `≈ 0 (±2e-16)`;
    - `tan(pi/2)` is an error (a pole);
    - `1 - cos(1e-8)` shows its few remaining digits and a warning that digits were lost.
  - This replaces a separate cancellation rule.
  - The bound is a first-order estimate, not a guarantee, and the assumptions say
    "estimated".
  - For `diff`, `integral`, `solve` and `ode`, the method's own error estimate is added in.
- **Exact overflow and underflow become approximate (Claude's call).** When exact
  arithmetic on plain numbers leaves the decimal range (`10^30`, `1e15 * 1e15`, `0.1^30`,
  `30!`), the result continues as approximate, with an assumption saying so.
  - The v0.1 tests that require an error here (`i5_underflow_is_an_error`) are rewritten.
    They guarded against a silent zero, and an approximate result is not silent.
  - With money or finance, overflow stays an error.
- Units:
  - `sqrt` and `root` need unit exponents that divide evenly; otherwise it is an error.
  - `ln`, `exp`, `log*` and the hyperbolic functions need a dimensionless argument.
  - Trig accepts dimensionless numbers or angles.

## Ambiguity rules (additions)

- **Trig on a plain number** reads it as radians, and the assumptions say so.
  `sin(30 deg)` uses degrees. `sin(30)` is radians, plus a warning when the number is a
  whole number from 15 to 360 that is a multiple of 15 ("did you mean 30 deg?").
- **Negative base with a fractional power** (`(-8)^(1/3)`) is an error. The hint points to
  `cbrt(-8)` or `root(-8, 3)`, which give the real odd root.
- **`log(x)` with one argument** is an error that asks for `ln` or `log10`, because school
  and engineering conventions differ.
- **`solve` without a range** searches −1000..1000. The assumptions say so, and add that
  roots outside the range are not found.
- **`ode` independent variable**: the free name in the equations that is neither an
  unknown nor defined.
  - Exactly one such name: that is the variable.
  - None: the system is autonomous, and the name in the initial conditions is used.
  - Two or more: an error that lists them.
- **Units in calculus (Claude's call).** `diff`, `integral`, `solve`, `ode` and `check`
  take plain numbers only. A unit anywhere inside them is an error whose hint says to drop
  the units and convert the result afterwards.
  - Why: study problems are unitless, and each expression is compiled once into a fast
    function that the solvers call up to millions of times.
  - Units in calculus can come later.
- **`check` names (Claude's call).**
  - The unknowns are the names with primes in the equations.
  - The independent variable is `x` or `t`, whichever appears. If both appear, it is an
    error asking to define one of them with `let`.
  - Every other free name is a constant, tried at several values: `C`, `C1`, `A`, `k`.
- **`check` scope.**
  - In: explicit solutions only (`y = …`), first and higher order, and systems
    (`check(x = cos(t), y = -sin(t), x' = y, y' = -x)`).
  - Out: implicit solutions (`x^2 + y^2 = C`). They are an error whose hint says to solve
    for y first.
- **Implicit multiplication** is not added. `2x` is an error that suggests `2*x`.
  - Today `2t` reads as 2 tonnes. Inside calculus that becomes the units error above.
- **Angles**: `rad` and `deg` are dimensionless but tagged, so `θ * r` gives a length.
- **`check` sample range**: −2..2 around 0, or around the initial-condition point when one
  is given.
  - Points where the formula is undefined (division by zero, ln of a negative number) are
    skipped and counted.
  - The answer is false if fewer than 10 valid points remain.

## Numeric methods (Claude's call; the builder may swap in an equivalent)

- **`diff`**: central differences with Richardson extrapolation. Error estimate from the
  last two extrapolation levels.
- **`integral`**: adaptive Gauss–Kronrod (G7–K15). Infinite bounds through a variable
  change. A reported error above 1e-6 relative is a warning, not silence.
- **`solve`**: scan the range for sign changes, then Brent's method on each bracket.
  - Roots of even multiplicity (no sign change, like `x^2 = 0`) can be missed. The
    assumptions say so whenever a range was scanned.
- **`ode`**: adaptive Dormand–Prince RK45, with rtol 1e-10 and atol 1e-12.
  - Error estimate: solve again with tolerances 100× tighter and report the difference.
  - **Blow-up rule:** the step size collapsing below 1e-12 of the interval means the
    solution blows up. It is an error naming the point (e.g. `y' = y^2, y(0) = 1, y(2)`
    blows up near x = 1).
  - **Stiffness rule:** more than 1,000,000 steps is an error saying the problem looks
    stiff, and that calq has no stiff solver.

## Testing

Every function and method is tested against closed forms, for example:

- ln 2, sin(π/6) = 0.5, ∫₀^π sin = 2, ∫₀^∞ e^(−x) = 1;
- the root of x³ = 2 + x;
- y' = −2y, y(0) = 1 → e^(−6);
- y'' = −y → sin(5);
- the Lotka–Volterra conserved quantity.

Tests compare within the error estimate, and also check that the error estimate is honest:
the true error ≤ the reported error. This holds for plain function values as well, through
the error bound.

The existing exact tests must pass unchanged.

## Done means

- Merged to `main`, with CI green.
- Tagged `v0.2.0`, with the four release binaries built by the existing workflow.
- README, `explain` and the benchmark section updated with the new science numbers.
- The repo stays private. Making it public and publishing to crates.io remain Alex's
  call.

## Left to the builder

- The exact grammar for primes (`y'`, `y''`), equations inside calls, `inf`, `by`
  ranges, and `n!`.
- Where the number type lives. The likely shape is a `Real` enum in `num.rs` that
  `Quantity` uses.
- Sampling details for `check` (number of points, constant values tried).
- Exact wording of new messages, in the style of the existing ones.
