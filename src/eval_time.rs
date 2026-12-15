//! Evaluation of time, date, range and conversion expressions.

use crate::ast::{BinOp, Expr};
use crate::error::{CalqError, Result};
use crate::eval::Evaluator;
use crate::value::Value;

pub fn builtin_var(_ev: &mut Evaluator, name: &str) -> Result<Value> {
    Ok(Value::Name(name.to_string()))
}

pub fn eval_other(_ev: &mut Evaluator, e: &Expr) -> Result<Value> {
    Err(CalqError::new(format!("not supported yet: {e:?}")))
}

pub fn binop_other(_ev: &mut Evaluator, op: BinOp, a: Value, b: Value) -> Result<Value> {
    Err(CalqError::new(format!(
        "cannot apply {op:?} to {} and {}",
        crate::render::kind_of(&a),
        crate::render::kind_of(&b)
    )))
}
