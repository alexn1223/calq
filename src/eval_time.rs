//! Evaluation of time, date, range and conversion expressions.

use crate::ast::{BinOp, Expr, Target};
use crate::error::{CalqError, Result};
use crate::eval::Evaluator;
use crate::units;
use crate::value::Value;

pub fn builtin_var(_ev: &mut Evaluator, name: &str) -> Result<Value> {
    Ok(Value::Name(name.to_string()))
}

pub fn eval_other(ev: &mut Evaluator, e: &Expr) -> Result<Value> {
    match e {
        Expr::Convert {
            expr,
            target,
            at,
            via,
        } => {
            let v = ev.eval(expr)?;
            convert(ev, v, target, at.as_deref(), via.as_deref())
        }
        _ => Err(CalqError::new(format!("not supported yet: {e:?}"))),
    }
}

fn convert(
    ev: &mut Evaluator,
    v: Value,
    target: &Target,
    _at: Option<&Expr>,
    _via: Option<&str>,
) -> Result<Value> {
    match v {
        Value::Num(q) => units::convert_to(&q, &target.unit, &mut ev.notes).map(Value::Num),
        Value::CalSpan(_) => Err(CalqError::new("months and years have no fixed length")
            .hint("use them on dates instead: 2026-01-31 + 1 month")),
        Value::Name(n) => Err(ev.unknown_name(&n)),
        other => Err(CalqError::new(format!(
            "cannot convert a {} to {}",
            crate::render::kind_of(&other),
            target.raw
        ))),
    }
}

pub fn binop_other(_ev: &mut Evaluator, op: BinOp, a: Value, b: Value) -> Result<Value> {
    Err(CalqError::new(format!(
        "cannot apply {op:?} to {} and {}",
        crate::render::kind_of(&a),
        crate::render::kind_of(&b)
    )))
}
