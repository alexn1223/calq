//! Checking a proposed ODE solution (Task 6).

use crate::ast::Expr;
use crate::error::{CalqError, Result};
use crate::eval::Evaluator;
use crate::value::Value;

pub fn check(_ev: &mut Evaluator, _args: &[Expr]) -> Result<Value> {
    Err(CalqError::new("check is not built yet"))
}
