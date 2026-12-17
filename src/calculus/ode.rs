//! Numeric ODE solver (Task 5).

use crate::ast::Expr;
use crate::error::{CalqError, Result};
use crate::eval::Evaluator;
use crate::value::Value;

pub fn ode(_ev: &mut Evaluator, _args: &[Expr]) -> Result<Value> {
    Err(CalqError::new("ode is not built yet"))
}
