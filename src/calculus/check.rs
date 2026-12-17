//! Checking a proposed solution: `check(y = C*e^(-2*x), y' = -2*y)`.
//!
//! The formula is substituted into the equation at sample points, with derivatives
//! taken numerically. Free constants (C, C1, A, k) are tried at several values, or
//! fitted to the initial conditions when they are given.

use super::ode::split_primes;
use super::{Code, compile, methods, short, walk};
use crate::ast::Expr;
use crate::error::{CalqError, Result};
use crate::eval::Evaluator;
use crate::value::Value;

const USAGE: &str = "check(y = C*e^(-2*x), y' = -2*y) or check(y = e^(-2*x), y' = -2*y, y(0) = 1)";
const POINTS: usize = 41;
const TRIES: [f64; 5] = [-2.0, -0.5, 0.7, 1.3, 3.0];
const MAX_COMBOS: usize = 125;

fn has_primes(e: &Expr) -> bool {
    let mut found = false;
    walk(e, &mut |x| {
        if let Expr::Var(n) | Expr::Call(n, _) = x {
            if split_primes(n).1 > 0 {
                found = true;
            }
        }
    });
    found
}

struct Condition {
    name: String,
    order: usize,
    at: f64,
    value: f64,
}

pub fn check(ev: &mut Evaluator, args: &[Expr]) -> Result<Value> {
    let mut formulas: Vec<(String, Expr)> = Vec::new();
    let mut equations: Vec<(Expr, Expr)> = Vec::new();
    let mut conds: Vec<Condition> = Vec::new();
    for a in args {
        let Expr::Equation(l, r) = a else {
            return Err(CalqError::new("every argument of check is an equation")
                .hint(format!("usage: {USAGE}")));
        };
        match l.as_ref() {
            Expr::Call(n, at) if at.len() == 1 && !has_primes(r) => {
                let (base, order) = split_primes(n);
                let t = ev.eval(&at[0])?;
                let v = ev.eval(r)?;
                conds.push(Condition {
                    name: base.to_string(),
                    order,
                    at: ev.plain_f64(&t, "an initial point")?.0,
                    value: ev.plain_f64(&v, "an initial value")?.0,
                });
            }
            _ if has_primes(l) || has_primes(r) => equations.push(((**l).clone(), (**r).clone())),
            Expr::Var(n) => formulas.push((n.clone(), (**r).clone())),
            _ => {
                return Err(CalqError::new(
                    "check takes explicit solutions only; this one is implicit",
                )
                .hint(
                    "solve it for the unknown first and write y = …, for example y = sqrt(C - x^2)",
                ));
            }
        }
    }
    if equations.is_empty() {
        return Err(
            CalqError::new("check needs the differential equation, like y' = -2*y")
                .hint(format!("usage: {USAGE}")),
        );
    }

    // Unknowns and the highest derivative of each that the equations use.
    let mut unknowns: Vec<(String, usize)> = Vec::new();
    for (l, r) in &equations {
        for side in [l, r] {
            walk(side, &mut |x| {
                if let Expr::Var(n) = x {
                    let (base, order) = split_primes(n);
                    if order > 0 {
                        match unknowns.iter_mut().find(|u| u.0 == base) {
                            Some(u) => u.1 = u.1.max(order),
                            None => unknowns.push((base.to_string(), order)),
                        }
                    }
                }
            });
        }
    }
    for (u, order) in &unknowns {
        if *order > 4 {
            return Err(CalqError::new("check supports derivatives up to the 4th"));
        }
        if !formulas.iter().any(|f| &f.0 == u) {
            return Err(CalqError::new(format!("no formula given for {u}"))
                .hint(format!("give one, like {u} = C*e^(-2*x)")));
        }
    }
    let is_unknown = |n: &str| unknowns.iter().any(|u| u.0 == n);
    for (name, _) in &formulas {
        if !is_unknown(name) {
            return Err(
                CalqError::new(format!("{name} = … is not an unknown of the equation")).hint(
                    "the formula is for the function whose derivatives appear in the equation",
                ),
            );
        }
    }

    // The variable: x or t, whichever appears and is not an unknown.
    let mut seen: Vec<String> = Vec::new();
    let mut note = |e: &Expr| {
        walk(e, &mut |x| {
            if let Expr::Var(n) = x {
                if !seen.contains(n) {
                    seen.push(n.clone());
                }
            }
        })
    };
    formulas.iter().for_each(|f| note(&f.1));
    equations.iter().for_each(|(l, r)| {
        note(l);
        note(r);
    });
    let candidates: Vec<&str> = ["x", "t"]
        .into_iter()
        .filter(|v| seen.iter().any(|s| s == v) && !is_unknown(v))
        .collect();
    let indep = match candidates.as_slice() {
        [] => "x".to_string(),
        [one] => one.to_string(),
        _ => {
            return Err(
                CalqError::new("both x and t appear; which is the variable?")
                    .hint("define the other one first: let t = 0"),
            );
        }
    };
    if ev.vars.contains_key(&indep) {
        return Err(CalqError::new(format!(
            "{indep} is defined with let, so it cannot be the variable"
        ))
        .hint("use a fresh name for the variable"));
    }

    // Free constants: every other undefined name.
    let mut constants: Vec<String> = Vec::new();
    for n in &seen {
        let (base, order) = split_primes(n);
        let known = is_unknown(base)
            || *n == indep
            || ev.vars.contains_key(n)
            || crate::math::CONSTANTS.contains(&n.as_str())
            || n == "inf";
        if order > 0 && !is_unknown(base) {
            return Err(CalqError::new(format!(
                "{n} has no equation and no formula"
            )));
        }
        if !known && !constants.contains(n) {
            constants.push(n.clone());
        }
    }

    // Compile: formulas over [x, constants…]; equations over [x, constants…, state…].
    let mut fslots: Vec<&str> = vec![indep.as_str()];
    fslots.extend(constants.iter().map(String::as_str));
    let mut fcode: Vec<(String, Code)> = Vec::new();
    for (u, f) in &formulas {
        if has_primes(f)
            || unknowns.iter().any(|(n, _)| {
                let mut uses = false;
                walk(f, &mut |x| uses |= matches!(x, Expr::Var(v) if v == n));
                uses
            })
        {
            return Err(
                CalqError::new("the formula refers to an unknown, so it is implicit")
                    .hint("write the unknown on the left only: y = …"),
            );
        }
        fcode.push((u.clone(), compile(ev, f, &fslots)?));
    }
    let mut state: Vec<String> = Vec::new();
    for (u, order) in &unknowns {
        for k in 0..=*order {
            state.push(format!("{u}{}", "'".repeat(k)));
        }
    }
    let mut eslots = fslots.clone();
    eslots.extend(state.iter().map(String::as_str));
    let mut ecode: Vec<(Code, Code)> = Vec::new();
    for (l, r) in &equations {
        ecode.push((compile(ev, l, &eslots)?, compile(ev, r, &eslots)?));
    }

    let problem = Problem {
        indep: &indep,
        constants: &constants,
        unknowns: &unknowns,
        fcode: &fcode,
        ecode: &ecode,
    };

    // Sample range: around the initial point, or around 0.
    let center = conds.first().map_or(0.0, |c| c.at);
    let xs: Vec<f64> = (0..POINTS)
        .map(|i| center - 2.0 + 4.0 * i as f64 / (POINTS - 1) as f64)
        .collect();

    // Constant sets: fitted to the conditions, or tried at several values.
    let sets: Vec<Vec<f64>> = if conds.is_empty() {
        if !constants.is_empty() {
            ev.notes.assume(format!(
                "constants {} tried at -2, -0.5, 0.7, 1.3 and 3",
                constants.join(", ")
            ));
        }
        combos(constants.len())
    } else {
        match fit(&problem, &conds) {
            Ok(c) => {
                if !constants.is_empty() {
                    ev.notes.trace(format!(
                        "constants fitted to the initial values: {}",
                        constants
                            .iter()
                            .zip(&c)
                            .map(|(n, v)| format!("{n} = {}", short(*v)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
                vec![c]
            }
            Err(reason) => {
                ev.notes.trace(reason);
                return Ok(Value::Bool(false));
            }
        }
    };

    let mut skipped = 0;
    let mut worst: f64 = 0.0;
    let mut checked = 0;
    for c in &sets {
        for &x in &xs {
            match problem.residual(x, c) {
                Ok(r) => {
                    checked += 1;
                    if r.fails() {
                        ev.notes.trace(format!(
                            "fails at {} = {}{}: left side {}, right side {}, residual {} (allowed ±{})",
                            indep,
                            short(x),
                            describe(&constants, c),
                            short(r.lhs),
                            short(r.rhs),
                            short(r.res),
                            crate::approx::fmt_err(r.allowed())
                        ));
                        return Ok(Value::Bool(false));
                    }
                    worst = worst.max(r.relative());
                }
                Err(_) => skipped += 1,
            }
        }
    }
    if checked < 10 * sets.len() {
        ev.notes.trace(format!(
            "only {checked} of {} sample points were defined; too few to check",
            checked + skipped
        ));
        return Ok(Value::Bool(false));
    }
    ev.notes.trace(format!(
        "checked {checked} points in {indep} = {}..{}: largest relative residual {}{}",
        short(xs[0]),
        short(xs[POINTS - 1]),
        crate::approx::fmt_err(worst),
        if skipped > 0 {
            format!("; {skipped} points skipped where the formula is undefined")
        } else {
            String::new()
        }
    ));
    Ok(Value::Bool(true))
}

fn describe(names: &[String], c: &[f64]) -> String {
    if names.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = names
        .iter()
        .zip(c)
        .map(|(n, v)| format!("{n} = {}", short(*v)))
        .collect();
    format!(" ({})", parts.join(", "))
}

/// Up to 125 combinations of the trial values.
fn combos(k: usize) -> Vec<Vec<f64>> {
    if k == 0 {
        return vec![vec![]];
    }
    let total = TRIES.len().pow(k.min(3) as u32).min(MAX_COMBOS);
    (0..total)
        .map(|i| {
            (0..k)
                .map(|j| TRIES[(i / TRIES.len().pow(j.min(2) as u32) + j) % TRIES.len()])
                .collect()
        })
        .collect()
}

struct Problem<'a> {
    indep: &'a str,
    constants: &'a [String],
    unknowns: &'a [(String, usize)],
    fcode: &'a [(String, Code)],
    ecode: &'a [(Code, Code)],
}

impl Problem<'_> {
    /// The k-th derivative of unknown `u` at x.
    fn value(&self, u: &str, k: usize, x: f64, c: &[f64]) -> Result<f64> {
        Ok(self.value_err(u, k, x, c)?.0)
    }

    /// The k-th derivative of unknown `u` at x, with its error bound.
    fn value_err(&self, u: &str, k: usize, x: f64, c: &[f64]) -> Result<(f64, f64)> {
        let code = &self.fcode.iter().find(|f| f.0 == u).expect("formula").1;
        if k == 0 {
            let mut env = Vec::with_capacity(c.len() + 1);
            env.push((x, 0.0));
            env.extend(c.iter().map(|v| (*v, 0.0)));
            let (v, e, _) = code.eval_err(&env)?;
            return Ok((v, e));
        }
        let f = |t: f64| {
            let mut env = Vec::with_capacity(c.len() + 1);
            env.push(t);
            env.extend_from_slice(c);
            code.eval(&env)
        };
        methods::derivative(&f, x, k as u32)
    }

    /// The worst equation at x: (|lhs - rhs|, its error bound, the size of its terms,
    /// lhs, rhs). The residual is judged against the error of computing it (rounding and
    /// derivative estimates), and against the size of the terms, not against 1 + |lhs|:
    /// that let y = 1e-7*x pass y' = -2y.
    fn residual(&self, x: f64, c: &[f64]) -> Result<Residual> {
        let mut env = vec![(x, 0.0)];
        env.extend(c.iter().map(|v| (*v, 0.0)));
        for (u, order) in self.unknowns {
            for k in 0..=*order {
                env.push(self.value_err(u, k, x, c)?);
            }
        }
        let mut worst: Option<Residual> = None;
        for (l, r) in self.ecode {
            let (lv, le, lm) = l.eval_err(&env)?;
            let (rv, re, rm) = r.eval_err(&env)?;
            let noise = le + re;
            if !noise.is_finite() {
                return Err(crate::error::CalqError::new("undefined"));
            }
            let res = Residual {
                res: (lv - rv).abs(),
                noise,
                mag: lm + rm,
                lhs: lv,
                rhs: rv,
            };
            if worst.as_ref().is_none_or(|w| res.excess() >= w.excess()) {
                worst = Some(res);
            }
        }
        Ok(worst.unwrap_or(Residual {
            res: 0.0,
            noise: 0.0,
            mag: 0.0,
            lhs: 0.0,
            rhs: 0.0,
        }))
    }
}

struct Residual {
    res: f64,
    noise: f64,
    mag: f64,
    lhs: f64,
    rhs: f64,
}

impl Residual {
    /// What is allowed: ten times the computed error, plus 1e-10 of the terms' size.
    fn allowed(&self) -> f64 {
        10.0 * self.noise + 1e-10 * self.mag
    }
    fn excess(&self) -> f64 {
        self.res - self.allowed()
    }
    fn fails(&self) -> bool {
        self.res > self.allowed()
    }
    fn relative(&self) -> f64 {
        if self.mag > 0.0 {
            self.res / self.mag
        } else {
            0.0
        }
    }
}

/// Constants that satisfy the initial conditions, by Newton's method; or the reason why
/// none were found.
fn fit(p: &Problem, conds: &[Condition]) -> std::result::Result<Vec<f64>, String> {
    let k = p.constants.len();
    let res = |c: &[f64]| -> Result<Vec<f64>> {
        conds
            .iter()
            .map(|cd| Ok(p.value(&cd.name, cd.order, cd.at, c)? - cd.value))
            .collect()
    };
    let describe_fail = |c: &[f64]| {
        let shown: Vec<String> = conds
            .iter()
            .map(|cd| {
                let got = p
                    .value(&cd.name, cd.order, cd.at, c)
                    .map_or("undefined".into(), short);
                format!(
                    "{}{}({}) = {got}, not {}",
                    cd.name,
                    "'".repeat(cd.order),
                    short(cd.at),
                    short(cd.value)
                )
            })
            .collect();
        format!(
            "the formula does not meet the initial values: {}",
            shown.join("; ")
        )
    };
    if conds
        .iter()
        .any(|cd| !p.unknowns.iter().any(|u| u.0 == cd.name))
    {
        return Err("an initial value names a function that is not an unknown".into());
    }
    if k == 0 {
        let r = res(&[]).map_err(|e| e.message)?;
        return if r.iter().all(|v| v.abs() <= 1e-9 * (1.0 + v.abs())) {
            Ok(vec![])
        } else {
            Err(describe_fail(&[]))
        };
    }
    for start in [1.0, -1.0, 0.5, 2.0] {
        let mut c = vec![start; k];
        for _ in 0..60 {
            let Ok(r) = res(&c) else { break };
            let scale: f64 = conds
                .iter()
                .map(|cd| 1.0 + cd.value.abs())
                .fold(0.0, f64::max);
            if r.iter().all(|v| v.abs() <= 1e-11 * scale) {
                return Ok(c);
            }
            // Jacobian by finite differences, solved by least squares (normal equations).
            let mut jac = vec![vec![0.0; k]; r.len()];
            for j in 0..k {
                let h = 1e-7 * (1.0 + c[j].abs());
                let mut cp = c.clone();
                cp[j] += h;
                let Ok(rp) = res(&cp) else { break };
                for i in 0..r.len() {
                    jac[i][j] = (rp[i] - r[i]) / h;
                }
            }
            let Some(step) = least_squares(&jac, &r) else {
                break;
            };
            for j in 0..k {
                c[j] -= step[j];
            }
        }
    }
    let _ = p.indep;
    Err(describe_fail(&vec![1.0; k]))
}

/// Solve min |J s - r| for s with the normal equations; None when singular.
fn least_squares(j: &[Vec<f64>], r: &[f64]) -> Option<Vec<f64>> {
    let k = j.first()?.len();
    let mut a = vec![vec![0.0; k + 1]; k];
    for p in 0..k {
        for q in 0..k {
            a[p][q] = j.iter().map(|row| row[p] * row[q]).sum();
        }
        a[p][k] = j.iter().zip(r).map(|(row, ri)| row[p] * ri).sum();
    }
    for col in 0..k {
        let piv = (col..k).max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))?;
        if a[piv][col].abs() < 1e-300 {
            return None;
        }
        a.swap(col, piv);
        let pivot_row = a[col].clone();
        for (row, line) in a.iter_mut().enumerate() {
            if row != col {
                let f = line[col] / pivot_row[col];
                for (x, p) in line.iter_mut().zip(&pivot_row).skip(col) {
                    *x -= f * p;
                }
            }
        }
    }
    Some((0..k).map(|i| a[i][k] / a[i][i]).collect())
}
