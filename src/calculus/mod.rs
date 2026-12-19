//! Numeric calculus: an expression is compiled once into a small float program over
//! numbered slots (the free variables), then handed to a numeric method.
//!
//! Calculus works on plain numbers only. Every result is approximate and carries the
//! method's own error estimate.

pub mod check;
pub mod methods;
pub mod ode;

use crate::approx::{self, Approx};
use crate::ast::{BinOp, Expr};
use crate::error::{CalqError, Result};
use crate::eval::Evaluator;
use crate::functions::arity;
use crate::value::Value;

pub const NAMES: &[&str] = &["diff", "integral", "solve", "ode", "check"];

const FN1: &[&str] = &[
    "sqrt", "cbrt", "exp", "ln", "log10", "log2", "sin", "cos", "tan", "asin", "acos", "atan",
    "sinh", "cosh", "tanh", "asinh", "acosh", "atanh",
];
const FN2: &[&str] = &["atan2", "log", "root", "mod"];

#[derive(Debug, Clone)]
pub enum Code {
    /// A value computed once, with its error.
    Const(f64, f64),
    Slot(usize),
    Neg(Box<Code>),
    Bin(BinOp, Box<Code>, Box<Code>),
    Fn1(&'static str, Box<Code>),
    Fn2(&'static str, Box<Code>, Box<Code>),
    Abs(Box<Code>),
}

impl Code {
    pub fn eval(&self, env: &[f64]) -> Result<f64> {
        Ok(match self {
            Code::Const(c, _) => *c,
            Code::Slot(i) => env[*i],
            Code::Neg(a) => -a.eval(env)?,
            Code::Abs(a) => a.eval(env)?.abs(),
            Code::Bin(op, a, b) => {
                let (x, y) = (a.eval(env)?, b.eval(env)?);
                match op {
                    BinOp::Add => x + y,
                    BinOp::Sub => x - y,
                    BinOp::Mul => x * y,
                    BinOp::Div => {
                        if y == 0.0 {
                            return Err(CalqError::new("division by zero"));
                        }
                        x / y
                    }
                    BinOp::Pow => pow(x, y)?,
                }
            }
            Code::Fn1(name, a) => crate::math::f1(name, a.eval(env)?)?,
            Code::Fn2(name, a, b) => crate::math::f2(name, a.eval(env)?, b.eval(env)?)?,
        })
    }
}

impl Code {
    /// (value, error bound, magnitude) with first-order error propagation. Slots carry
    /// their own errors (a derivative estimate, say). The magnitude is the size of the
    /// terms that went in, so a residual can be judged against it even when the terms
    /// cancel (y'' + y = 0).
    pub fn eval_err(&self, env: &[(f64, f64)]) -> Result<(f64, f64, f64)> {
        use approx::rounding;
        Ok(match self {
            Code::Const(c, e) => (*c, *e, c.abs()),
            Code::Slot(i) => (env[*i].0, env[*i].1, env[*i].0.abs()),
            Code::Neg(a) => {
                let (v, e, m) = a.eval_err(env)?;
                (-v, e, m)
            }
            Code::Abs(a) => {
                let (v, e, m) = a.eval_err(env)?;
                (v.abs(), e, m)
            }
            Code::Bin(op, a, b) => {
                let (x, ex, mx) = a.eval_err(env)?;
                let (y, ey, my) = b.eval_err(env)?;
                match op {
                    BinOp::Add | BinOp::Sub => {
                        let v = if *op == BinOp::Add { x + y } else { x - y };
                        (v, ex + ey + rounding(v), mx + my)
                    }
                    BinOp::Mul => {
                        let v = x * y;
                        (
                            v,
                            x.abs() * ey + y.abs() * ex + ex * ey + rounding(v),
                            mx * my,
                        )
                    }
                    BinOp::Div => {
                        if y == 0.0 {
                            return Err(CalqError::new("division by zero"));
                        }
                        let v = x / y;
                        let e = if y.abs() <= ey {
                            f64::INFINITY
                        } else {
                            (ex + v.abs() * ey) / (y.abs() - ey) + rounding(v)
                        };
                        (v, e, mx / y.abs())
                    }
                    BinOp::Pow => {
                        let v = pow(x, y)?;
                        let mut e = rounding(v);
                        if x != 0.0 {
                            e += (y * v).abs() * (ex / x.abs());
                            if ey > 0.0 && x > 0.0 {
                                e += (v * x.ln()).abs() * ey;
                            }
                        } else if y > 0.0 {
                            e += ex.powf(y);
                        }
                        (v, e, v.abs())
                    }
                }
            }
            Code::Fn1(name, a) => {
                let (x, ex, _) = a.eval_err(env)?;
                let v = crate::math::f1(name, x)?;
                (v, crate::math::f1_err(name, x, v, ex)?, v.abs())
            }
            Code::Fn2(name, a, b) => {
                let (x, ex, _) = a.eval_err(env)?;
                let (y, ey, _) = b.eval_err(env)?;
                let v = crate::math::f2(name, x, y)?;
                // The larger change at either end, for each argument in turn.
                let side = |dx: f64, dy: f64| -> f64 {
                    if dx == 0.0 && dy == 0.0 {
                        return 0.0;
                    }
                    [1.0, -1.0]
                        .iter()
                        .map(|s| {
                            crate::math::f2(name, x + s * dx, y + s * dy)
                                .map_or(f64::INFINITY, |w| (w - v).abs())
                        })
                        .fold(0.0, f64::max)
                };
                (
                    v,
                    side(ex, 0.0) + side(0.0, ey) + approx::rounding(v),
                    v.abs(),
                )
            }
        })
    }
}

fn pow(x: f64, y: f64) -> Result<f64> {
    if y.fract() == 0.0 && y.abs() < 1e9 {
        if x == 0.0 && y < 0.0 {
            return Err(crate::num::zero_negative_power());
        }
        return Ok(x.powi(y as i32));
    }
    if x < 0.0 {
        return Err(approx::negative_base_error());
    }
    Ok(x.powf(y))
}

fn units_error(n: &str, u: &crate::ast::UnitExpr, slots: &[&str]) -> CalqError {
    if let [(name, 1)] = u.0.as_slice() {
        if slots.contains(&name.as_str()) {
            return CalqError::new(format!(
                "'{n}{name}' reads as {n} {name} (a unit), not a product"
            ))
            .hint(format!("write {n}*{name} (no implied multiplication)"));
        }
    }
    CalqError::new("calculus works on plain numbers")
        .hint("drop the units inside diff, integral, solve, ode and check, and convert the result afterwards")
}

/// Names used in `e` that are slots.
fn uses_slot(e: &Expr, slots: &[&str]) -> bool {
    let mut found = false;
    walk(e, &mut |x| {
        if let Expr::Var(n) = x {
            if slots.contains(&n.as_str()) {
                found = true;
            }
        }
    });
    found
}

/// Every sub-expression, depth first.
pub fn walk(e: &Expr, f: &mut dyn FnMut(&Expr)) {
    f(e);
    match e {
        Expr::Neg(a) | Expr::Percent(a) | Expr::Fact(a) => walk(a, f),
        Expr::Bin(_, a, b) | Expr::Equation(a, b) | Expr::PercentOf(a, b) | Expr::Range(a, b) => {
            walk(a, f);
            walk(b, f);
        }
        Expr::Call(_, args) | Expr::Juxt(args) => args.iter().for_each(|a| walk(a, f)),
        Expr::Steps(a, b, c) => {
            walk(a, f);
            walk(b, f);
            walk(c, f);
        }
        _ => {}
    }
}

/// Compile `e` with `slots` as the free variables. Anything that does not involve a
/// slot is evaluated once, so defined variables, constants and functions all work.
pub fn compile(ev: &mut Evaluator, e: &Expr, slots: &[&str]) -> Result<Code> {
    if let Expr::Num(n, Some(u)) = e {
        return Err(units_error(&n.to_string(), u, slots));
    }
    if let Expr::ApproxNum(_, Some(u)) = e {
        return Err(units_error("", u, slots));
    }
    if !uses_slot(e, slots) {
        let v = ev.eval(e)?;
        if let Value::Approx(a) = &v {
            if !a.is_plain() {
                return Err(units_error("", &crate::ast::UnitExpr::default(), &[]));
            }
        }
        if let Value::Num(q) = &v {
            if !q.dims.is_none() {
                return Err(units_error("", &crate::ast::UnitExpr::default(), &[]));
            }
        }
        let (x, e) = ev
            .plain_f64(&v, "a value inside calculus")
            .map_err(|err| err.hint("calculus works on plain numbers"))?;
        return Ok(Code::Const(x, e));
    }
    Ok(match e {
        Expr::Var(n) => Code::Slot(slots.iter().position(|s| s == n).expect("slot")),
        Expr::Neg(a) => Code::Neg(Box::new(compile(ev, a, slots)?)),
        Expr::Bin(op, a, b) => Code::Bin(
            *op,
            Box::new(compile(ev, a, slots)?),
            Box::new(compile(ev, b, slots)?),
        ),
        Expr::Percent(a) => Code::Bin(
            BinOp::Div,
            Box::new(compile(ev, a, slots)?),
            Box::new(Code::Const(100.0, 0.0)),
        ),
        Expr::Call(name, args) => {
            if let (Some(f), [a]) = (FN1.iter().find(|f| **f == name), args.as_slice()) {
                Code::Fn1(f, Box::new(compile(ev, a, slots)?))
            } else if let (Some(f), [a, b]) = (FN2.iter().find(|f| **f == name), args.as_slice()) {
                Code::Fn2(
                    f,
                    Box::new(compile(ev, a, slots)?),
                    Box::new(compile(ev, b, slots)?),
                )
            } else if let ("abs", [a]) = (name.as_str(), args.as_slice()) {
                Code::Abs(Box::new(compile(ev, a, slots)?))
            } else {
                return Err(CalqError::new(format!(
                    "{name}(…) cannot be used on a variable inside calculus"
                ))
                .hint("use + - * / ^ and functions such as sin, exp, ln, sqrt"));
            }
        }
        Expr::Juxt(_) => {
            return Err(CalqError::new("calculus works on plain numbers")
                .hint("drop the units inside diff, integral, solve, ode and check"));
        }
        Expr::Equation(..) => {
            return Err(CalqError::new("an equation cannot appear here")
                .hint("an equation goes at the top level: solve(x^2 = 2, x)"));
        }
        _ => {
            return Err(
                CalqError::new("this kind of expression cannot be used inside calculus")
                    .hint("use numbers, variables, + - * / ^ and functions such as sin, exp, ln"),
            );
        }
    })
}

/// A float program of one variable, with errors that say where it failed.
pub struct Fn1Var {
    pub code: Code,
    pub var: String,
}

impl Fn1Var {
    /// The rounding error bound of f at x, if f is defined and the bound is finite.
    pub fn noise(&self, x: f64) -> Option<f64> {
        let (_, e, _) = self.code.eval_err(&[(x, 0.0)]).ok()?;
        e.is_finite().then_some(e)
    }

    pub fn at(&self, x: f64) -> Result<f64> {
        self.code.eval(&[x]).map_err(|e| CalqError {
            message: format!("{} at {} = {}", e.message, self.var, short(x)),
            ..e
        })
    }
}

pub fn short(x: f64) -> String {
    if x.is_nan() {
        return "undefined".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "∞" } else { "-∞" }.into();
    }
    approx::fmt_number(x, x.abs() * 1e-6).0
}

/// The name in the variable position: `integral(sin(x), x, 0, pi)`.
pub fn var_name(e: &Expr, usage: &str) -> Result<String> {
    match e {
        Expr::Var(n) if !crate::math::CONSTANTS.contains(&n.as_str()) => Ok(n.clone()),
        _ => Err(CalqError::new("the variable must be a name").hint(format!("usage: {usage}"))),
    }
}

/// A bound: a plain number, or `inf` / `-inf`.
fn bound(ev: &mut Evaluator, e: &Expr) -> Result<f64> {
    Ok(bound_err(ev, e)?.0)
}

/// A bound with its error: 2.001 is not exactly a binary float, and the integral moves
/// by f(b) times that difference.
fn bound_err(ev: &mut Evaluator, e: &Expr) -> Result<(f64, f64)> {
    match e {
        Expr::Var(n) if n == "inf" => return Ok((f64::INFINITY, 0.0)),
        Expr::Neg(inner) if matches!(inner.as_ref(), Expr::Var(n) if n == "inf") => {
            return Ok((f64::NEG_INFINITY, 0.0));
        }
        _ => {}
    }
    let v = ev.eval(e)?;
    let (x, err) = ev.plain_f64(&v, "a bound")?;
    // An exact decimal that is not a binary float is off by up to half a unit.
    let err = if matches!(v, Value::Num(_)) && err == 0.0 && x.fract() != 0.0 {
        approx::rounding(x) / 2.0
    } else {
        err
    };
    Ok((x, err))
}

fn result(v: f64, err: f64) -> Result<Value> {
    let v = approx::finite(v, "the result")?;
    let err = approx::finite_err(err + approx::rounding(v))?;
    Ok(Value::Approx(Approx::number(v, err)))
}

pub fn call(ev: &mut Evaluator, name: &str, args: &[Expr]) -> Result<Value> {
    match name {
        "diff" => {
            const USAGE: &str = "diff(expr, x, at) or diff(expr, x, at, order)";
            let (f, x, at, order) = match args {
                [f, x, at] => (f, x, at, 1),
                [f, x, at, n] => {
                    let nv = ev.eval(n)?;
                    let n = crate::num::to_int(ev.plain_number(&nv, "the order")?)
                        .filter(|n| (1..=4).contains(n))
                        .ok_or_else(|| {
                            CalqError::new("the order of a derivative must be 1 to 4")
                                .hint(format!("usage: {USAGE}"))
                        })?;
                    (f, x, at, n as u32)
                }
                _ => return Err(arity(name, USAGE)),
            };
            let var = var_name(x, USAGE)?;
            let code = compile(ev, f, &[var.as_str()])?;
            let at_v = ev.eval(at)?;
            let x0 = ev.plain_f64(&at_v, "the point")?.0;
            let func = Fn1Var { code, var };
            let (d, err) = methods::derivative(&|t| func.at(t), x0, order)?;
            ev.notes.trace(format!(
                "central differences with Richardson extrapolation (Ridders), estimated error ±{}",
                approx::fmt_err(err)
            ));
            result(d, err)
        }
        "integral" => {
            const USAGE: &str = "integral(expr, x, a, b); bounds may be inf or -inf";
            let [f, x, a, b] = args else {
                return Err(arity(name, USAGE));
            };
            let var = var_name(x, USAGE)?;
            let code = compile(ev, f, &[var.as_str()])?;
            let ((lo, elo), (hi, ehi)) = (bound_err(ev, a)?, bound_err(ev, b)?);
            let func = Fn1Var { code, var };
            let mut r = methods::integrate(&|t| func.at(t), lo, hi).map_err(|e| {
                if e.hint.is_some() || !e.message.contains(" at ") {
                    return e;
                }
                e.hint("if the function has a singularity there that can be integrated, split the range at that point: integral(f, x, a, p) + integral(f, x, p, b)")
            })?;
            for (x, e) in [(lo, elo), (hi, ehi)] {
                if e > 0.0 {
                    if let Ok(fx) = func.at(x) {
                        r.err += fx.abs() * e;
                    }
                }
            }
            ev.notes.trace(format!(
                "adaptive Gauss–Kronrod (7/15 points), {} intervals, estimated error ±{}",
                r.intervals,
                approx::fmt_err(r.err)
            ));
            ev.notes.assume(format!(
                "the function was sampled at {} points or more; a peak narrower than the gaps between them can be missed",
                r.intervals * 15
            ));
            if r.err > 1e-6 * r.value.abs().max(1e-300) {
                ev.notes.warn(format!(
                    "the integral converged poorly: estimated error ±{}",
                    approx::fmt_err(r.err)
                ));
            }
            result(r.value, r.err)
        }
        "solve" => solve(ev, args),
        "ode" => ode::ode(ev, args),
        "check" => check::check(ev, args),
        _ => Err(CalqError::new(format!("unknown function '{name}'"))),
    }
}

fn solve(ev: &mut Evaluator, args: &[Expr]) -> Result<Value> {
    const USAGE: &str = "solve(lhs = rhs, x) or solve(lhs = rhs, x, lo..hi)";
    let (eq, x, range) = match args {
        [eq, x] => (eq, x, None),
        [eq, x, r] => (eq, x, Some(r)),
        _ => return Err(arity("solve", USAGE)),
    };
    let Expr::Equation(l, r) = eq else {
        return Err(CalqError::new("solve needs an equation").hint(format!("usage: {USAGE}")));
    };
    let var = var_name(x, USAGE)?;
    let diff = Expr::Bin(BinOp::Sub, l.clone(), r.clone());
    let code = compile(ev, &diff, &[var.as_str()])?;
    let (lo, hi) = match range {
        Some(Expr::Range(a, b)) => (bound(ev, a)?, bound(ev, b)?),
        Some(_) => {
            return Err(CalqError::new("the search range is written lo..hi")
                .hint("solve(cos(x) = x, x, 0..1)"));
        }
        None => {
            ev.notes.assume(format!(
                "searched {var} in -1000..1000; roots outside it are not found (give a range: solve(…, {var}, 0..5000))"
            ));
            (-1000.0, 1000.0)
        }
    };
    if !(lo.is_finite() && hi.is_finite() && lo < hi) {
        return Err(
            CalqError::new("the search range must be finite, from low to high")
                .hint("solve(cos(x) = x, x, 0..1)"),
        );
    }
    let func = Fn1Var {
        code,
        var: var.clone(),
    };
    let found = methods::roots(&|t| func.at(t), &|t| func.noise(t), lo, hi)?;
    ev.notes.assume(format!(
        "roots where the curve only touches zero without crossing (like x^2 = 0), or two roots closer together than the scan step ({}), may be missed",
        short(found.step)
    ));
    if found.dense {
        ev.notes.warn(format!(
            "roots were found in neighbouring scan steps, so others closer together than {} are probably missed; narrow the range",
            short(found.step)
        ));
    }
    ev.notes.trace(format!(
        "scanned {} points of {}..{} for sign changes, then Brent's method; each error covers the stretch where the equation cannot be told from 0 in floating point: {} root(s)",
        methods::SCAN_POINTS + 1,
        short(lo),
        short(hi),
        found.list.len()
    ));
    match found.list.as_slice() {
        [] => Err(CalqError::new(format!(
            "no real root found for {var} in {}..{}",
            short(lo),
            short(hi)
        ))
        .hint(
            "try another range, or check the equation; roots that only touch zero are not found",
        )),
        [(v, e)] => result(*v, *e),
        many => Ok(Value::List(
            many.iter()
                .map(|(v, e)| result(*v, *e))
                .collect::<Result<Vec<_>>>()?,
        )),
    }
}
