# calq scientific Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** calq gains approximate numbers with error bounds, scientific functions, numeric
calculus (diff, integral, solve), numeric ODEs and a solution checker. It is released as
v0.2.0.

**Architecture:**
- Exact numbers stay `Value::Num(Quantity)` with `Decimal`, unchanged.
- Approximate numbers are a new `Value::Approx(Approx)`: an `f64` in base units, plus an
  absolute error bound, dims, and a display unit. Arithmetic is promoted to it when an
  operand is approximate, or when exact plain-number arithmetic leaves the decimal range.
- Calculus compiles an `Expr` once into a small f64 code tree (`calculus::Code`) over
  numbered slots, then runs numeric methods on it.

**Tech Stack:** Rust 1.95 / edition 2024 / MSRV 1.85 (no let-chains), `std` f64 math only,
no new crates.

**Spec:** docs/specs/2026-12-17-calq-scientific-design.md

## Global Constraints

- No new dependencies.
- Every approximate result says so: `text` starts with `≈`, and an assumption says
  "approximate (estimated error ±…)".
- The JSON field set does not change.
- Exact paths (money, finance, units, dates) are unchanged. `0.1 + 0.2` stays exactly
  `0.3`. All existing tests pass, except `i5_underflow_is_an_error`, which is rewritten
  (spec, Number model).
- No new MCP tools. Tool descriptions total ≤ about 1,000 tokens.
- Calculus takes plain numbers only. A unit inside it is an error whose hint says to drop
  units.
- Numeric methods report their error estimate. Tests assert true error ≤ reported error.
- Commands:
  - `cargo test`;
  - `/opt/homebrew/bin/cargo-fmt fmt`;
  - `/opt/homebrew/bin/cargo-clippy clippy --all-targets -- -D warnings`.
- Commits end with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Review Focus

1. `sin(30)` (whole number, multiple of 15, in 15–360) → result plus a warning "did you
   mean 30 deg?". `sin(1)` → no warning.
2. `ln(0)`, `ln(-1)`, `sqrt(-4)`, `acos(2)`, `tan(pi/2)`, `0^-1` → errors with hints,
   never NaN or inf in the output.
3. Mixing approx and money: `100 USD * sqrt(2)` works and is marked approximate.
   `ln(5 USD)` is an error.
4. `let pi = 3` and `let e = 2` → error: the names are reserved.
5. An ODE that blows up (`y' = y^2, y(0) = 1, y(2)`) → error naming x ≈ 1. It must not
   hang. The step limit and a wall-clock guard are tested.

---

### Task 1: Approximate numbers

**Files:**
- Create: `src/approx.rs`
- Modify:
  - `src/value.rs`: add `Value::Approx`;
  - `src/eval.rs`: binop promotion, Neg, `plain_number` accepts Approx;
  - `src/render.rs`: render Approx;
  - `src/num.rs` + `src/error.rs`: mark range errors;
  - `src/lex.rs`: out-of-range literal → approx literal;
  - `src/lib.rs`: module.
- Test: `tests/approx.rs`, `tests/regressions.rs` (rewrite i5).

**Interfaces:**
- Produces, in `src/approx.rs`:
  - `pub struct Approx { pub v: f64, pub err: f64, pub dims: Dims, pub display: Option<UnitExpr> }`;
  - `Approx::number(v: f64, err: f64) -> Approx`;
  - `Approx::from_quantity(q: &Quantity) -> Result<Approx>`: exact → approx; err = ulp of
    the value in base units;
  - `pub fn arith(op: BinOp, a: &Approx, b: &Approx) -> Result<Approx>`: dims as in
    `units::arith`; first-order error propagation per the spec;
  - `pub fn apply(v: f64, err_in: f64, deriv: f64, f: f64) -> Result<(f64, f64)>`: the
    output error is |deriv|·err_in + rounding of f. A non-finite f is an error;
  - `pub fn to_decimal(a: &Approx) -> Option<Decimal>`: `None` when out of range;
  - `pub fn fmt(a: &Approx) -> (String, String)`: (value, text) with the digits the bound
    supports, at most 15:
    - |v| ≤ err shows as `0`;
    - scientific notation when |v| ≥ 1e15 or |v| < 1e-6;
    - the text has a leading `≈ `.
- `CalqError` gets `pub out_of_range: bool`, which `num::overflow()` and `num::underflow()`
  set.
- `Evaluator::plain_f64(&self, v: &Value, what: &str) -> Result<(f64, f64)>`: (value,
  err) for Num or Approx without dims.

- [ ] **Step 1: Write failing tests** (`tests/approx.rs`, using `tests/common` helpers):

```rust
// mixed arithmetic is approximate; exact stays exact
assert_eq!(value("0.1 + 0.2"), "0.3");
let a = eval("10^30");           // exact overflow → approx
assert!(a.ok && a.text.starts_with("≈") && a.value == "1e30");
assert!(assumptions("10^30").iter().any(|s| s.contains("approximate")));
assert_eq!(value("1e30 / 1e29"), "10");  // approx display trims to supported digits
assert!(eval("6.626e-34").ok);   // literal out of decimal range → approx
assert_eq!(value("0.1^30"), "1e-30");
assert!(!eval("1e30 USD").ok);   // money stays exact: error
```

  Rewrite `i5_underflow_is_an_error` → `i5_underflow_becomes_approximate`: `0.1^30` and
  `1e-15 * 1e-15` are ok, approximate, and `1e-30`.
- [ ] **Step 2: Run** `cargo test --test approx`. Expected: FAIL, with out-of-range errors.
- [ ] **Step 3: Implement.**
  - In `Evaluator::binop`:
    - an Approx operand → `approx::arith`;
    - (Num, Num) exact `units::arith` that errs with `out_of_range` while both are
      plain-dim (not money) → retry as approx, and add an assumption that the result left
      the exact range;
    - Pow with a non-integer plain exponent → approx `powf`. A negative base with a
      fractional exponent is an error with hint `cbrt(-8) or root(-8, 3)`.
  - Neg flips `v`.
  - A literal out of range: the lexer keeps the f64 parse, and `Expr::Num` gets an
    approx form. Add `Expr::ApproxNum(f64)`.
  - Render: `kind_of` gives Approx "number"/"quantity". Unit display converts through
    `units::factor_of` (as f64).
- [ ] **Step 4: Run** `cargo test`. Expected: all pass.
- [ ] **Step 5: Commit** `feat: approximate numbers with error bounds`.

### Task 2: Functions, constants, angles

**Files:**
- Create: `src/math.rs`
- Modify:
  - `src/functions.rs`: NAMES + dispatch to `math::call`;
  - `src/eval_time.rs`: `builtin_var` `pi`, `e`;
  - `src/eval.rs`: `Stmt::Let` reserved names;
  - `src/units.rs`: `rad`, `deg`, `°` (dimensionless, factor π/180 for deg);
  - `src/lex.rs`: `!` token;
  - `src/parse.rs`: postfix `!`.
- Test: `tests/math.rs`

**Interfaces:**
- `pub const MATH_NAMES: &[&str]`: sqrt cbrt root exp ln log log10 log2 sin cos tan asin
  acos atan atan2 sinh cosh tanh asinh acosh atanh floor ceil sign mod factorial binom
  perm.
- `pub fn call(ev: &mut Evaluator, name: &str, args: &[Expr]) -> Result<Value>`.
- `pub fn f64_fn(name: &str, args: &[f64]) -> Result<f64>` is shared with calculus
  (Task 4). It errors on a domain violation with the same messages.
- `Expr::Fact(Box<Expr>)` for postfix `!`.

- [ ] **Step 1: Write failing tests:**

```rust
assert_eq!(value("sqrt(16)"), "4"); assert_eq!(eval("sqrt(16)").text, "4"); // exact
assert_eq!(value("sqrt(16 m^2)"), "4 m");
assert!(eval("sqrt(2)").text.starts_with("≈ 1.41421356237"));
assert_eq!(value("cbrt(-8)"), "-2"); assert_eq!(value("root(81, 4)"), "3");
assert_eq!(value("ln(e)"), "1"); assert_eq!(value("log10(1000)"), "3");
assert_eq!(value("log(8, 2)"), "3"); assert!(!eval("log(8)").ok);
assert_eq!(value("sin(pi)"), "0");
assert!(eval("sin(pi)").assumptions.iter().any(|s| s.contains("±")));
assert_eq!(value("sin(30 deg)"), "0.5"); assert_eq!(value("1 rad -> deg").split(' ').next().unwrap()[..8], *"57.29577");
assert!(warnings("sin(30)").iter().any(|w| w.contains("30 deg")));
assert!(warnings("sin(1)").is_empty());
assert!(assumptions("sin(1)").iter().any(|s| s.contains("radians")));
for bad in ["ln(0)", "ln(-1)", "sqrt(-4)", "acos(2)", "tan(pi/2)", "ln(5 USD)", "(-8)^(1/3)"] {
    let a = eval(bad); assert!(!a.ok && a.hint.is_some(), "{bad}");
}
assert_eq!(value("5!"), "120"); assert_eq!(value("binom(50, 25)"), "126410606437752");
assert_eq!(value("perm(5, 2)"), "20"); assert_eq!(value("30!"), "2.65252859812191e32");
assert_eq!(value("mod(-7, 3)"), "2"); assert_eq!(value("floor(-2.5)"), "-3");
assert!(!eval("let pi = 3").ok); assert!(!eval("let e = 2").ok);
assert_eq!(value("2^0.5 * 2^0.5"), "2");
```

- [ ] **Step 2: Run** `cargo test --test math`. Expected: FAIL (unknown function 'sqrt').
- [ ] **Step 3: Implement.**
  - **Exact roots:** compute the f64 root, round it to 12 significant digits as a
    `Decimal` r, and accept it as exact if r^n == x exactly. Units: every exponent must
    divide by n.
  - **Trig:** an argument whose display is `deg`/`rad`, or a plain number. For a plain
    number:
    - add the assumption "a plain number is read as radians";
    - add the "did you mean N deg" warning for whole N, 15 ≤ N ≤ 360, N % 15 == 0.
  - **Poles:** for `tan`, when |cos(x)| ≤ the propagated error → error "tan is undefined
    at this angle (a pole)".
  - **Factorial / binom / perm:** exact `Decimal` while in range, then approx via the
    `out_of_range` fallback. Factorial needs a whole number in 0..=170.
- [ ] **Step 4: Run** `cargo test`. Expected: all pass.
- [ ] **Step 5: Commit** `feat: scientific functions, constants and angle units`.

### Task 3: Calculus syntax

**Files:**
- Modify:
  - `src/lex.rs`: primes join the identifier (`y'`, `y''`), keyword `by`;
  - `src/parse.rs`: `=` inside call arguments → `Expr::Equation`; `a..b by s` →
    `Expr::Steps`;
  - `src/ast.rs`.
- Test: `tests/parse.rs`, added to the existing parse tests file if there is one, else
  new.

**Interfaces:**
- `Expr::Equation(Box<Expr>, Box<Expr>)` is valid only as a call argument. Evaluated
  anywhere else, it is an error "an equation only makes sense inside solve, ode or check".
- `Expr::Steps(Box<Expr>, Box<Expr>, Box<Expr>)`.
- Identifiers may end with one or more `'`.
- `2x` / `2t` inside calculus: Task 4 raises the units error. Its hint is
  "write 2*x (no implied multiplication)".

- [ ] **Step 1: Failing tests:** `parse("ode(y'' = -y, y(0) = 0, y'(0) = 1, y(3))")` gives
  `Call("ode", [Equation(Var("y''"), Neg(Var("y"))), Equation(Call("y",[0]),1), Equation(Call("y'",[0]),1), Call("y",[3])])`.
  `parse("y(0..3 by 0.5)")` gives a Steps arg. `eval("1 = 1")` is an error.
- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test`. Expected: all pass, and the old date ranges still work.
- [ ] **Step 5: Commit** `feat: syntax for equations, primes and stepped ranges`.

### Task 4: Compiler + diff, integral, solve

**Files:**
- Create: `src/calculus/mod.rs` (compile), `src/calculus/methods.rs` (numeric methods).
- Modify: `src/functions.rs` (dispatch `diff integral solve`), `src/lib.rs`.
- Test: `tests/calculus.rs`

**Interfaces:**
- `pub enum Code { Const(f64), Slot(usize), Neg(Box<Code>), Bin(BinOp, Box<Code>, Box<Code>), Fn(&'static str, Vec<Code>) }`
- `pub fn compile(ev: &mut Evaluator, e: &Expr, slots: &[&str]) -> Result<Code>`:
  - Var in `slots` → Slot;
  - other Vars come from `ev.vars` or `pi`/`e`, and must be plain;
  - any unit → error.
- `impl Code { pub fn eval(&self, env: &[f64]) -> Result<f64> }`: domain errors come from
  `math::f64_fn`.
- `pub fn free_names(e: &Expr, ev: &Evaluator) -> Vec<String>`: names that are neither
  defined nor functions nor constants.
- `methods::derivative(f, x0, order) -> (f64, f64 /*err*/)`
- `methods::integrate(f, a, b) -> Result<(f64, f64)>`
- `methods::roots(f, lo, hi) -> Vec<(f64, f64)>`
- All return `Value::Approx`, or `Value::List` of Approx for `solve`.

- [ ] **Step 1: Failing tests** (closed forms; `approx_eq(v, truth, reported_err)` asserts
  |v − truth| ≤ max(reported_err, 1e-12·|truth|)):

```rust
check_num("diff(x^3, x, 2)", 12.0);
check_num("diff(sin(x), x, 0, 2)", 0.0);
check_num("integral(sin(x), x, 0, pi)", 2.0);
check_num("integral(e^(-x), x, 0, inf)", 1.0);
check_num("integral(1/(1+x^2), x, -inf, inf)", std::f64::consts::PI);
// solve returns all roots in range
assert_eq!(list_len("solve(x^2 = 2, x)"), 2);
check_num("solve(x^3 = 2 + x, x)", 1.5213797068045676);
assert!(assumptions("solve(x^2 = 2, x)").iter().any(|s| s.contains("-1000..1000")));
check_num("solve(cos(x) = x, x, 0..1)", 0.7390851332151607);
assert!(!eval("integral(5 m, x, 0, 1)").ok);
assert!(eval("integral(2t, t, 0, 1)").hint.unwrap().contains("2*t"));
```

- [ ] **Step 2: Run** `cargo test --test calculus`. Expected: FAIL.
- [ ] **Step 3: Implement the methods.**
  - **derivative:** central differences with Richardson extrapolation (Ridders), order
    1–4 via nested application. The error comes from the extrapolation table.
  - **integrate:** adaptive Gauss–Kronrod G7–K15.
    - Infinite bounds: map with x = t/(1−t²) for (−inf, inf); x = a + t/(1−t) for
      [a, inf).
    - Depth limit 50, max 10,000 intervals. Past that, an error (not a warning).
    - Error > 1e-6 relative → warning.
  - **roots:** 20,000 samples over the range, sign changes, Brent per bracket (tol 1e-15).
    - A sample with an exact zero is a root.
    - Without a given range, use −1000..1000 with the assumption from the spec.
    - Always add the assumption "roots where the curve only touches zero (like x^2 = 0)
      may be missed".
- [ ] **Step 4: Run** `cargo test`. Expected: all pass.
- [ ] **Step 5: Commit** `feat: numeric derivative, integral and root finding`.

### Task 5: ODE solver

**Files:**
- Create: `src/calculus/ode.rs`
- Modify: `src/functions.rs` (dispatch `ode`).
- Test: `tests/ode.rs`

**Interfaces:**
- `pub fn ode(ev: &mut Evaluator, args: &[Expr]) -> Result<Value>`.
- Parsing the arguments:
  - equations whose lhs is `Var("y'…")` (highest order per unknown);
  - initial conditions `Equation(Call(name or name'…, [t0]), v)`;
  - the target is `Call(name, [t1])` or `Call(name, [Steps])`.
- Reduces to a first-order system with state slots: [indep, y, y', …].
- `dopri5(f, t0, y0, t1, rtol, atol) -> Result<Vec<f64>>`
- The result value is Approx with err = |solve(rtol=1e-10) − solve(rtol=1e-12)| +
  1e-12·|v|. Steps → a `Value::List` of `Value::List([t, y])` pairs.

- [ ] **Step 1: Failing tests:**

```rust
check_num("ode(y' = -2*y, y(0) = 1, y(3))", (-6.0f64).exp());
check_num("ode(y'' = -y, y(0) = 0, y'(0) = 1, y(5))", 5.0f64.sin());
check_num("ode(x' = y, y' = -x, x(0) = 1, y(0) = 0, x(5))", 5.0f64.cos());
check_num("ode(y' = t, y(0) = 0, y(2))", 2.0);               // independent var t
assert_eq!(list_len("ode(y' = -2*y, y(0) = 1, y(0..3 by 0.5))"), 7);
let a = eval("ode(y' = y^2, y(0) = 1, y(2))");
assert!(!a.ok && a.error.contains("blows up") && a.error.contains("1"));
assert!(!eval("ode(y' = x + t, y(0) = 1, y(1))").ok);          // two free names
assert!(!eval("ode(y'' = -y, y(0) = 0, y(1))").ok);            // missing y'(0)
check_num("ode(y' = -2*y, y(1) = 1, y(0))", 2.0f64.exp());   // backwards
```

  Stiffness: a test with `ode(y' = -1e7*(y - cos(t)), y(0) = 0, y(10))` returns within
  10 s and is either correct or an error containing "stiff".
- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement Dormand–Prince 5(4)** with the standard tableau and PI step
  control.
  - Blow-up: h < 1e-12·|t1 − t0|, or a non-finite state → error "the solution blows up
    near {t}".
  - Stiffness: more than 1,000,000 steps → error "…looks stiff; calq has no stiff
    solver".
- [ ] **Step 4: Run** `cargo test`. Expected: all pass.
- [ ] **Step 5: Commit** `feat: numeric ODE solver`.

### Task 6: check

**Files:**
- Create: `src/calculus/check.rs`
- Modify: `src/functions.rs`.
- Test: `tests/check.rs`

**Interfaces:**
- `pub fn check(ev: &mut Evaluator, args: &[Expr]) -> Result<Value>` → `Value::Bool`.
- Candidate formulas: `Equation(Var(u), expr)` for unknown u, where u appears with primes
  in some equation.
- Equations: `Equation` with primes.
- Conditions: `Equation(Call(..),v)`.
- Derivatives of the candidate come from `methods::derivative`.
- Residual test at each of 41 points over the sample range: |lhs − rhs| ≤ 1e-6·(1 +
  |lhs| + |rhs|).
- Constants:
  - Without conditions, try each of {−2, −0.5, 0.7, 1.3, 3} for every constant (all
    combinations, capped at 125).
  - With conditions, solve for the constants first: 1 constant per condition, Newton from
    1.0. On failure → false, with the reason.

- [ ] **Step 1: Failing tests:**

```rust
assert_eq!(value("check(y = C*e^(-2*x), y' = -2*y)"), "true");
assert_eq!(value("check(y = C*e^(2*x), y' = -2*y)"), "false");
assert!(trace("check(y = C*e^(2*x), y' = -2*y)").iter().any(|t| t.contains("residual")));
assert_eq!(value("check(y = C1*sin(x) + C2*cos(x), y'' = -y)"), "true");
assert_eq!(value("check(y = e^(-2*x), y' = -2*y, y(0) = 1)"), "true");
assert_eq!(value("check(y = 2*e^(-2*x), y' = -2*y, y(0) = 1)"), "false");
assert_eq!(value("check(x = cos(t), y = -sin(t), x' = y, y' = -x)"), "true");
assert!(!eval("check(x^2 + y^2 = C, y' = -x/y)").ok);   // implicit → error with hint
assert!(assumptions("check(y = C*e^(-2*x), y' = -2*y)").iter().any(|s| s.contains("C")));
```

- [ ] **Step 2: Run.** Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test`. Expected: all pass.
- [ ] **Step 5: Commit** `feat: check a proposed ODE solution`.

### Task 7: Docs, benchmark, release

**Files:**
- Modify:
  - `src/explain.rs`: topics `math`, `calculus`; cheat sheet lines;
  - `src/mcp.rs`: the eval description mentions math and calculus in one line;
  - `README.md`;
  - `bench/tasks.jsonl`: about 15 `science` tasks with closed-form answers and a
    tolerance;
  - `bench/truth.py` / `bench/run.py`: numeric tolerance scoring if missing;
  - `Cargo.toml`: version 0.2.0.
- Test: `tests/explain.rs` (topics exist and each example in them evaluates ok).

- [ ] **Step 1: Failing test:** every `query → result` line in `explain math` and
  `explain calculus` evaluates ok, and its value starts with the shown result.
- [ ] **Step 2: Implement the docs.** Check the token budget of the MCP descriptions
  (≤ 1,000 tokens ≈ 4,000 chars).
- [ ] **Step 3: Run the benchmark** on category `science`, conditions a, b, c, 3 runs.
  Put the table in the README.
- [ ] **Step 4: fmt, clippy, the full test suite.**
- [ ] **Step 5: Finish.**
  - Final whole-branch review by a fresh reviewer.
  - Merge to `main` (fast-forward) and push. CI must be green.
  - Tag `v0.2.0` and push. The release must have 4 archives + sha256.
