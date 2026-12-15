//! Built-in functions.

use crate::ast::Expr;
use crate::error::{CalqError, Result, did_you_mean};
use crate::eval::Evaluator;
use crate::value::Value;

pub const NAMES: &[&str] = &[];

pub fn call(_ev: &mut Evaluator, name: &str, _args: &[Expr]) -> Result<Value> {
    Err(CalqError::new(format!("unknown function '{name}'"))
        .hint("call explain for the list of functions")
        .suggest(did_you_mean(name, NAMES)))
}
