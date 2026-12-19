//! Initial value problems: `ode(y' = -2*y, y(0) = 1, y(3))`.
//!
//! Higher-order equations and systems are reduced to a first-order system over the
//! state [t, y, y', …, z, z', …] and solved with Dormand–Prince 5(4). The error
//! estimate is the difference from a second run with 100× tighter tolerances.

use super::{Code, compile, short, walk};
use crate::approx::{self, Approx};
use crate::ast::Expr;
use crate::error::{CalqError, Result};
use crate::eval::Evaluator;
use crate::value::Value;

const USAGE: &str = "ode(y' = -2*y, y(0) = 1, y(3)); higher order: ode(y'' = -y, y(0) = 0, y'(0) = 1, y(5)); a table: y(0..3 by 0.5)";
const MAX_STEPS: usize = 1_000_000;
const TIME_LIMIT_SECS: u64 = 10;
const MAX_POINTS: usize = 10_000;

/// `y''` → ("y", 2).
pub fn split_primes(s: &str) -> (&str, usize) {
    let base = s.trim_end_matches('\'');
    (base, s.len() - base.len())
}

struct Unknown {
    name: String,
    order: usize,
    rhs: Expr,
}

enum Target {
    At(f64),
    Table(Vec<f64>),
}

/// The one free name in `exprs` that is not a state name or defined: the independent
/// variable. None when there is no such name (an autonomous system).
pub fn independent(ev: &Evaluator, exprs: &[&Expr], state: &[String]) -> Result<Option<String>> {
    let mut free: Vec<String> = Vec::new();
    for e in exprs {
        walk(e, &mut |x| {
            if let Expr::Var(n) = x {
                let known = state.contains(n)
                    || ev.vars.contains_key(n)
                    || crate::math::CONSTANTS.contains(&n.as_str())
                    || n == "now"
                    || n == "today";
                if !known && !free.contains(n) {
                    free.push(n.clone());
                }
            }
        });
    }
    match free.as_slice() {
        [] => Ok(None),
        [one] => Ok(Some(one.clone())),
        many => Err(CalqError::new(format!(
            "more than one free name in the equations: {}",
            many.join(", ")
        ))
        .hint("one of them is the variable (t or x); define the others first: let k = 0.5")),
    }
}

pub fn ode(ev: &mut Evaluator, args: &[Expr]) -> Result<Value> {
    let mut unknowns: Vec<Unknown> = Vec::new();
    let mut conds: Vec<(String, usize, f64, f64)> = Vec::new(); // name, order, t0, value
    let mut target: Option<(String, usize, &Expr)> = None;
    for a in args {
        match a {
            Expr::Equation(l, r) => match l.as_ref() {
                Expr::Var(n) if split_primes(n).1 > 0 => {
                    let (base, order) = split_primes(n);
                    if unknowns.iter().any(|u| u.name == base) {
                        return Err(CalqError::new(format!("{base} has two equations"))
                            .hint("give one equation per unknown, for its highest derivative"));
                    }
                    unknowns.push(Unknown {
                        name: base.to_string(),
                        order,
                        rhs: (**r).clone(),
                    });
                }
                Expr::Call(n, at) if at.len() == 1 => {
                    let (base, order) = split_primes(n);
                    let t0 = ev.eval(&at[0])?;
                    let t0 = ev.plain_f64(&t0, "an initial point")?.0;
                    let v = ev.eval(r)?;
                    let v = ev
                        .plain_f64(&v, "an initial value")
                        .map_err(|e| e.hint("calculus works on plain numbers"))?
                        .0;
                    conds.push((base.to_string(), order, t0, v));
                }
                _ => {
                    return Err(CalqError::new(
                        "each equation is y' = … or an initial value y(0) = …",
                    )
                    .hint(format!("usage: {USAGE}")));
                }
            },
            Expr::Call(n, at) if at.len() == 1 => {
                if target.is_some() {
                    return Err(CalqError::new("ode takes one target, like y(3)")
                        .hint("for several points use a table: y(0..3 by 0.5)"));
                }
                let (base, order) = split_primes(n);
                target = Some((base.to_string(), order, &at[0]));
            }
            _ => {
                return Err(
                    CalqError::new("unexpected argument to ode").hint(format!("usage: {USAGE}"))
                );
            }
        }
    }
    if unknowns.is_empty() {
        return Err(CalqError::new("ode needs an equation such as y' = -2*y")
            .hint(format!("usage: {USAGE}")));
    }
    let Some((tname, torder, texpr)) = target else {
        return Err(
            CalqError::new("ode needs a target: the value to find, like y(3)")
                .hint(format!("usage: {USAGE}")),
        );
    };

    // State layout: y, y', …, z, z', …
    let mut names: Vec<String> = Vec::new();
    let mut start: Vec<usize> = Vec::new();
    for u in &unknowns {
        start.push(names.len());
        for k in 0..u.order {
            names.push(format!("{}{}", u.name, "'".repeat(k)));
        }
    }
    let rhs_exprs: Vec<&Expr> = unknowns.iter().map(|u| &u.rhs).collect();
    let indep = independent(ev, &rhs_exprs, &names)?.unwrap_or_else(|| "t".to_string());

    // Initial values at one common point.
    let t0 = conds.first().map(|c| c.2).ok_or_else(|| {
        CalqError::new("ode needs initial values, like y(0) = 1").hint(format!("usage: {USAGE}"))
    })?;
    let mut y0 = vec![f64::NAN; names.len()];
    for (name, order, t, v) in &conds {
        if (t - t0).abs() > 1e-12 * (1.0 + t0.abs()) {
            return Err(
                CalqError::new("all initial values must be at the same point").hint(
                    "this is an initial value problem; boundary value problems are not supported",
                ),
            );
        }
        let Some(ui) = unknowns.iter().position(|u| &u.name == name) else {
            return Err(
                CalqError::new(format!("{name} has no equation")).hint(format!("usage: {USAGE}"))
            );
        };
        if *order >= unknowns[ui].order {
            return Err(CalqError::new(format!(
                "{name}{} is given by the equation, not as an initial value",
                "'".repeat(*order)
            ))
            .hint("give y, y', … up to one below the order of the equation"));
        }
        y0[start[ui] + order] = *v;
    }
    if let Some(i) = y0.iter().position(|v| v.is_nan()) {
        return Err(
            CalqError::new(format!("missing initial value {}({})", names[i], short(t0))).hint(
                "an equation of order n needs y, y', … up to the (n-1)th derivative at the start",
            ),
        );
    }

    // Compile the right-hand sides over [t, state…].
    let mut slots: Vec<&str> = vec![indep.as_str()];
    slots.extend(names.iter().map(String::as_str));
    let mut rhs: Vec<Code> = Vec::new();
    for u in &unknowns {
        rhs.push(compile(ev, &u.rhs, &slots)?);
    }
    let orders: Vec<usize> = unknowns.iter().map(|u| u.order).collect();
    let indep_name = indep.clone();
    let deriv = move |t: f64, s: &[f64], out: &mut [f64]| -> Result<()> {
        let mut env = Vec::with_capacity(s.len() + 1);
        env.push(t);
        env.extend_from_slice(s);
        for (ui, order) in orders.iter().enumerate() {
            let b = start[ui];
            for k in 0..order - 1 {
                out[b + k] = s[b + k + 1];
            }
            out[b + order - 1] = rhs[ui].eval(&env).map_err(|e| CalqError {
                message: format!("{} at {indep_name} = {}", e.message, short(t)),
                ..e
            })?;
        }
        Ok(())
    };

    // Which state value is asked for.
    let Some(ui) = unknowns.iter().position(|u| u.name == tname) else {
        return Err(CalqError::new(format!(
            "the target {tname} is not an unknown of the equations"
        ))
        .hint(format!("usage: {USAGE}")));
    };
    if torder >= unknowns[ui].order {
        return Err(CalqError::new(format!(
            "{tname}{} is not part of the state",
            "'".repeat(torder)
        ))
        .hint(format!(
            "ask for {tname} or a derivative below the order of its equation"
        )));
    }
    let idx = names
        .iter()
        .position(|n| *n == format!("{tname}{}", "'".repeat(torder)))
        .expect("target in state");

    let target = match texpr {
        Expr::Steps(a, b, s) => {
            let mut get = |e: &Expr, what: &str| -> Result<f64> {
                let v = ev.eval(e)?;
                Ok(ev.plain_f64(&v, what)?.0)
            };
            let (a, b, s) = (
                get(a, "the table start")?,
                get(b, "the table end")?,
                get(s, "the step")?,
            );
            if s <= 0.0 || b < a {
                return Err(
                    CalqError::new("a table is written from..to by step, with step > 0")
                        .hint("y(0..3 by 0.5)"),
                );
            }
            // Count in floating point first: (b - a) / s can be 1e300 or not finite.
            let count = ((b - a) / s + 1e-9).floor() + 1.0;
            if !count.is_finite() || count > MAX_POINTS as f64 {
                return Err(
                    CalqError::new(format!("a table has at most {MAX_POINTS} points"))
                        .hint("use a larger step"),
                );
            }
            let n = count as usize;
            Target::Table((0..n).map(|i| a + s * i as f64).collect())
        }
        e => {
            let v = ev.eval(e)?;
            Target::At(ev.plain_f64(&v, "the target point")?.0)
        }
    };
    let points = match &target {
        Target::At(t) => vec![*t],
        Target::Table(ts) => ts.clone(),
    };

    // One wall-clock limit for both runs, so an expensive right-hand side cannot hang.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(TIME_LIMIT_SECS);
    let (coarse, steps) = solve_at(&deriv, t0, &y0, &points, (1e-10, 1e-12), &indep, deadline)?;
    let (fine, _) = solve_at(&deriv, t0, &y0, &points, (1e-12, 1e-14), &indep, deadline)?;
    ev.notes.trace(format!(
        "Dormand–Prince 5(4) from {indep} = {}, {steps} steps; checked against a run with 100× tighter tolerance",
        short(t0)
    ));
    let pick = |i: usize| -> (f64, f64) {
        let v = coarse[i][idx];
        let err = (v - fine[i][idx]).abs() + 1e-13 * v.abs() + approx::rounding(v);
        (v, err)
    };
    let label = format!("{tname}{}", "'".repeat(torder));
    match target {
        Target::At(_) => {
            let (v, err) = pick(0);
            Ok(Value::Approx(Approx::number(v, err)))
        }
        Target::Table(ts) => {
            let mut worst: f64 = 0.0;
            let mut rows = Vec::new();
            for (i, t) in ts.iter().enumerate() {
                let (v, err) = pick(i);
                worst = worst.max(err);
                let shown = approx::fmt_number(v, err).0;
                rows.push(Value::Text(format!("{label}({}) = {shown}", short(*t))));
            }
            ev.notes.assume(format!(
                "approximate (64-bit floating point): estimated error at most ±{} per value",
                approx::fmt_err(worst)
            ));
            Ok(Value::List(rows))
        }
    }
}

// Dormand–Prince 5(4) tableau.
const C: [f64; 7] = [0.0, 1.0 / 5.0, 3.0 / 10.0, 4.0 / 5.0, 8.0 / 9.0, 1.0, 1.0];
const A: [[f64; 6]; 7] = [
    [0.0; 6],
    [1.0 / 5.0, 0.0, 0.0, 0.0, 0.0, 0.0],
    [3.0 / 40.0, 9.0 / 40.0, 0.0, 0.0, 0.0, 0.0],
    [44.0 / 45.0, -56.0 / 15.0, 32.0 / 9.0, 0.0, 0.0, 0.0],
    [
        19372.0 / 6561.0,
        -25360.0 / 2187.0,
        64448.0 / 6561.0,
        -212.0 / 729.0,
        0.0,
        0.0,
    ],
    [
        9017.0 / 3168.0,
        -355.0 / 33.0,
        46732.0 / 5247.0,
        49.0 / 176.0,
        -5103.0 / 18656.0,
        0.0,
    ],
    [
        35.0 / 384.0,
        0.0,
        500.0 / 1113.0,
        125.0 / 192.0,
        -2187.0 / 6784.0,
        11.0 / 84.0,
    ],
];
const B: [f64; 7] = [
    35.0 / 384.0,
    0.0,
    500.0 / 1113.0,
    125.0 / 192.0,
    -2187.0 / 6784.0,
    11.0 / 84.0,
    0.0,
];
const BS: [f64; 7] = [
    5179.0 / 57600.0,
    0.0,
    7571.0 / 16695.0,
    393.0 / 640.0,
    -92097.0 / 339200.0,
    187.0 / 2100.0,
    1.0 / 40.0,
];

type Deriv<'a> = &'a dyn Fn(f64, &[f64], &mut [f64]) -> Result<()>;

/// The state at each point (in any order), and the steps taken.
fn solve_at(
    f: Deriv,
    t0: f64,
    y0: &[f64],
    points: &[f64],
    (rtol, atol): (f64, f64),
    indep: &str,
    deadline: std::time::Instant,
) -> Result<(Vec<Vec<f64>>, usize)> {
    let mut out = vec![Vec::new(); points.len()];
    let mut steps = 0;
    // Forward points ascending, backward points descending, each in one sweep.
    for forward in [true, false] {
        let mut order: Vec<usize> = (0..points.len())
            .filter(|&i| {
                if forward {
                    points[i] >= t0
                } else {
                    points[i] < t0
                }
            })
            .collect();
        order.sort_by(|&a, &b| {
            let c = points[a].total_cmp(&points[b]);
            if forward { c } else { c.reverse() }
        });
        let (mut t, mut y) = (t0, y0.to_vec());
        for i in order {
            let span = Span {
                t0: t,
                t1: points[i],
                rtol,
                atol,
                deadline,
            };
            let (ty, n) = integrate(f, &y, &span, indep, MAX_STEPS.saturating_sub(steps))?;
            steps += n;
            t = points[i];
            y = ty;
            out[i] = y.clone();
        }
    }
    Ok((out, steps))
}

struct Span {
    deadline: std::time::Instant,
    t0: f64,
    t1: f64,
    rtol: f64,
    atol: f64,
}

fn integrate(
    f: Deriv,
    y0: &[f64],
    sp: &Span,
    indep: &str,
    budget: usize,
) -> Result<(Vec<f64>, usize)> {
    let n = y0.len();
    let (t0, t1) = (sp.t0, sp.t1);
    let span = t1 - t0;
    if span == 0.0 {
        return Ok((y0.to_vec(), 0));
    }
    let dir = span.signum();
    let mut t = t0;
    let mut y = y0.to_vec();
    let mut k = vec![vec![0.0; n]; 7];
    f(t, &y, &mut k[0])?;
    // The first step scales with the span; the error control shrinks it as needed.
    let mut h = dir * span.abs() * 1e-3;
    let hmin = 1e-12 * span.abs();
    let mut steps = 0;
    let mut tmp = vec![0.0; n];
    let mut ynew = vec![0.0; n];
    let blow_up = |t: f64| {
        CalqError::new(format!("the solution blows up near {indep} = {}", short(t)))
            .hint("it goes to infinity before the target; ask for a point before it")
    };
    while (t1 - t) * dir > 0.0 {
        if steps >= budget {
            // Either the interval is long for how fast the solution changes
            // (y'' = -y to t = 1e6 is 160,000 periods), or the problem is stiff.
            return Err(CalqError::new(format!(
                "more than {MAX_STEPS} steps needed before {indep} = {}: the interval is long for how fast the solution changes, or the problem is stiff",
                short(t1)
            ))
            .hint("ask for a nearer point; calq has no stiff solver"));
        }
        if steps % 1024 == 0 && std::time::Instant::now() > sp.deadline {
            return Err(CalqError::new(format!(
                "the solver stopped after {TIME_LIMIT_SECS} seconds at {indep} = {}",
                short(t)
            ))
            .hint("the equation is expensive to evaluate or the interval is long; ask for a nearer point"));
        }
        if (t + h - t1) * dir > 0.0 {
            h = t1 - t;
        }
        let mut failed = false;
        for s in 1..7 {
            for i in 0..n {
                let mut acc = y[i];
                for (j, kj) in k.iter().enumerate().take(s) {
                    acc += h * A[s][j] * kj[i];
                }
                tmp[i] = acc;
            }
            let (_, tail) = k.split_at_mut(s);
            if tmp.iter().any(|v| !v.is_finite()) || f(t + C[s] * h, &tmp, &mut tail[0]).is_err() {
                failed = true;
                break;
            }
        }
        let mut err2 = 0.0;
        if !failed {
            for i in 0..n {
                let mut hi = y[i];
                let mut lo = y[i];
                for s in 0..7 {
                    hi += h * B[s] * k[s][i];
                    lo += h * BS[s] * k[s][i];
                }
                ynew[i] = hi;
                let sc = sp.atol + sp.rtol * y[i].abs().max(hi.abs());
                err2 += ((hi - lo) / sc).powi(2);
            }
        }
        let err = (err2 / n as f64).sqrt();
        if failed || !err.is_finite() || ynew.iter().any(|v| !v.is_finite()) {
            h *= 0.25;
            if h.abs() < hmin {
                // Report the function's own error if it fails at the current point.
                f(t, &y, &mut tmp)?;
                return Err(blow_up(t));
            }
            continue;
        }
        steps += 1;
        if err <= 1.0 {
            t += h;
            std::mem::swap(&mut y, &mut ynew);
            // FSAL: the last stage is the derivative at the start of the next step.
            k.swap(0, 6);
        }
        let factor = if err == 0.0 {
            5.0
        } else {
            (0.9 * err.powf(-0.2)).clamp(0.2, 5.0)
        };
        h *= factor;
        // Only a step that was just rejected and still shrinks below the minimum means
        // the solution runs away; a small step that succeeded is fine.
        if err > 1.0 && h.abs() < hmin && (t1 - t) * dir > hmin {
            return Err(blow_up(t));
        }
    }
    Ok((y, steps))
}
