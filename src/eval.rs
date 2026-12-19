//! Evaluator: turns statements into values, writing every step into `notes`.

use crate::Ctx;
use crate::answer::Notes;
use crate::approx::{self, Approx};
use crate::ast::{BinOp, Expr, Stmt};
use crate::error::{CalqError, Result, did_you_mean};
use crate::num;
use crate::value::{Quantity, Value};
use jiff::civil::Date;
use rust_decimal::Decimal;
use std::collections::HashMap;

pub const BUILTIN_NAMES: &[&str] = &["now", "today"];

pub struct Evaluator<'a, 'r> {
    pub ctx: &'a Ctx<'r>,
    pub vars: HashMap<String, Value>,
    pub notes: Notes,
    /// Set by `on DATE` while the expression it applies to is evaluated.
    pub on_date: Option<Date>,
    /// Whether a clock time actually took its day from `on_date`.
    pub on_used: bool,
}

impl<'a, 'r> Evaluator<'a, 'r> {
    pub fn new(ctx: &'a Ctx<'r>) -> Self {
        Evaluator {
            ctx,
            vars: HashMap::new(),
            notes: Notes::default(),
            on_date: None,
            on_used: false,
        }
    }

    pub fn eval_stmt(&mut self, stmt: &Stmt) -> Result<Value> {
        match stmt {
            Stmt::Let(name, e) => {
                if name.contains('\'') {
                    return Err(CalqError::new(format!("'{name}' cannot be a variable name"))
                        .hint("a name with ' means a derivative inside ode and check; pick a name without '"));
                }
                if crate::math::CONSTANTS.contains(&name.as_str()) {
                    return Err(CalqError::new(format!("'{name}' is a built-in constant"))
                        .hint("pick another name for your variable"));
                }
                let v = self.eval(e)?;
                self.check_known(&v)?;
                self.vars.insert(name.clone(), v.clone());
                Ok(v)
            }
            Stmt::Expr(e) => {
                let v = self.eval(e)?;
                self.check_known(&v)?;
                Ok(v)
            }
        }
    }

    pub fn unknown_name(&self, name: &str) -> CalqError {
        let mut candidates: Vec<&str> = self.vars.keys().map(String::as_str).collect();
        candidates.extend_from_slice(BUILTIN_NAMES);
        candidates.extend(crate::functions::all_names());
        candidates.extend_from_slice(crate::math::CONSTANTS);
        CalqError::new(format!("unknown name '{name}'"))
            .hint("not a variable, unit, zone or function; define it with: let name = value")
            .suggest(did_you_mean(name, &candidates))
    }

    fn check_known(&self, v: &Value) -> Result<()> {
        match v {
            Value::Name(n) => Err(self.unknown_name(n)),
            _ => Ok(()),
        }
    }

    pub fn eval(&mut self, e: &Expr) -> Result<Value> {
        match e {
            Expr::Num(n, None) => Ok(Value::Num(Quantity::number(*n))),
            Expr::ApproxNum(x, u) => {
                self.notes.assume(
                    "a number outside calq's exact range (about 1e-28 to 7.9e28) is kept approximate",
                );
                Approx::literal(*x, u.as_ref()).map(Value::Approx)
            }
            Expr::Num(n, Some(u)) => {
                if let [(name, 1)] = u.0.as_slice() {
                    if crate::units::CALENDAR_UNITS.contains(&name.as_str()) {
                        return calendar_span(*n, name);
                    }
                }
                let u = crate::units::normalize_currencies(u, &mut self.notes);
                crate::units::quantity(*n, &u).map(Value::Num)
            }
            Expr::Juxt(parts) => {
                let mut acc: Option<Value> = None;
                for p in parts {
                    let v = self.eval(p)?;
                    acc = Some(match acc {
                        None => v,
                        Some(a) => self.binop(BinOp::Add, a, v)?,
                    });
                }
                Ok(acc.expect("juxtaposition has parts"))
            }
            Expr::Var(name) => self.var(name),
            Expr::Neg(inner) => {
                // Flip the sign directly: -5 degC is a temperature, not 0 - 5 degC.
                let v = self.eval(inner)?;
                if let Value::Approx(a) = v {
                    return Ok(Value::Approx(Approx { v: -a.v, ..a }));
                }
                let q = self.as_quantity(&v)?;
                Ok(Value::Num(Quantity {
                    value: -q.value,
                    ..q.clone()
                }))
            }
            Expr::Bin(op, l, r) => {
                // `A + X%` and `A - X%` scale A.
                // `20% + 5%` is plain addition of two fractions.
                if let (BinOp::Add | BinOp::Sub, Expr::Percent(p), false) =
                    (op, r.as_ref(), matches!(l.as_ref(), Expr::Percent(_)))
                {
                    let a = self.eval(l)?;
                    let pv = self.eval(p)?;
                    let pct = self.plain_number(&pv, "a percentage")?;
                    let frac = num::div_exact(pct, Decimal::ONE_HUNDRED, &mut self.notes)?;
                    let factor = if *op == BinOp::Add {
                        num::add(Decimal::ONE, frac)?
                    } else {
                        num::sub(Decimal::ONE, frac)?
                    };
                    let sign = if *op == BinOp::Add { "+" } else { "-" };
                    let shown = self.short(&a);
                    self.notes.trace(format!(
                        "{shown} {sign} {}% = {shown} × {}",
                        num::fmt(pct),
                        num::fmt(factor)
                    ));
                    return self.binop(BinOp::Mul, a, Value::Num(Quantity::number(factor)));
                }
                let a = self.eval(l)?;
                let b = self.eval(r)?;
                self.binop(*op, a, b)
            }
            Expr::Percent(p) => {
                let v = self.eval(p)?;
                let pct = self.plain_number(&v, "a percentage")?;
                Ok(Value::Num(Quantity::number(num::div_exact(
                    pct,
                    Decimal::ONE_HUNDRED,
                    &mut self.notes,
                )?)))
            }
            Expr::PercentOf(p, of) => {
                let pv = self.eval(p)?;
                let pct = self.plain_number(&pv, "a percentage")?;
                let frac = num::div_exact(pct, Decimal::ONE_HUNDRED, &mut self.notes)?;
                let base = self.eval(of)?;
                self.notes.trace(format!(
                    "{}% of {} = {} × {}",
                    num::fmt(pct),
                    self.short(&base),
                    num::fmt(frac),
                    self.short(&base)
                ));
                self.binop(BinOp::Mul, Value::Num(Quantity::number(frac)), base)
            }
            Expr::Call(name, args) => crate::functions::call(self, name, args),
            Expr::Equation(..) => Err(CalqError::new(
                "an equation only makes sense inside solve, ode or check",
            )
            .hint(
                "solve(x^2 = 2, x); ode(y' = -2*y, y(0) = 1, y(3)); check(y = e^(-2*x), y' = -2*y)",
            )),
            Expr::Steps(..) => Err(CalqError::new(
                "a stepped range only makes sense as an ODE target",
            )
            .hint("ode(y' = -2*y, y(0) = 1, y(0..3 by 0.5))")),
            Expr::Fact(inner) => {
                crate::functions::call(self, "factorial", std::slice::from_ref(inner.as_ref()))
            }
            _ => crate::eval_time::eval_other(self, e),
        }
    }

    fn var(&mut self, name: &str) -> Result<Value> {
        if let Some(v) = self.vars.get(name) {
            return Ok(v.clone());
        }
        crate::eval_time::builtin_var(self, name)
    }

    /// (value, error) of a plain number, exact or approximate.
    pub fn plain_f64(&self, v: &Value, what: &str) -> Result<(f64, f64)> {
        match v {
            Value::Approx(a) if a.is_plain() => Ok((a.v, a.err)),
            Value::Approx(a) => Err(CalqError::new(format!(
                "{what} must be a plain number, got {}",
                a.dims.describe()
            ))),
            _ => {
                let q = self.as_quantity(v)?;
                if !q.dims.is_none() {
                    return Err(CalqError::new(format!(
                        "{what} must be a plain number, got {}",
                        q.dims.describe()
                    )));
                }
                let a = Approx::from_quantity(q)?;
                Ok((a.v, a.err))
            }
        }
    }

    /// An exact quantity; an approximate one is converted as the float it is.
    pub fn exact_quantity(&self, v: &Value) -> Result<Quantity> {
        if let Value::Approx(a) = v {
            let (x, _, unit) = approx::in_display(a)?;
            let d = approx::to_decimal(x)
                .ok_or_else(|| CalqError::new("the number is out of calq's exact range"))?;
            return Ok(Quantity {
                value: d,
                dims: a.dims.clone(),
                display: (!unit.0.is_empty()).then_some(unit),
            });
        }
        Ok(self.as_quantity(v)?.clone())
    }

    /// Any numeric value as an approximate one.
    pub fn to_approx(&self, v: &Value) -> Result<Approx> {
        match v {
            Value::Approx(a) => Ok(a.clone()),
            other => Approx::from_quantity(self.as_quantity(other)?),
        }
    }

    pub fn as_quantity<'v>(&self, v: &'v Value) -> Result<&'v Quantity> {
        match v {
            Value::Num(q) => Ok(q),
            Value::Approx(a) => Err(approx_not_exact(a)),
            Value::Name(n) => Err(self.unknown_name(n)),
            other => Err(CalqError::new(format!(
                "expected a number, got {}",
                crate::render::kind_of(other)
            ))),
        }
    }

    pub fn plain_number(&self, v: &Value, what: &str) -> Result<Decimal> {
        if let Value::Approx(a) = v {
            if !a.is_plain() {
                return Err(CalqError::new(format!(
                    "{what} must be a plain number, got {}",
                    a.dims.describe()
                )));
            }
            // Only a value that is certainly one whole number counts (an order, a count);
            // anything else would turn an approximation into a silently exact input.
            let n = a.v.round();
            if (a.v - n).abs() <= a.err && a.err < 0.25 && n.abs() < 9.0e15 {
                return approx::to_decimal(n).ok_or_else(|| {
                    CalqError::new(format!("{what} is outside calq's exact range"))
                });
            }
            return Err(approx_not_exact(a));
        }
        let q = self.as_quantity(v)?;
        if !q.dims.is_none() {
            return Err(CalqError::new(format!(
                "{what} must be a plain number, got {}",
                q.dims.describe()
            )));
        }
        Ok(q.value)
    }

    /// A compact rendering for trace lines.
    pub fn short(&self, v: &Value) -> String {
        crate::render::render(v, &mut Notes::default())
            .map(|r| r.value)
            .unwrap_or_else(|_| "?".into())
    }

    pub fn binop(&mut self, op: BinOp, a: Value, b: Value) -> Result<Value> {
        match (&a, &b) {
            (Value::Approx(_), Value::Num(_) | Value::Approx(_))
            | (Value::Num(_), Value::Approx(_)) => {
                let (x, y) = (self.to_approx(&a)?, self.to_approx(&b)?);
                approx::arith(op, &x, &y, &mut self.notes).map(Value::Approx)
            }
            (Value::Num(x), Value::Num(y)) => {
                let plain_pow = op == BinOp::Pow
                    && y.dims.is_none()
                    && num::to_int(y.value).is_none()
                    && x.dims.is_none();
                if plain_pow {
                    let (ax, ay) = (Approx::from_quantity(x)?, Approx::from_quantity(y)?);
                    return approx::pow(&ax, &ay).map(Value::Approx);
                }
                match crate::units::arith(op, x, y, &mut self.notes) {
                    Ok(q) => Ok(Value::Num(q)),
                    Err(e)
                        if e.out_of_range
                            && x.dims.money_code().is_none()
                            && y.dims.money_code().is_none() =>
                    {
                        self.notes.assume(
                            "the exact result left calq's exact range (about 1e-28 to 7.9e28), so it continued as approximate",
                        );
                        let (ax, ay) = (Approx::from_quantity(x)?, Approx::from_quantity(y)?);
                        approx::arith(op, &ax, &ay, &mut self.notes).map(Value::Approx)
                    }
                    Err(e) => Err(e),
                }
            }
            (Value::Name(n), _) | (_, Value::Name(n)) => Err(self.unknown_name(n)),
            _ => crate::eval_time::binop_other(self, op, a, b),
        }
    }
}

fn calendar_span(n: Decimal, unit: &str) -> Result<Value> {
    let count = num::to_int(n)
        .and_then(|i| i32::try_from(i).ok())
        .ok_or_else(|| {
            CalqError::new(format!("{unit} must be a whole number")).hint("use days for fractions")
        })?;
    let span = if unit.starts_with("month") {
        jiff::Span::new().try_months(count)
    } else {
        jiff::Span::new().try_years(count)
    };
    span.map(Value::CalSpan)
        .map_err(|e| CalqError::new(e.to_string()))
}

/// The error for an approximate value where only an exact one makes sense.
fn approx_not_exact(a: &Approx) -> CalqError {
    let (v, err, _) = approx::in_display(a).unwrap_or((a.v, a.err, Default::default()));
    CalqError::new(format!(
        "this needs an exact number, but this one is approximate (≈ {} ±{})",
        approx::fmt_number(v, err).0,
        approx::fmt_err(err)
    ))
    .hint("money, deposits, loans, dates and counts take exact numbers only; write the value out exactly if you know it")
}
