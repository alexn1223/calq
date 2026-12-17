//! Built-in functions. Arguments are evaluated here, so a function may also read a
//! bare name (a region such as `UA`) as an argument.

use crate::ast::{BinOp, Expr};
use crate::error::{CalqError, Result, did_you_mean};
use crate::eval::Evaluator;
use crate::num;
use crate::units;
use crate::value::{Quantity, Value};
use jiff::civil::{Date, Weekday};

pub const NAMES: &[&str] = &[
    "weekday",
    "days_in_month",
    "round",
    "abs",
    "min",
    "max",
    "workdays",
    "add_workdays",
    "is_workday",
    "holidays",
    "interest",
    "compound",
    "after_tax",
    "annuity",
    "diff_payment",
    "flat_payment",
];

pub fn call(ev: &mut Evaluator, name: &str, args: &[Expr]) -> Result<Value> {
    match name {
        "weekday" => {
            let d = one_date(ev, name, args)?;
            Ok(Value::Text(weekday_name(d.weekday()).to_string()))
        }
        "days_in_month" => {
            let d = one_date(ev, name, args)?;
            Ok(Value::Num(Quantity::number(d.days_in_month().into())))
        }
        "round" => {
            let (x, dp) = match args {
                [x] => (ev.eval(x)?, 0),
                [x, dp] => {
                    let dpv = ev.eval(dp)?;
                    let n = ev.plain_number(&dpv, "the number of decimals")?;
                    let dp = num::to_int(n)
                        .filter(|v| (0..=28).contains(v))
                        .ok_or_else(|| {
                            CalqError::new(
                                "the number of decimals must be a whole number from 0 to 28",
                            )
                        })?;
                    (ev.eval(x)?, dp as u32)
                }
                _ => return Err(arity(name, "round(x) or round(x, decimals)")),
            };
            if let Value::Approx(a) = &x {
                return round_approx(a, dp);
            }
            let mut q = ev.exact_quantity(&x)?;
            q.value = num::round(q.value, dp);
            Ok(Value::Num(q))
        }
        "abs" => {
            let [x] = args else {
                return Err(arity(name, "abs(x)"));
            };
            let v = ev.eval(x)?;
            if let Value::Approx(a) = v {
                return Ok(Value::Approx(crate::approx::Approx { v: a.v.abs(), ..a }));
            }
            let mut q = ev.as_quantity(&v)?.clone();
            q.value = q.value.abs();
            Ok(Value::Num(q))
        }
        "min" | "max" => {
            if args.is_empty() {
                return Err(arity(name, &format!("{name}(a, b, ...)")));
            }
            let mut best: Option<Quantity> = None;
            for a in args {
                let v = ev.eval(a)?;
                let q = ev.as_quantity(&v)?.clone();
                best = Some(match best {
                    None => q,
                    Some(b) => {
                        // Compare in b's unit: b - q.
                        let diff = units::arith(BinOp::Sub, &b, &q, &mut ev.notes)?;
                        let take_q = if name == "max" {
                            diff.value.is_sign_negative()
                        } else {
                            diff.value.is_sign_positive() && !diff.value.is_zero()
                        };
                        if take_q { q } else { b }
                    }
                });
            }
            Ok(Value::Num(best.expect("at least one argument")))
        }
        "workdays" | "add_workdays" | "is_workday" | "holidays" => {
            crate::calendar::call(ev, name, args)
        }
        n if crate::finance::NAMES.contains(&n) => crate::finance::call(ev, name, args),
        n if crate::math::NAMES.contains(&n) => crate::math::call(ev, name, args),
        n if crate::calculus::NAMES.contains(&n) => crate::calculus::call(ev, name, args),
        _ => Err(CalqError::new(format!("unknown function '{name}'"))
            .hint("call explain for the list of functions")
            .suggest(did_you_mean(name, &all_names()))),
    }
}

/// Every function name, for suggestions.
pub fn all_names() -> Vec<&'static str> {
    let mut v = NAMES.to_vec();
    v.extend_from_slice(crate::math::NAMES);
    v.extend_from_slice(crate::calculus::NAMES);
    v
}

pub fn arity(name: &str, usage: &str) -> CalqError {
    CalqError::new(format!("wrong number of arguments for {name}")).hint(format!("usage: {usage}"))
}

pub fn expect_date(ev: &Evaluator, v: Value, what: &str) -> Result<Date> {
    match v {
        Value::Date(d) => Ok(d),
        Value::Zoned(z) => Ok(z.date()),
        Value::Name(n) => Err(ev.unknown_name(&n)),
        other => Err(CalqError::new(format!(
            "{what} must be a date (YYYY-MM-DD), got {}",
            crate::render::kind_of(&other)
        ))),
    }
}

fn one_date(ev: &mut Evaluator, name: &str, args: &[Expr]) -> Result<Date> {
    let [x] = args else {
        return Err(arity(name, &format!("{name}(YYYY-MM-DD)")));
    };
    let v = ev.eval(x)?;
    expect_date(ev, v, "the argument")
}

pub fn weekday_name(w: Weekday) -> &'static str {
    match w {
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
        Weekday::Sunday => "Sunday",
    }
}

/// round() of an approximate value: exact when the error cannot move it across a rounding
/// boundary (round(sqrt(2), 6) = 1.414214), otherwise still approximate.
fn round_approx(a: &crate::approx::Approx, dp: u32) -> Result<Value> {
    let (x, err, unit) = crate::approx::in_display(a)?;
    let d = crate::approx::to_decimal(x)
        .ok_or_else(|| CalqError::new("the number is out of calq's exact range"))?;
    let r = num::round(d, dp);
    let rf = rust_decimal::prelude::ToPrimitive::to_f64(&r).unwrap_or(f64::NAN);
    let half = 0.5 * 10f64.powi(-(dp as i32));
    let display = (!unit.0.is_empty()).then_some(unit);
    if (x - rf).abs() + err < half * (1.0 - 1e-9) {
        return Ok(Value::Num(Quantity {
            value: r,
            dims: a.dims.clone(),
            display,
        }));
    }
    let factor = if a.display.is_some() { a.v / x } else { 1.0 };
    let factor = if factor.is_finite() && factor != 0.0 {
        factor
    } else {
        1.0
    };
    Ok(Value::Approx(crate::approx::Approx {
        v: rf * factor,
        err: (err + (x - rf).abs()) * factor.abs(),
        dims: a.dims.clone(),
        display: a.display.clone(),
    }))
}
