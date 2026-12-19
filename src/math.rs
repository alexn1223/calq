//! Scientific functions: roots, logarithms, trigonometry, combinatorics, constants.
//!
//! Results are exact when they can be (sqrt(16) = 4, 10! = 3628800) and approximate
//! otherwise, with the error carried from the argument: the output error is the
//! largest change of f within the argument's error, plus one rounding.

use crate::approx::{self, Approx, rounding};
use crate::ast::{BinOp, Expr, UnitExpr};
use crate::error::{CalqError, Result};
use crate::eval::Evaluator;
use crate::functions::arity;
use crate::num;
use crate::units;
use crate::value::{Dims, Quantity, Value};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

pub const NAMES: &[&str] = &[
    "sqrt",
    "cbrt",
    "root",
    "exp",
    "ln",
    "log",
    "log10",
    "log2",
    "sin",
    "cos",
    "tan",
    "asin",
    "acos",
    "atan",
    "atan2",
    "sinh",
    "cosh",
    "tanh",
    "asinh",
    "acosh",
    "atanh",
    "floor",
    "ceil",
    "sign",
    "mod",
    "factorial",
    "binom",
    "perm",
];

pub const CONSTANTS: &[&str] = &["pi", "e"];

const TRIG: &[&str] = &["sin", "cos", "tan"];
const ANGLE_UNITS: &[&str] = &["rad", "radian", "radians", "deg", "degree", "degrees", "°"];

pub fn constant(name: &str) -> Option<Value> {
    let v = match name {
        "pi" => std::f64::consts::PI,
        "e" => std::f64::consts::E,
        _ => return None,
    };
    Some(Value::Approx(Approx::number(v, rounding(v))))
}

/// True when a unit expression is a single angle unit (deg, rad, °).
pub fn is_angle(u: &UnitExpr) -> bool {
    matches!(u.0.as_slice(), [(n, 1)] if ANGLE_UNITS.contains(&n.as_str()))
}

fn domain(msg: impl Into<String>, hint: &str) -> CalqError {
    CalqError::new(msg).hint(hint)
}

const NO_COMPLEX: &str = "calq has no complex numbers; the argument must keep the result real";

/// f(x) for one-argument functions, with domain errors. Shared with calculus, which
/// calls it millions of times, so it does no allocation on the happy path.
pub fn f1(name: &str, x: f64) -> Result<f64> {
    let v = match name {
        "sqrt" => {
            if x < 0.0 {
                return Err(domain("sqrt of a negative number is not real", NO_COMPLEX));
            }
            x.sqrt()
        }
        "cbrt" => x.cbrt(),
        "exp" => x.exp(),
        "ln" | "log10" | "log2" => {
            if x == 0.0 {
                return Err(domain(
                    format!("{name}(0) is minus infinity"),
                    "the logarithm is defined for positive numbers only",
                ));
            }
            if x < 0.0 {
                return Err(domain(
                    format!("{name} of a negative number is not real"),
                    "the logarithm is defined for positive numbers only",
                ));
            }
            match name {
                "ln" => x.ln(),
                "log10" => x.log10(),
                _ => x.log2(),
            }
        }
        "sin" => x.sin(),
        "cos" => x.cos(),
        "tan" => {
            if x.cos().abs() < 1e-15 {
                return Err(tan_pole());
            }
            x.tan()
        }
        "asin" | "acos" => {
            if x.abs() > 1.0 {
                return Err(domain(
                    format!("{name} is defined only from -1 to 1"),
                    "the argument is a ratio (sine or cosine), so it must lie within -1..1",
                ));
            }
            if name == "asin" { x.asin() } else { x.acos() }
        }
        "atan" => x.atan(),
        "sinh" => x.sinh(),
        "cosh" => x.cosh(),
        "tanh" => x.tanh(),
        "asinh" => x.asinh(),
        "acosh" => {
            if x < 1.0 {
                return Err(domain(
                    "acosh is defined only from 1 up",
                    "acosh(x) needs x ≥ 1",
                ));
            }
            x.acosh()
        }
        "atanh" => {
            if x.abs() >= 1.0 {
                return Err(domain(
                    "atanh is defined only strictly between -1 and 1",
                    "atanh(x) needs -1 < x < 1",
                ));
            }
            x.atanh()
        }
        _ => return Err(CalqError::new(format!("unknown function '{name}'"))),
    };
    if v.is_infinite() {
        return Err(
            approx::too_large().hint(format!("{name} overflowed: the result is beyond 1e308"))
        );
    }
    approx::finite(v, name)
}

/// f(a, b) for two-argument functions used in calculus.
pub fn f2(name: &str, a: f64, b: f64) -> Result<f64> {
    match name {
        "atan2" => Ok(a.atan2(b)),
        "log" => log_base(a, b),
        "root" => root_f64(a, b),
        "mod" => {
            if b == 0.0 {
                return Err(domain("mod by zero", "the divisor must not be 0"));
            }
            Ok(a - b * (a / b).floor())
        }
        _ => Err(CalqError::new(format!("unknown function '{name}'"))),
    }
}

fn log_base(x: f64, b: f64) -> Result<f64> {
    if b <= 0.0 || b == 1.0 {
        return Err(domain(
            "the base of a logarithm must be positive and not 1",
            "write log(x, base), for example log(8, 2)",
        ));
    }
    Ok(f1("ln", x)? / b.ln())
}

fn root_f64(x: f64, n: f64) -> Result<f64> {
    if n.fract() != 0.0 || n < 2.0 {
        return Err(domain(
            "root(x, n) needs a whole n from 2",
            "root(81, 4) is the 4th root",
        ));
    }
    if x < 0.0 {
        if n % 2.0 == 0.0 {
            return Err(domain(
                "an even root of a negative number is not real",
                NO_COMPLEX,
            ));
        }
        return Ok(-(-x).powf(1.0 / n));
    }
    Ok(x.powf(1.0 / n))
}

fn tan_pole() -> CalqError {
    domain(
        "tan is undefined at this angle (a pole)",
        "tan has poles at pi/2 + k*pi (90 deg + k*180 deg)",
    )
}

/// Error of f(x) when x is off by up to `err`: the change of f at both ends of the
/// range (exact for monotone f). Where an end leaves the domain, a closed edge (`edge`,
/// such as 0 for sqrt) is used instead; an open one means the result may not exist.
fn spread(
    f: &dyn Fn(f64) -> Result<f64>,
    x: f64,
    fx: f64,
    err: f64,
    edge: Option<f64>,
    name: &str,
) -> Result<f64> {
    if err == 0.0 {
        return Ok(rounding(fx));
    }
    let mut worst: f64 = 0.0;
    for dx in [-err, err] {
        let y = match f(x + dx) {
            Ok(y) => y,
            Err(_) => match edge {
                Some(e) if (e - x).abs() <= err => f(e)?,
                _ => {
                    return Err(CalqError::new(format!(
                        "{name}: the argument may be outside the domain (it is {} ± {})",
                        approx::fmt_number(x, err).0,
                        approx::fmt_err(err)
                    ))
                    .hint("the argument is within its estimated error of a point where the function is undefined"));
                }
            },
        };
        worst = worst.max((y - fx).abs());
    }
    approx::finite_err(worst + rounding(fx))
}

/// The error of f1(name, x) when x is off by up to `err` (shared with calculus).
pub fn f1_err(name: &str, x: f64, fx: f64, err: f64) -> Result<f64> {
    spread1(name, x, fx, err)
}

/// The error bound of f(x) for one-argument functions: endpoints for monotone ones, and a
/// derivative bound where f turns (sin, cos, cosh), so a wide range is not missed.
fn spread1(name: &str, x: f64, fx: f64, err: f64) -> Result<f64> {
    let edge = match name {
        "sqrt" => Some(0.0),
        "asin" | "acos" => Some(x.signum()),
        "acosh" => Some(1.0),
        _ => None,
    };
    let ends = spread(&|t| f1(name, t), x, fx, err, edge, name)?;
    let turn = match name {
        "sin" => (x.cos().abs() * err + err * err / 2.0).min(2.0),
        "cos" => (x.sin().abs() * err + err * err / 2.0).min(2.0),
        "cosh" if x.abs() <= err => (fx - 1.0).abs(),
        _ => 0.0,
    };
    Ok(ends.max(turn + rounding(fx)))
}

pub fn call(ev: &mut Evaluator, name: &str, args: &[Expr]) -> Result<Value> {
    match name {
        "sqrt" | "cbrt" => {
            let [x] = args else {
                return Err(arity(name, &format!("{name}(x)")));
            };
            let v = ev.eval(x)?;
            root_value(ev, v, if name == "sqrt" { 2 } else { 3 }, name)
        }
        "root" => {
            let [x, n] = args else {
                return Err(arity(name, "root(x, n), for example root(81, 4)"));
            };
            let nv = ev.eval(n)?;
            let n = num::to_int(ev.plain_number(&nv, "the root degree")?)
                .filter(|n| (2..=100).contains(n))
                .ok_or_else(|| domain("root(x, n) needs a whole n from 2 to 100", "root(81, 4)"))?;
            let v = ev.eval(x)?;
            root_value(ev, v, n, name)
        }
        "log" => match args {
            [x, b] => {
                let (xv, xe) = plain(ev, x, name)?;
                let (bv, be) = plain(ev, b, name)?;
                let v = log_base(xv, bv)?;
                let err = spread(&|t| log_base(t, bv), xv, v, xe, None, "log")?
                    + spread(&|t| log_base(xv, t), bv, v, be, None, "log")?;
                Ok(Value::Approx(Approx::number(v, err)))
            }
            [_] => Err(CalqError::new(
                "log(x) is ambiguous: it means ln in some books, log10 in others",
            )
            .hint("write ln(x), log10(x), log2(x) or log(x, base)")),
            _ => Err(arity(name, "log(x, base)")),
        },
        "atan2" => {
            let [y, x] = args else {
                return Err(arity(name, "atan2(y, x)"));
            };
            let (yv, xv) = (ev.eval(y)?, ev.eval(x)?);
            let (ya, xa) = (ev.to_approx(&yv)?, ev.to_approx(&xv)?);
            if ya.dims != xa.dims {
                return Err(domain(
                    "atan2(y, x) needs y and x in the same units",
                    "atan2(3 m, 4 m)",
                ));
            }
            let v = ya.v.atan2(xa.v);
            let r2 = xa.v * xa.v + ya.v * ya.v;
            let err = if r2 == 0.0 {
                0.0
            } else {
                (xa.v.abs() * ya.err + ya.v.abs() * xa.err) / r2
            };
            ev.notes
                .assume("the angle is in radians (convert with -> deg)");
            Ok(Value::Approx(Approx::number(v, err + rounding(v))))
        }
        "mod" => {
            let [a, b] = args else {
                return Err(arity(name, "mod(a, b)"));
            };
            let (av, bv) = (ev.eval(a)?, ev.eval(b)?);
            if let (Value::Num(x), Value::Num(y)) = (&av, &bv) {
                if x.dims.is_none() && y.dims.is_none() {
                    if y.value.is_zero() {
                        return Err(domain("mod by zero", "the divisor must not be 0"));
                    }
                    let mut r = x.value % y.value;
                    if !r.is_zero() && r.is_sign_negative() != y.value.is_sign_negative() {
                        r += y.value;
                    }
                    return Ok(Value::Num(Quantity::number(r)));
                }
            }
            let (x, xe) = ev.plain_f64(&av, "the first argument of mod")?;
            let (y, ye) = ev.plain_f64(&bv, "the second argument of mod")?;
            let v = f2("mod", x, y)?;
            let q = x / y;
            let q_err = (xe + q.abs() * ye) / y.abs() + rounding(q);
            let mut err = xe + ye * (q.floor().abs() + 1.0) + rounding(v);
            if (q - q.round()).abs() <= q_err {
                // Within its error of a multiple of y: mod jumps between ~0 and ~|y| here.
                ev.notes.warn(format!(
                    "the first argument is within its error of a multiple of {}, so mod may be near 0 or near {}",
                    approx::fmt_number(y, ye).0,
                    approx::fmt_number(y, ye).0
                ));
                err = err.max(y.abs());
            }
            Ok(Value::Approx(Approx::number(v, err)))
        }
        "floor" | "ceil" | "sign" => {
            let [x] = args else {
                return Err(arity(name, &format!("{name}(x)")));
            };
            let v = ev.eval(x)?;
            whole_part(ev, v, name)
        }
        "factorial" => {
            let [x] = args else {
                return Err(arity(name, "factorial(n) or n!"));
            };
            let v = ev.eval(x)?;
            factorial(ev, v)
        }
        "binom" | "perm" => {
            let [n, k] = args else {
                return Err(arity(name, &format!("{name}(n, k)")));
            };
            let nv = ev.eval(n)?;
            let kv = ev.eval(k)?;
            let n = whole(ev, &nv, "n")?;
            let k = whole(ev, &kv, "k")?;
            if k > n {
                return Err(domain(
                    format!("{name}(n, k) needs k ≤ n"),
                    "binom(5, 2) = 10",
                ));
            }
            combinatorics(ev, name, n, k)
        }
        _ => unary(ev, name, args),
    }
}

/// (value, error) of a plain-number argument, with a hint on units.
fn plain(ev: &mut Evaluator, e: &Expr, name: &str) -> Result<(f64, f64)> {
    let v = ev.eval(e)?;
    ev.plain_f64(&v, &format!("the argument of {name}"))
        .map_err(|err| {
            err.hint(format!(
                "{name} takes a plain number; divide out the units first"
            ))
        })
}

fn unary(ev: &mut Evaluator, name: &str, args: &[Expr]) -> Result<Value> {
    let [x] = args else {
        return Err(arity(name, &format!("{name}(x)")));
    };
    let (mut xv, xe) = if TRIG.contains(&name) {
        let v = ev.eval(x)?;
        angle(ev, &v, name)?
    } else {
        plain(ev, x, name)?
    };
    // A value within its error of a domain edge is taken at the edge: asin(1.0000000000000002).
    if matches!(name, "asin" | "acos") && xv.abs() > 1.0 && xv.abs() - 1.0 <= xe {
        xv = xv.signum();
    }
    if name == "tan" && xv.cos().abs() <= xv.sin().abs() * xe + 4.0 * f64::EPSILON {
        return Err(tan_pole());
    }
    let v = f1(name, xv)?;
    let err = spread1(name, xv, v, xe)?;
    if matches!(name, "asin" | "acos" | "atan") {
        ev.notes
            .assume("the angle is in radians (convert with -> deg)");
    }
    Ok(Value::Approx(Approx::number(v, err)))
}

/// A trig argument in radians: an angle quantity, or a plain number read as radians.
fn angle(ev: &mut Evaluator, v: &Value, name: &str) -> Result<(f64, f64)> {
    if let Value::Num(q) = v {
        if q.dims.is_none() && q.display.as_ref().is_none_or(|u| u.0.is_empty()) {
            ev.notes
                .assume("a plain number is read as radians (write 30 deg for degrees)");
            if let Some(n) = num::to_int(q.value) {
                if (15..=360).contains(&n) && n % 15 == 0 {
                    ev.notes.warn(format!(
                        "{name}({n}) reads {n} as radians; did you mean {n} deg?"
                    ));
                }
            }
        }
    }
    if let Value::Approx(a) = v {
        if a.display.is_none() {
            ev.notes
                .assume("a plain number is read as radians (write 30 deg for degrees)");
        }
    }
    ev.plain_f64(v, &format!("the argument of {name}"))
        .map_err(|e| {
            e.hint(format!(
                "{name} takes an angle (30 deg, 0.5 rad) or a plain number of radians"
            ))
        })
}

/// Dimensions divided by n, if every exponent divides evenly.
fn root_dims(d: &Dims, n: i64) -> Result<Dims> {
    let bad = || {
        CalqError::new(format!("this root of {} has no unit", d.describe()))
            .hint("the unit exponents must divide evenly: sqrt(16 m^2) = 4 m")
    };
    let n8 = i8::try_from(n).map_err(|_| bad())?;
    let mut out = d.clone();
    for e in out.base.iter_mut() {
        if *e % n8 != 0 {
            return Err(bad());
        }
        *e /= n8;
    }
    for e in out.cur.values_mut() {
        if *e % n8 != 0 {
            return Err(bad());
        }
        *e /= n8;
    }
    Ok(out)
}

/// The n-th root of x if it ends within 12 significant digits.
fn exact_root(x: Decimal, n: i64) -> Option<Decimal> {
    let f = x.to_f64()?;
    let r = if f < 0.0 {
        -(-f).powf(1.0 / n as f64)
    } else {
        f.powf(1.0 / n as f64)
    };
    let s = format!("{r:.11e}");
    let cand = Decimal::from_scientific(&s).ok()?.normalize();
    let mut scratch = crate::answer::Notes::default();
    (num::pow_int(cand, n, &mut scratch).ok()? == x).then_some(cand)
}

fn root_value(ev: &mut Evaluator, v: Value, n: i64, name: &str) -> Result<Value> {
    let a = match &v {
        Value::Num(q) => {
            let dims = root_dims(&q.dims, n)?;
            // Keep the written unit when its exponents divide (16 cm^2 -> 4 cm).
            let (x, display) = match &q.display {
                Some(u) if !u.0.is_empty() && u.0.iter().all(|(_, e)| i64::from(*e) % n == 0) => (
                    q.value,
                    Some(UnitExpr(
                        u.0.iter().map(|(s, e)| (s.clone(), e / n as i32)).collect(),
                    )),
                ),
                _ if q.dims.is_none() => (q.value, None),
                _ => {
                    let base = units::base_display(&q.dims);
                    let x = units::value_in(q, &base, &mut ev.notes)?;
                    (x, Some(units::base_display(&dims)))
                }
            };
            if x.is_sign_negative() && !x.is_zero() && n % 2 == 0 {
                return Err(domain(
                    format!("{name} of a negative number is not real"),
                    NO_COMPLEX,
                ));
            }
            if let Some(r) = exact_root(x, n) {
                return Ok(Value::Num(Quantity {
                    value: r,
                    dims,
                    display,
                }));
            }
            ev.to_approx(&v)?
        }
        Value::Approx(a) => a.clone(),
        other => {
            return Err(CalqError::new(format!(
                "{name} needs a number, got {}",
                crate::render::kind_of(other)
            )));
        }
    };
    let dims = root_dims(&a.dims, n)?;
    if a.v < 0.0 && n % 2 == 0 {
        if a.maybe_zero() {
            return Ok(Value::Approx(Approx {
                v: 0.0,
                err: a.err.sqrt(),
                dims,
                display: None,
            }));
        }
        return Err(domain(
            format!("{name} of a negative number is not real"),
            NO_COMPLEX,
        ));
    }
    let f = |t: f64| root_f64(t, n as f64);
    let v = f(a.v)?;
    let err = if a.v == 0.0 {
        a.err.powf(1.0 / n as f64)
    } else {
        spread(&f, a.v, v, a.err, Some(0.0), name)?
    };
    Ok(Value::Approx(Approx {
        v,
        err,
        display: (!dims.is_none()).then(|| units::base_display(&dims)),
        dims,
    }))
}

fn whole_part(ev: &mut Evaluator, v: Value, name: &str) -> Result<Value> {
    let apply = |d: Decimal| match name {
        "floor" => d.floor(),
        "ceil" => d.ceil(),
        _ if d.is_zero() => Decimal::ZERO,
        _ if d.is_sign_negative() => Decimal::NEGATIVE_ONE,
        _ => Decimal::ONE,
    };
    match v {
        Value::Num(mut q) => {
            q.value = apply(q.value);
            if name == "sign" {
                return Ok(Value::Num(Quantity::number(q.value)));
            }
            Ok(Value::Num(q))
        }
        Value::Approx(a) => {
            let (x, err, _) = approx::in_display(&a)?;
            let nearest = x.round();
            if (x - nearest).abs() <= err && name != "sign" {
                ev.notes.warn(format!(
                    "the value is within its error of {nearest}, so {name} may be off by 1"
                ));
            }
            if name == "sign" && a.maybe_zero() {
                ev.notes
                    .warn("the value is within its error of 0, so its sign is uncertain");
            }
            // Work on the float itself: a whole float converts exactly, and the sign of a
            // tiny number needs no decimal at all.
            let r = match name {
                "floor" => x.floor(),
                "ceil" => x.ceil(),
                _ if x == 0.0 => 0.0,
                _ => x.signum(),
            };
            let d = approx::to_decimal(r).ok_or_else(|| {
                CalqError::new(format!("{name}: the number is out of calq's exact range"))
            })?;
            let mut q = Quantity {
                value: apply(d),
                dims: a.dims.clone(),
                display: a.display.clone(),
            };
            if name == "sign" || a.dims.is_none() {
                q = Quantity::number(q.value);
            }
            Ok(Value::Num(q))
        }
        other => Err(CalqError::new(format!(
            "{name} needs a number, got {}",
            crate::render::kind_of(&other)
        ))),
    }
}

fn whole(ev: &Evaluator, v: &Value, what: &str) -> Result<i64> {
    let d = ev.plain_number(v, what)?;
    num::to_int(d).filter(|n| *n >= 0).ok_or_else(|| {
        domain(
            format!("{what} must be a whole number from 0"),
            "factorial and binom work on whole numbers; for others use the gamma function (not in calq)",
        )
    })
}

fn factorial(ev: &mut Evaluator, v: Value) -> Result<Value> {
    let n = whole(ev, &v, "the factorial argument")?;
    if n > 170 {
        return Err(domain("n! is beyond 1e308 for n > 170", "use n up to 170"));
    }
    product(ev, (1..=n).map(|i| (i, 1)))
}

fn combinatorics(ev: &mut Evaluator, name: &str, n: i64, k: i64) -> Result<Value> {
    if name == "perm" {
        return product(ev, (n - k + 1..=n).map(|i| (i, 1)));
    }
    let k = k.min(n - k);
    product(ev, (1..=k).map(|i| (n - k + i, i)))
}

/// The product of num_i / den_i, exact while it fits, then approximate.
fn product(ev: &mut Evaluator, terms: impl Iterator<Item = (i64, i64)>) -> Result<Value> {
    let mut acc = Value::Num(Quantity::number(Decimal::ONE));
    for (a, b) in terms {
        let num_v = Value::Num(Quantity::number(Decimal::from(a)));
        acc = ev.binop(BinOp::Mul, acc, num_v)?;
        if b != 1 {
            let den = Value::Num(Quantity::number(Decimal::from(b)));
            acc = ev.binop(BinOp::Div, acc, den)?;
        }
    }
    Ok(acc)
}
