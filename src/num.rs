//! Exact decimal helpers. Every lossy step leaves a warning.

use crate::answer::Notes;
use crate::error::{CalqError, Result};
use rust_decimal::{Decimal, RoundingStrategy};

fn overflow() -> CalqError {
    CalqError::new("number too large")
        .hint("calq keeps up to 28 significant digits (about ±7.9e28)")
        .range()
}

pub fn add(a: Decimal, b: Decimal) -> Result<Decimal> {
    a.checked_add(b).ok_or_else(overflow)
}

pub fn sub(a: Decimal, b: Decimal) -> Result<Decimal> {
    a.checked_sub(b).ok_or_else(overflow)
}

fn underflow() -> CalqError {
    CalqError::new("result too small: it rounds to 0 at 28 decimal places")
        .hint("scale the units instead, for example work in mm or µm rather than km")
        .range()
}

pub fn mul(a: Decimal, b: Decimal) -> Result<Decimal> {
    let r = a.checked_mul(b).ok_or_else(overflow)?;
    if r.is_zero() && !a.is_zero() && !b.is_zero() {
        return Err(underflow());
    }
    Ok(r)
}

/// Division that warns when the result had to be rounded.
pub fn div_exact(a: Decimal, b: Decimal, notes: &mut Notes) -> Result<Decimal> {
    if b.is_zero() {
        return Err(CalqError::new("division by zero"));
    }
    let q = a.checked_div(b).ok_or_else(overflow)?;
    if q.is_zero() && !a.is_zero() {
        return Err(underflow());
    }
    // rust_decimal rounds only when the quotient needs more than its precision, and
    // multiplying back rounds too, so check the digit count instead.
    let digits = q.normalize().mantissa().unsigned_abs().to_string().len();
    if digits >= 28 {
        notes.warn("result rounded to 28 significant digits (the exact value does not end)");
    } else if q.scale() >= 28 && !num_mul_is(q, b, a) {
        notes.warn("result rounded to 28 decimal places");
    }
    Ok(q)
}

/// True when q * b gives back exactly a (no rounding happened).
fn num_mul_is(q: Decimal, b: Decimal, a: Decimal) -> bool {
    q.checked_mul(b).is_some_and(|p| p == a)
}

pub fn pow_int(base: Decimal, exp: i64, notes: &mut Notes) -> Result<Decimal> {
    if exp.unsigned_abs() > 1000 {
        return Err(CalqError::new("exponent too large")
            .hint("use exponents between -1000 and 1000")
            .range());
    }
    if base.is_zero() && exp < 0 {
        return Err(zero_negative_power());
    }
    let mut acc = Decimal::ONE;
    for _ in 0..exp.unsigned_abs() {
        acc = mul(acc, base)?;
    }
    if exp < 0 {
        div_exact(Decimal::ONE, acc, notes)
    } else {
        Ok(acc)
    }
}

pub fn to_int(d: Decimal) -> Option<i64> {
    if d.fract().is_zero() {
        d.trunc().to_string().parse().ok()
    } else {
        None
    }
}

pub fn round(d: Decimal, dp: u32) -> Decimal {
    d.round_dp_with_strategy(dp, RoundingStrategy::MidpointAwayFromZero)
}

/// Machine form: normalised, no exponent, no trailing zeros.
pub fn fmt(d: Decimal) -> String {
    let n = d.normalize();
    if n.is_zero() {
        "0".into()
    } else {
        n.to_string()
    }
}

/// Short human form for `text`: at most `dp` decimals.
pub fn fmt_short(d: Decimal, dp: u32) -> String {
    let r = round(d, dp);
    if r.is_zero() && !d.is_zero() {
        // Keep small values visible: 6 significant digits.
        let mut shown = d;
        let mut places = dp;
        while round(shown, places).is_zero() && places < 28 {
            places += 1;
        }
        shown = round(d, (places + 5).min(28));
        return fmt(shown);
    }
    fmt(r)
}

/// `4150` → `4,150.00` (minor = 2).
pub fn fmt_grouped(d: Decimal, minor: u32) -> String {
    let r = round(d, minor);
    let s = format!("{:.*}", minor as usize, r);
    let (sign, s) = s
        .strip_prefix('-')
        .map(|x| ("-", x))
        .unwrap_or(("", s.as_str()));
    let (int, frac) = s
        .split_once('.')
        .map(|(i, f)| (i, Some(f)))
        .unwrap_or((s, None));
    let mut grouped = String::new();
    for (i, ch) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    match frac {
        Some(f) => format!("{sign}{grouped}.{f}"),
        None => format!("{sign}{grouped}"),
    }
}

/// 0 to a negative power is 1/0.
pub fn zero_negative_power() -> CalqError {
    CalqError::new("division by zero: 0 to a negative power is 1/0")
        .hint("a negative power divides by the base, so the base must not be 0")
}
