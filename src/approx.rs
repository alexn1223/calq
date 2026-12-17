//! Approximate numbers: a 64-bit float in base units with an estimated absolute error.
//!
//! Exact decimals stay in `Quantity`. A value becomes approximate when an inexact
//! function touches it (sqrt(2), sin, ln) or when exact arithmetic leaves the decimal
//! range. The error is propagated to first order, so the answer shows only the digits
//! the error supports: sin(pi) is "0 (±1e-16)", not 1.2246e-16.

use crate::answer::Notes;
use crate::ast::{BinOp, UnitExpr};
use crate::error::{CalqError, Result};
use crate::units;
use crate::value::{Dims, Quantity};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

#[derive(Debug, Clone, PartialEq)]
pub struct Approx {
    /// In base units (m, kg, s, B, currency).
    pub v: f64,
    /// Estimated absolute error, in base units.
    pub err: f64,
    pub dims: Dims,
    /// The unit to show it in, if known.
    pub display: Option<UnitExpr>,
}

/// Rounding error of one floating-point result. Below the normal range (about 2e-308)
/// the spacing of floats is fixed, so the error never drops under one subnormal step.
pub fn rounding(v: f64) -> f64 {
    (v.abs() * f64::EPSILON).max(SUBNORMAL_STEP)
}

/// The spacing of floats near zero (2^-1074).
pub const SUBNORMAL_STEP: f64 = 4.9e-324;

/// An error bound that is itself a finite number, or an error.
pub fn finite_err(err: f64) -> Result<f64> {
    if err.is_finite() {
        Ok(err)
    } else {
        Err(
            CalqError::new("the error of this result cannot be bounded in 64-bit floating point")
                .hint(
                    "the numbers involved are near the limits of floating point (1e-308 to 1e308)",
                ),
        )
    }
}

fn dec_f64(d: Decimal) -> f64 {
    d.to_f64().unwrap_or(f64::NAN)
}

/// The factor from `u` to base units, as a float.
fn factor(u: &UnitExpr) -> Result<f64> {
    let (f, _) = units::factor_of(u)?;
    Ok(dec_f64(f.num) / dec_f64(f.den))
}

pub fn too_large() -> CalqError {
    CalqError::new("number too large even for an approximate result (beyond 1e308)")
}

/// A finite float, or an error naming what went wrong.
pub fn finite(v: f64, what: &str) -> Result<f64> {
    if v.is_finite() {
        Ok(v)
    } else if v.is_nan() {
        Err(CalqError::new(format!("{what} is undefined here")))
    } else {
        Err(too_large())
    }
}

impl Approx {
    pub fn number(v: f64, err: f64) -> Approx {
        Approx {
            v,
            err,
            dims: Dims::none(),
            display: None,
        }
    }

    /// An exact quantity as an approximate one. Whole numbers below 2^53 convert exactly.
    pub fn from_quantity(q: &Quantity) -> Result<Approx> {
        if q.dims.base[3] != 0 {
            return Err(CalqError::new(
                "calq converts temperatures but does not do approximate arithmetic with them",
            )
            .hint("convert first: 72 degF -> degC"));
        }
        let x = dec_f64(q.value);
        let f = match &q.display {
            Some(u) => factor(u)?,
            None => 1.0,
        };
        let v = x * f;
        let exact_int = f == 1.0 && q.value.fract().is_zero() && x.abs() < 9.0e15;
        Ok(Approx {
            v,
            err: if exact_int { 0.0 } else { rounding(v) },
            dims: q.dims.clone(),
            display: q.display.clone(),
        })
    }

    /// A literal written in unit `u` that is out of the exact range.
    pub fn literal(x: f64, u: Option<&UnitExpr>) -> Result<Approx> {
        if x == 0.0 {
            return Err(CalqError::new(
                "this number is too small even for an approximate result (below about 5e-324)",
            )
            .hint("rescale the problem, for example work in smaller units"));
        }
        match u {
            None => Ok(Approx::number(x, rounding(x))),
            Some(u) => {
                let (_, dims) = units::factor_of(u)?;
                if dims.money_code().is_some() {
                    return Err(CalqError::new(
                        "money amounts must be exact: this one is outside calq's exact range",
                    )
                    .hint("calq keeps money exact up to about 7.9e28"));
                }
                if dims.base[3] != 0 {
                    return Err(CalqError::new("temperature out of range"));
                }
                let v = x * factor(u)?;
                Ok(Approx {
                    v,
                    err: rounding(v),
                    dims,
                    display: Some(u.clone()),
                })
            }
        }
    }

    pub fn is_plain(&self) -> bool {
        self.dims.is_none()
    }

    /// True when the value cannot be told apart from zero.
    pub fn maybe_zero(&self) -> bool {
        self.v.abs() <= self.err
    }
}

/// The display unit kept by a product or quotient: only when the other side is a plain
/// number (sqrt(2) * 3 m stays in m); otherwise base units.
fn keep_display(a: &Approx, b: &Approx, div: bool, dims: &Dims) -> Option<UnitExpr> {
    if dims.is_none() {
        return None;
    }
    if let Some(code) = dims.money_code() {
        return Some(UnitExpr(vec![(code.to_string(), 1)]));
    }
    if b.is_plain() {
        a.display.clone()
    } else if a.is_plain() && !div {
        b.display.clone()
    } else {
        None
    }
}

pub fn arith(op: BinOp, a: &Approx, b: &Approx, notes: &mut Notes) -> Result<Approx> {
    match op {
        BinOp::Add | BinOp::Sub => {
            if a.dims != b.dims {
                return Err(CalqError::new(format!(
                    "cannot add {} and {}",
                    a.dims.describe(),
                    b.dims.describe()
                )));
            }
            let v = if op == BinOp::Add {
                a.v + b.v
            } else {
                a.v - b.v
            };
            let v = finite(v, "the sum")?;
            let big = a.v.abs().max(b.v.abs());
            if v != 0.0 && v.abs() < 1e-8 * big && (a.err > 0.0 || b.err > 0.0) {
                notes.warn(
                    "digits lost to cancellation: two nearly equal approximate numbers were subtracted",
                );
            }
            Ok(Approx {
                v,
                err: finite_err(a.err + b.err + rounding(v))?,
                dims: a.dims.clone(),
                display: a.display.clone().or_else(|| b.display.clone()),
            })
        }
        BinOp::Mul => {
            let v = finite(a.v * b.v, "the product")?;
            let dims = a.dims.combine(&b.dims, 1);
            check_dims(&dims)?;
            Ok(Approx {
                v,
                err: finite_err(
                    a.v.abs() * b.err + b.v.abs() * a.err + a.err * b.err + rounding(v),
                )?,
                display: keep_display(a, b, false, &dims),
                dims,
            })
        }
        BinOp::Div => {
            if b.v == 0.0 {
                return Err(CalqError::new("division by zero"));
            }
            if b.maybe_zero() {
                return Err(CalqError::new(format!(
                    "division by a number that may be zero (≈0 ±{})",
                    fmt_err(b.err)
                ))
                .hint("the divisor is within its error of zero, so the result could be anything"));
            }
            let v = finite(a.v / b.v, "the quotient")?;
            let dims = a.dims.combine(&b.dims, -1);
            check_dims(&dims)?;
            Ok(Approx {
                v,
                err: finite_err((a.err + v.abs() * b.err) / (b.v.abs() - b.err) + rounding(v))?,
                display: keep_display(a, b, true, &dims),
                dims,
            })
        }
        BinOp::Pow => pow(a, b),
    }
}

fn check_dims(d: &Dims) -> Result<()> {
    if d.max_exponent() > 20 {
        return Err(CalqError::new("unit exponent too large (at most 20)"));
    }
    Ok(())
}

pub fn negative_base_error() -> CalqError {
    CalqError::new("a negative number has no real fractional power")
        .hint("for a real odd root use cbrt(-8) or root(-8, 3)")
}

/// a^b. A whole exponent with no error keeps units; a fractional one needs plain numbers.
pub fn pow(a: &Approx, b: &Approx) -> Result<Approx> {
    if !b.is_plain() {
        return Err(CalqError::new("an exponent must be a plain number"));
    }
    let whole = b.err == 0.0 && b.v.fract() == 0.0 && b.v.abs() <= 1000.0;
    if whole {
        let n = b.v as i32;
        if a.v == 0.0 && n < 0 {
            return Err(CalqError::new("division by zero"));
        }
        let v = finite(a.v.powi(n), "the power")?;
        let i = i8::try_from(n).map_err(|_| CalqError::new("exponent too large for a unit"));
        let dims = if a.is_plain() {
            Dims::none()
        } else {
            a.dims.pow(i?)
        };
        check_dims(&dims)?;
        // |n·a^(n-1)|·err written as |n·v|·(err/|a|), which does not overflow.
        let deriv = if n == 0 { 0.0 } else { f64::from(n) * v };
        let display = a
            .display
            .clone()
            .map(|d| UnitExpr(d.0.into_iter().map(|(name, e)| (name, e * n)).collect()));
        return Ok(Approx {
            v,
            err: finite_err(
                if a.v == 0.0 {
                    // (0 ± e)^n lies within e^n of 0.
                    if n > 0 { a.err.powi(n) } else { 0.0 }
                } else {
                    deriv.abs() * (a.err / a.v.abs())
                } + rounding(v),
            )?,
            dims,
            display: if a.is_plain() { None } else { display },
        });
    }
    if !a.is_plain() {
        return Err(
            CalqError::new("fractional powers of units are not supported")
                .hint("use sqrt or root for units whose exponents divide evenly: sqrt(16 m^2)"),
        );
    }
    if a.v < 0.0 {
        return Err(negative_base_error());
    }
    if a.v == 0.0 {
        if b.v > 0.0 {
            return Ok(Approx::number(0.0, 0.0));
        }
        return Err(CalqError::new("division by zero"));
    }
    let v = finite(a.v.powf(b.v), "the power")?;
    let err = (b.v * v).abs() * (a.err / a.v) + (v * a.v.ln()).abs() * b.err;
    Ok(Approx::number(v, finite_err(err + rounding(v))?))
}

/// The value with `digits` significant digits, trimmed, in plain or scientific form.
fn fmt_sig(v: f64, digits: usize) -> String {
    if v == 0.0 {
        return "0".into();
    }
    let s = format!("{:.*e}", digits.saturating_sub(1), v);
    let (mant, exp) = s.split_once('e').expect("float exponent");
    let exp: i32 = exp.parse().expect("exponent");
    let trim = |m: &str| -> String {
        if m.contains('.') {
            m.trim_end_matches('0').trim_end_matches('.').to_string()
        } else {
            m.to_string()
        }
    };
    if !(-6..15).contains(&exp) {
        return format!("{}e{exp}", trim(mant));
    }
    let rounded: f64 = s.parse().expect("float");
    let decimals = (digits as i32 - 1 - exp).max(0) as usize;
    trim(&format!("{rounded:.decimals$}"))
}

/// The error with one significant digit, rounded up so it never understates.
pub fn fmt_err(err: f64) -> String {
    if err == 0.0 {
        return "0".into();
    }
    let exp = err.log10().floor() as i32;
    let mut mant = (err / 10f64.powi(exp) * (1.0 - 1e-12)).ceil();
    let mut exp = exp;
    if mant >= 10.0 {
        mant = 1.0;
        exp += 1;
    }
    let mant = mant.max(1.0);
    format!("{mant}e{exp}")
}

/// Significant digits the error supports (1 to 15).
fn digits(v: f64, err: f64) -> usize {
    if err == 0.0 {
        return 15;
    }
    let d = (v.abs() / err).log10().floor();
    d.clamp(1.0, 15.0) as usize
}

/// `(value, text)` for a plain number or the number part of a quantity, in display units.
pub fn fmt_number(v: f64, err: f64) -> (String, String) {
    if v.abs() <= err {
        return ("0".into(), format!("≈ 0 (±{})", fmt_err(err)));
    }
    let s = fmt_sig(v, digits(v, err));
    (s.clone(), format!("≈ {s}"))
}

/// The value and error expressed in the display unit.
pub fn in_display(a: &Approx) -> Result<(f64, f64, UnitExpr)> {
    let u = a
        .display
        .clone()
        .unwrap_or_else(|| units::base_display(&a.dims));
    if u.0.is_empty() {
        return Ok((a.v, a.err, u));
    }
    let f = factor(&u)?;
    Ok((a.v / f, a.err / f, u))
}

pub fn convert_to(a: &Approx, target: &UnitExpr) -> Result<Approx> {
    let (_, dims) = units::factor_of(target)?;
    if dims != a.dims {
        return Err(CalqError::new(format!(
            "cannot convert {} to {}",
            a.dims.describe(),
            dims.describe()
        ))
        .hint("the target unit must measure the same thing"));
    }
    Ok(Approx {
        display: Some(target.clone()),
        ..a.clone()
    })
}

/// The float's own value as a decimal (to 28 decimal places), when it fits. No rounding
/// to 15 digits: floor(sqrt(2)*1e14) must see 141421356237309.5, not 141421356237310.
pub fn to_decimal(v: f64) -> Option<Decimal> {
    if !v.is_finite() || v.abs() > 7.9e28 {
        return None;
    }
    if v.abs() < 1e-28 {
        return Some(Decimal::ZERO);
    }
    Decimal::from_f64_retain(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_display_rounds_up() {
        assert_eq!(fmt_err(1.4e-12), "2e-12");
        assert_eq!(fmt_err(1e-12), "1e-12");
        assert_eq!(fmt_err(9.5e-3), "1e-2");
        assert_eq!(fmt_err(3.0), "3e0");
    }

    #[test]
    fn decimal_conversion_keeps_the_float() {
        let d = to_decimal(std::f64::consts::SQRT_2 * 1e14).unwrap();
        assert_eq!(d.floor().to_string(), "141421356237309");
        assert!(to_decimal(1.4e-17).unwrap() > Decimal::ZERO);
    }
}
