//! Values to the answer's `value`, `text` and `type`.

use crate::error::{CalqError, Result};
use crate::num;
use crate::value::Value;

pub struct Rendered {
    pub value: String,
    pub text: String,
    pub kind: &'static str,
}

pub fn kind_of(v: &Value) -> &'static str {
    match v {
        Value::Num(q) if q.dims.is_none() => "number",
        Value::Num(q) if q.dims.money_code().is_some() => "money",
        Value::Num(_) => "quantity",
        Value::Date(_) => "date",
        Value::Time(_) => "time",
        Value::DateTime(_) => "datetime",
        Value::Zoned(_) => "instant",
        Value::Interval { .. } => "interval",
        Value::CalSpan(_) => "span",
        Value::Range(..) => "range",
        Value::List(_) => "list",
        Value::Bool(_) => "bool",
        Value::Name(_) => "name",
        Value::Text(_) => "text",
    }
}

pub fn render(v: &Value) -> Result<Rendered> {
    let kind = kind_of(v);
    match v {
        Value::Num(q) if q.dims.is_none() => Ok(Rendered {
            value: num::fmt(q.value),
            text: num::fmt_short(q.value, 10),
            kind,
        }),
        _ => Err(CalqError::new(format!("cannot show a {kind} yet"))),
    }
}
