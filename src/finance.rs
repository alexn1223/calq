//! Interest, deposits and loans. Rates are fractions (`4.5%` = 0.045); amounts keep
//! their currency. Every result states its convention as an assumption.

use crate::ast::{Expr, UnitExpr};
use crate::error::{CalqError, Result};
use crate::eval::Evaluator;
use crate::functions::arity;
use crate::num;
use crate::units;
use crate::value::{Dims, Quantity, Value};
use jiff::civil::Date;
use rust_decimal::Decimal;

pub const NAMES: &[&str] = &[
    "interest",
    "compound",
    "after_tax",
    "annuity",
    "diff_payment",
    "flat_payment",
];

pub fn call(ev: &mut Evaluator, name: &str, args: &[Expr]) -> Result<Value> {
    match name {
        "interest" => interest(ev, args),
        "compound" => compound(ev, args),
        "after_tax" => after_tax(ev, args),
        "annuity" => annuity(ev, args),
        "diff_payment" => diff_payment(ev, args),
        "flat_payment" => flat_payment(ev, args),
        _ => unreachable!("finance::call with {name}"),
    }
}

// ---------- arguments ----------

fn amount(ev: &mut Evaluator, e: &Expr) -> Result<Quantity> {
    let v = ev.eval(e)?;
    let q = ev.as_quantity(&v)?.clone();
    if !q.dims.is_none() && q.dims.money_code().is_none() {
        return Err(CalqError::new(format!(
            "the amount must be money or a plain number, got {}",
            q.dims.describe()
        ))
        .hint("for example 5000 EUR"));
    }
    Ok(q)
}

/// A rate as a fraction. A plain number above 1 is almost always a percent written
/// without `%`, so it is refused rather than read as 1450%.
fn rate(ev: &mut Evaluator, e: &Expr, what: &str) -> Result<Decimal> {
    let v = ev.eval(e)?;
    let r = ev.plain_number(&v, what)?;
    if r.is_sign_negative() {
        return Err(CalqError::new(format!("{what} cannot be negative")));
    }
    if r > Decimal::ONE && !matches!(e, Expr::Percent(_)) {
        return Err(
            CalqError::new(format!("{what} {} is ambiguous", num::fmt(r)))
                .hint(format!("write it as a percent: {}%", num::fmt(r))),
        );
    }
    Ok(r)
}

fn pct(r: Decimal) -> String {
    format!("{}%", num::fmt(r * Decimal::ONE_HUNDRED))
}

fn whole(ev: &mut Evaluator, e: &Expr, what: &str) -> Result<i64> {
    let v = ev.eval(e)?;
    whole_of(ev, &v, what)
}

fn whole_of(ev: &Evaluator, v: &Value, what: &str) -> Result<i64> {
    let n = ev.plain_number(v, what)?;
    num::to_int(n)
        .filter(|n| *n >= 1)
        .ok_or_else(|| CalqError::new(format!("{what} must be a whole number from 1")))
}

/// A loan term in months: a plain whole number or `N months` / `N years`.
fn months(ev: &mut Evaluator, e: &Expr) -> Result<i64> {
    let v = ev.eval(e)?;
    if let Value::CalSpan(s) = &v {
        let m = i64::from(s.get_years()) * 12 + i64::from(s.get_months());
        if m >= 1 && s.get_days() == 0 && s.get_weeks() == 0 {
            return Ok(m);
        }
        return Err(CalqError::new(
            "the number of months must be a whole number from 1",
        ));
    }
    whole_of(ev, &v, "the number of months")
}

/// A deposit term as a fraction of a year, with how it was counted.
enum Term {
    /// `N days` over a day-count basis.
    Days(Decimal),
    /// Whole months or years.
    Months(i64),
    /// Two dates: actual days in each calendar year over that year's length.
    Dates(Date, Date),
}

fn term(ev: &mut Evaluator, e: &Expr) -> Result<Term> {
    let v = ev.eval(e)?;
    match v {
        Value::CalSpan(s) if s.get_days() == 0 && s.get_weeks() == 0 => {
            let m = i64::from(s.get_years()) * 12 + i64::from(s.get_months());
            if m < 1 {
                return Err(CalqError::new("the term must be positive"));
            }
            Ok(Term::Months(m))
        }
        Value::Num(q) if q.dims == Dims::base(2) => {
            let day = UnitExpr(vec![("day".into(), 1)]);
            let d = units::value_in(&q, &day, &mut ev.notes)?;
            if d <= Decimal::ZERO || !d.fract().is_zero() {
                return Err(CalqError::new(
                    "the term must be a whole number of days from 1",
                ));
            }
            Ok(Term::Days(d))
        }
        Value::Range(a, b) | Value::Interval { from: a, to: b } => {
            if b <= a {
                return Err(CalqError::new("the term must end after it starts"));
            }
            Ok(Term::Dates(a, b))
        }
        Value::Name(n) => Err(ev.unknown_name(&n)),
        _ => Err(CalqError::new("the term needs a unit")
            .hint("write 180 days, 12 months, 2 years, or a date range 2027-01-01..2027-07-01")),
    }
}

fn money(q: &Quantity, value: Decimal) -> Value {
    Value::Num(Quantity { value, ..q.clone() })
}

/// Short form for the trace: money to the minor unit, numbers to 10 decimals.
fn show(_ev: &Evaluator, q: &Quantity, value: Decimal) -> String {
    crate::render::render(&money(q, value), &mut crate::answer::Notes::default())
        .map(|r| r.text)
        .unwrap_or_else(|_| num::fmt(value))
}

/// Division for money: a quotient that does not end is cut at 28 digits, far below a
/// kopeck, so it is not worth a warning in the answer.
fn div(a: Decimal, b: Decimal) -> Result<Decimal> {
    num::div_exact(a, b, &mut crate::answer::Notes::default())
}

/// base^n for a whole n ≥ 0 by squaring (deposits compounded daily need n > 1000).
fn pow(base: Decimal, mut n: i64) -> Result<Decimal> {
    if n > 100_000 {
        return Err(CalqError::new("too many compounding periods").hint("at most 100000"));
    }
    let (mut acc, mut b) = (Decimal::ONE, base);
    while n > 0 {
        if n & 1 == 1 {
            acc = num::mul(acc, b)?;
        }
        n >>= 1;
        if n > 0 {
            b = num::mul(b, b)?;
        }
    }
    Ok(acc)
}

// ---------- deposits ----------

/// interest(amount, rate, term[, basis]): simple interest, no capitalisation.
fn interest(ev: &mut Evaluator, args: &[Expr]) -> Result<Value> {
    let usage = "interest(amount, rate%, term) or interest(amount, rate%, N days, basis)";
    let (p, r, t, basis) = match args {
        [p, r, t] => (p, r, t, None),
        [p, r, t, b] => (p, r, t, Some(b)),
        _ => return Err(arity("interest", usage)),
    };
    let p = amount(ev, p)?;
    let r = rate(ev, r, "the rate")?;
    let t = term(ev, t)?;
    let basis = match basis {
        None => None,
        Some(b) => {
            let n = whole(ev, b, "the day-count basis")?;
            if !matches!(n, 360 | 365 | 366) {
                return Err(CalqError::new(
                    "the day-count basis must be 360, 365 or 366",
                ));
            }
            Some(Decimal::from(n))
        }
    };
    let base = num::mul(p.value, r)?;
    let (value, how) = match t {
        Term::Days(d) => {
            let b = basis.unwrap_or(Decimal::from(365));
            ev.notes
                .assume(format!("simple interest, {} days a year", num::fmt(b)));
            let v = div(num::mul(base, d)?, b)?;
            (v, format!("{}/{}", num::fmt(d), num::fmt(b)))
        }
        Term::Months(m) => {
            if basis.is_some() {
                return Err(
                    CalqError::new("a day-count basis applies to a term in days")
                        .hint("interest(5000 EUR, 4%, 180 days, 360)"),
                );
            }
            ev.notes
                .assume("simple interest, a month is 1/12 of a year");
            let v = div(num::mul(base, Decimal::from(m))?, Decimal::from(12))?;
            (v, format!("{m}/12"))
        }
        Term::Dates(a, b) => {
            if basis.is_some() {
                return Err(
                    CalqError::new("with dates the basis is each year's actual length")
                        .hint("drop the basis, or give the term in days"),
                );
            }
            ev.notes.assume(
                "simple interest, actual/actual: days in each calendar year over that year's \
                 length; the first day counts, the last does not",
            );
            let mut frac = Decimal::ZERO;
            let mut parts = Vec::new();
            let mut cur = a;
            while cur < b {
                let next_year =
                    Date::new(cur.year() + 1, 1, 1).map_err(|e| CalqError::new(e.to_string()))?;
                let end = if next_year < b { next_year } else { b };
                let days = i64::from(
                    cur.until(end)
                        .map_err(|e| CalqError::new(e.to_string()))?
                        .get_days(),
                );
                let len = if cur.in_leap_year() { 366 } else { 365 };
                frac = num::add(frac, div(Decimal::from(days), Decimal::from(len))?)?;
                parts.push(format!("{days}/{len}"));
                cur = end;
            }
            (num::mul(base, frac)?, parts.join(" + "))
        }
    };
    ev.notes.trace(format!(
        "{} × {} × ({how}) = {}",
        show(ev, &p, p.value),
        pct(r),
        show(ev, &p, value)
    ));
    Ok(money(&p, value))
}

/// compound(amount, rate, term, n): interest earned when it is added to the deposit
/// n times a year.
fn compound(ev: &mut Evaluator, args: &[Expr]) -> Result<Value> {
    let [p, r, t, n] = args else {
        return Err(arity(
            "compound",
            "compound(amount, rate%, term, times_per_year)",
        ));
    };
    let p = amount(ev, p)?;
    let r = rate(ev, r, "the rate")?;
    let t = term(ev, t)?;
    let n = whole(ev, n, "the number of compoundings a year")?;
    // periods = n × years, which must come out whole.
    let periods = match t {
        Term::Months(m) if (n * m) % 12 == 0 => (n * m) / 12,
        Term::Days(d) if n == 365 => num::to_int(d).unwrap_or(0),
        Term::Months(m) => {
            return Err(CalqError::new(format!(
                "{m} months is not a whole number of periods at {n} a year"
            ))
            .hint("use a term that the compounding divides, e.g. 12 months with 4 a year"));
        }
        Term::Days(_) => {
            return Err(CalqError::new(
                "a term in days needs daily compounding to give whole periods",
            )
            .hint("use n = 365 with days, or a term in months"));
        }
        Term::Dates(..) => {
            return Err(CalqError::new(
                "compound needs whole periods: give the term in months, years or days",
            )
            .hint("compound(5000 EUR, 4%, 12 months, 12)"));
        }
    };
    let per = div(r, Decimal::from(n))?;
    let growth = pow(num::add(Decimal::ONE, per)?, periods)?;
    let total = num::mul(p.value, growth)?;
    let value = num::sub(total, p.value)?;
    ev.notes.assume(format!(
        "interest is added to the deposit {n} times a year at {}/{n} per period; no tax",
        pct(r)
    ));
    ev.notes.trace(format!(
        "{} × (1 + {}/{n})^{periods} = {}",
        show(ev, &p, p.value),
        pct(r),
        show(ev, &p, total)
    ));
    ev.notes.trace(format!(
        "interest = {} − {} = {}",
        show(ev, &p, total),
        show(ev, &p, p.value),
        show(ev, &p, value)
    ));
    Ok(money(&p, value))
}

/// after_tax(amount, rate1, rate2, ...): taxes on the same base add up.
fn after_tax(ev: &mut Evaluator, args: &[Expr]) -> Result<Value> {
    let [p, rates @ ..] = args else {
        return Err(arity("after_tax", "after_tax(amount, tax1%, tax2%, ...)"));
    };
    if rates.is_empty() {
        return Err(arity("after_tax", "after_tax(amount, tax1%, tax2%, ...)"));
    }
    let p = amount(ev, p)?;
    let mut total = Decimal::ZERO;
    let mut shown = Vec::new();
    for r in rates {
        let t = rate(ev, r, "a tax rate")?;
        total = num::add(total, t)?;
        shown.push(pct(t));
    }
    if total > Decimal::ONE {
        return Err(CalqError::new("taxes add up to more than 100%"));
    }
    let value = num::mul(p.value, num::sub(Decimal::ONE, total)?)?;
    ev.notes
        .assume("every tax is charged on the same amount, so the rates add up");
    ev.notes.trace(format!(
        "{} − ({}) = {} − {} = {}",
        show(ev, &p, p.value),
        shown.join(" + "),
        show(ev, &p, p.value),
        pct(total),
        show(ev, &p, value)
    ));
    Ok(money(&p, value))
}

// ---------- loans ----------

/// annuity(amount, annual_rate, months): equal monthly payment.
fn annuity(ev: &mut Evaluator, args: &[Expr]) -> Result<Value> {
    let [p, r, n] = args else {
        return Err(arity("annuity", "annuity(amount, annual_rate%, months)"));
    };
    let p = amount(ev, p)?;
    let r = rate(ev, r, "the annual rate")?;
    let n = months(ev, n)?;
    ev.notes.assume(format!(
        "equal monthly payments (annuity); monthly rate = {} / 12",
        pct(r)
    ));
    let value = if r.is_zero() {
        div(p.value, Decimal::from(n))?
    } else {
        let i = div(r, Decimal::from(12))?;
        let g = pow(num::add(Decimal::ONE, i)?, n)?;
        let top = num::mul(num::mul(p.value, i)?, g)?;
        div(top, num::sub(g, Decimal::ONE)?)?
    };
    ev.notes.trace(format!(
        "{} × i × (1+i)^{n} / ((1+i)^{n} − 1), i = {}/12 → {}",
        show(ev, &p, p.value),
        pct(r),
        show(ev, &p, value)
    ));
    Ok(money(&p, value))
}

/// diff_payment(amount, annual_rate, months, k): the k-th payment when the principal is
/// repaid in equal parts and interest is charged on what is left.
fn diff_payment(ev: &mut Evaluator, args: &[Expr]) -> Result<Value> {
    let [p, r, n, k] = args else {
        return Err(arity(
            "diff_payment",
            "diff_payment(amount, annual_rate%, months, k)",
        ));
    };
    let p = amount(ev, p)?;
    let r = rate(ev, r, "the annual rate")?;
    let n = months(ev, n)?;
    let k = whole(ev, k, "the payment number")?;
    if k > n {
        return Err(CalqError::new(format!(
            "the payment number must be from 1 to {n}"
        )));
    }
    ev.notes.assume(format!(
        "principal repaid in {n} equal parts; interest {}/12 a month on the balance",
        pct(r)
    ));
    let part = div(p.value, Decimal::from(n))?;
    let left = num::sub(p.value, num::mul(part, Decimal::from(k - 1))?)?;
    let int = div(num::mul(left, r)?, Decimal::from(12))?;
    let value = num::add(part, int)?;
    ev.notes.trace(format!(
        "payment {k}: {} + {} × {}/12 = {}",
        show(ev, &p, part),
        show(ev, &p, left),
        pct(r),
        show(ev, &p, value)
    ));
    Ok(money(&p, value))
}

/// flat_payment(amount, monthly_commission, months): amount / months plus a monthly
/// commission on the original amount (common for instalment plans and consumer loans).
fn flat_payment(ev: &mut Evaluator, args: &[Expr]) -> Result<Value> {
    let [p, c, n] = args else {
        return Err(arity(
            "flat_payment",
            "flat_payment(amount, monthly_commission%, months)",
        ));
    };
    let p = amount(ev, p)?;
    let c = rate(ev, c, "the monthly commission")?;
    let n = months(ev, n)?;
    ev.notes.assume(format!(
        "the commission {} is charged monthly on the original amount",
        pct(c)
    ));
    let part = div(p.value, Decimal::from(n))?;
    let fee = num::mul(p.value, c)?;
    let value = num::add(part, fee)?;
    ev.notes.trace(format!(
        "{} / {n} + {} × {} = {} + {} = {}",
        show(ev, &p, p.value),
        show(ev, &p, p.value),
        pct(c),
        show(ev, &p, part),
        show(ev, &p, fee),
        show(ev, &p, value)
    ));
    Ok(money(&p, value))
}
