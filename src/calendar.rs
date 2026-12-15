//! Working days and holidays (filled in by Task 5).

use crate::ast::Expr;
use crate::error::{CalqError, Result};
use crate::eval::Evaluator;
use crate::value::Value;

pub fn call(_ev: &mut Evaluator, name: &str, _args: &[Expr]) -> Result<Value> {
    Err(CalqError::new(format!("{name} is not available yet")))
}
