//! Units and quantity arithmetic.

use crate::answer::Notes;
use crate::ast::{BinOp, UnitExpr};
use crate::error::{CalqError, Result};
use crate::num;
use crate::value::Quantity;
use rust_decimal::Decimal;

pub fn quantity(_n: Decimal, u: &UnitExpr) -> Result<Quantity> {
    Err(CalqError::new(format!(
        "unknown unit '{}'",
        u.0.first().map(|p| p.0.as_str()).unwrap_or("")
    )))
}

pub fn arith(op: BinOp, x: &Quantity, y: &Quantity, notes: &mut Notes) -> Result<Quantity> {
    match op {
        BinOp::Add | BinOp::Sub => {
            if x.dims != y.dims {
                return Err(CalqError::new(format!(
                    "cannot add {} and {}",
                    x.dims.describe(),
                    y.dims.describe()
                )));
            }
            let value = if op == BinOp::Add {
                num::add(x.value, y.value)?
            } else {
                num::sub(x.value, y.value)?
            };
            Ok(Quantity {
                value,
                dims: x.dims.clone(),
                display: x.display.clone().or_else(|| y.display.clone()),
            })
        }
        BinOp::Mul => Ok(Quantity {
            value: num::mul(x.value, y.value)?,
            dims: x.dims.combine(&y.dims, 1),
            display: None,
        }),
        BinOp::Div => Ok(Quantity {
            value: num::div_exact(x.value, y.value, notes)?,
            dims: x.dims.combine(&y.dims, -1),
            display: None,
        }),
        BinOp::Pow => {
            if !y.dims.is_none() {
                return Err(CalqError::new("an exponent must be a plain number"));
            }
            let e = num::to_int(y.value).ok_or_else(|| {
                CalqError::new("only whole-number exponents are supported")
                    .hint("calq has no roots or fractional powers")
            })?;
            let value = num::pow_int(x.value, e, notes)?;
            let n = i8::try_from(e).map_err(|_| CalqError::new("exponent too large for a unit"))?;
            Ok(Quantity {
                value,
                dims: if x.dims.is_none() {
                    x.dims.clone()
                } else {
                    x.dims.pow(n)
                },
                display: None,
            })
        }
    }
}
