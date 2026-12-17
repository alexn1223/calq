//! Values to the answer's `value`, `text` and `type`.

use crate::answer::Notes;
use crate::approx;
use crate::error::{CalqError, Result};
use crate::num;
use crate::units;
use crate::value::{Quantity, Value};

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
        Value::Approx(a) if a.dims.is_none() => "number",
        Value::Approx(a) if a.dims.money_code().is_some() => "money",
        Value::Approx(_) => "quantity",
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

fn quantity(q: &Quantity, notes: &mut Notes) -> Result<(String, String)> {
    if let Some(u) = q.display.as_ref().filter(|u| crate::math::is_angle(u)) {
        let unit = units::unit_string(u);
        return Ok((
            format!("{} {unit}", num::fmt(q.value)),
            format!("{} {unit}", num::fmt_short(q.value, 10)),
        ));
    }
    if q.dims.is_none() {
        return Ok((num::fmt(q.value), num::fmt_short(q.value, 10)));
    }
    let display = q
        .display
        .clone()
        .unwrap_or_else(|| units::base_display(&q.dims));
    let v = units::value_in(q, &display, notes)?;
    let unit = units::unit_string(&display);
    let text = match q.dims.money_code() {
        Some(code) => format!("{} {code}", num::fmt_grouped(v, units::minor_digits(code))),
        None => format!("{} {unit}", num::fmt_short(v, 2)),
    };
    Ok((format!("{} {unit}", num::fmt(v)), text))
}

fn approx_quantity(a: &crate::approx::Approx, notes: &mut Notes) -> Result<(String, String)> {
    let (v, err, unit) = approx::in_display(a)?;
    notes.assume(format!(
        "approximate (64-bit floating point): estimated error ±{}",
        approx::fmt_err(err)
    ));
    let (value, text) = approx::fmt_number(v, err);
    if unit.0.is_empty() {
        return Ok((value, text));
    }
    let u = units::unit_string(&unit);
    if let Some(code) = a.dims.money_code() {
        // Group the digits the error supports; never print digits beyond them.
        let shown = if value.contains('e') {
            value.clone()
        } else {
            let d: rust_decimal::Decimal = value
                .parse()
                .map_err(|_| CalqError::new("money amount out of range"))?;
            let minor = units::minor_digits(code);
            let decimals = value.split_once('.').map_or(0, |(_, f)| f.len()) as u32;
            let dp = if err < 0.5 * 10f64.powi(-(minor as i32)) {
                minor
            } else {
                decimals.min(minor)
            };
            num::fmt_grouped(d, dp)
        };
        return Ok((format!("{value} {u}"), format!("≈ {shown} {code}")));
    }
    Ok((format!("{value} {u}"), format!("{text} {u}")))
}

fn span(s: &jiff::Span) -> String {
    let mut parts = Vec::new();
    let mut push = |n: i64, one: &str, many: &str| {
        if n != 0 {
            parts.push(format!("{n} {}", if n.abs() == 1 { one } else { many }));
        }
    };
    push(i64::from(s.get_years()), "year", "years");
    push(i64::from(s.get_months()), "month", "months");
    push(i64::from(s.get_weeks()), "week", "weeks");
    push(i64::from(s.get_days()), "day", "days");
    if parts.is_empty() {
        "0 days".into()
    } else {
        parts.join(" ")
    }
}

pub fn render(v: &Value, notes: &mut Notes) -> Result<Rendered> {
    let kind = kind_of(v);
    let (value, text) = match v {
        Value::Num(q) => quantity(q, notes)?,
        Value::Approx(a) => approx_quantity(a, notes)?,
        Value::CalSpan(s) => {
            let t = span(s);
            (t.clone(), t)
        }
        Value::Zoned(z) => (
            z.to_string(),
            format!("{} {}", z.strftime("%a"), crate::tz::describe(z)),
        ),
        Value::Date(d) => (d.to_string(), d.strftime("%a %Y-%m-%d").to_string()),
        Value::Time(t) => {
            let s = t.strftime("%H:%M").to_string();
            (s.clone(), s)
        }
        Value::Interval { from, to } => {
            let days = from.until(*to).map_err(|e| CalqError::new(e.to_string()))?;
            let t = span(&days);
            (t.clone(), format!("{t} (from {from} to {to})"))
        }
        Value::Text(t) => (t.clone(), t.clone()),
        Value::Range(a, b) => (format!("{a}..{b}"), format!("{a} to {b}")),
        Value::List(items) => {
            // Approximate items share one error line (the largest) and one ≈ mark.
            let mut vals = Vec::new();
            let mut worst: Option<f64> = None;
            for it in items {
                let mut scratch = Notes::default();
                vals.push(render(it, &mut scratch)?.value);
                if let Value::Approx(a) = it {
                    let (_, err, _) = approx::in_display(a)?;
                    worst = Some(worst.map_or(err, |w: f64| w.max(err)));
                }
                for s in scratch.assumptions {
                    if !s.starts_with("approximate (64-bit") {
                        notes.assume(s);
                    }
                }
                scratch.warnings.into_iter().for_each(|w| notes.warn(w));
                scratch.trace.into_iter().for_each(|t| notes.trace(t));
                scratch.sources.into_iter().for_each(|t| notes.source(t));
            }
            if let Some(err) = worst {
                notes.assume(format!(
                    "approximate (64-bit floating point): estimated error ±{} (the largest of the list)",
                    approx::fmt_err(err)
                ));
            }
            let joined = vals.join(", ");
            let text = if joined.is_empty() {
                "(none)".into()
            } else if worst.is_some() {
                format!("≈ {joined}")
            } else {
                joined.clone()
            };
            (joined, text)
        }
        Value::Bool(b) => (b.to_string(), b.to_string()),
        Value::DateTime(dt) => (dt.to_string(), dt.strftime("%a %Y-%m-%d %H:%M").to_string()),
        _ => return Err(CalqError::new(format!("cannot show a {kind} yet"))),
    };
    Ok(Rendered { value, text, kind })
}
