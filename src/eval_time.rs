//! Evaluation of time, date, range and conversion expressions.

use crate::ast::{BinOp, Expr, Target, UnitExpr};
use crate::error::{CalqError, Result};
use crate::eval::Evaluator;
use crate::num;
use crate::tz;
use crate::units;
use crate::value::{Dims, Quantity, Value};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{SignedDuration, Span, Unit, ZonedDateTime};
use rust_decimal::Decimal;

fn tz_source(ev: &mut Evaluator) {
    ev.notes
        .source(format!("tzdb {} (embedded)", jiff_tzdb::VERSION));
}

pub fn builtin_var(ev: &mut Evaluator, name: &str) -> Result<Value> {
    match name {
        "now" => {
            let z = ev.ctx.now.to_zoned_datetime(ev.ctx.local_zone.clone());
            ev.notes.assume(format!(
                "now is the current instant; the system time zone is {}",
                ev.ctx.local_zone_name
            ));
            Ok(Value::Zoned(z))
        }
        "today" => {
            let z = ev.ctx.now.to_zoned_datetime(ev.ctx.local_zone.clone());
            ev.notes.assume(format!(
                "today in the system time zone {}",
                ev.ctx.local_zone_name
            ));
            Ok(Value::Date(z.date()))
        }
        _ => Ok(crate::math::constant(name).unwrap_or_else(|| Value::Name(name.to_string()))),
    }
}

fn no_zone_error(what: &str) -> CalqError {
    CalqError::new(format!("which time zone is {what} in?")).hint(
        "write the zone after the time: 18:30 Kyiv -> UTC (cities, or IANA names like Europe/Kyiv)",
    )
}

pub fn eval_other(ev: &mut Evaluator, e: &Expr) -> Result<Value> {
    match e {
        Expr::Date(d) => Ok(Value::Date(*d)),
        Expr::Instant(ts) => Ok(Value::Zoned(ts.to_zoned_datetime(TimeZone::UTC))),
        Expr::Local {
            time,
            datetime,
            zone,
        } => {
            let dt = match (datetime, time) {
                (Some(dt), _) => Some(*dt),
                (None, Some(t)) => ev.on_date.map(|d| {
                    ev.on_used = true;
                    d.to_datetime(*t)
                }),
                _ => None,
            };
            match (zone, dt, time) {
                (Some(zname), Some(dt), _) => {
                    let zone = tz::resolve(zname)?;
                    tz_source(ev);
                    tz::localize(dt, &zone).map(Value::Zoned)
                }
                (Some(zname), None, Some(t)) => {
                    let zone = tz::resolve(zname)?;
                    tz_source(ev);
                    let today = ev.ctx.now.to_zoned_datetime(zone.tz.clone()).date();
                    ev.notes.assume(format!(
                        "date taken as today in {} ({today}); add 'on YYYY-MM-DD' for another day",
                        zone.name
                    ));
                    tz::localize(today.to_datetime(*t), &zone).map(Value::Zoned)
                }
                (None, Some(dt), _) => Ok(Value::DateTime(dt)),
                (None, None, Some(t)) => Ok(Value::Time(*t)),
                _ => Err(CalqError::new("empty time expression")),
            }
        }
        Expr::On { expr, date } => {
            let d = match ev.eval(date)? {
                Value::Date(d) => d,
                Value::Name(n) => return Err(ev.unknown_name(&n)),
                other => {
                    return Err(CalqError::new(format!(
                        "'on' needs a date, got {}",
                        crate::render::kind_of(&other)
                    ))
                    .hint("18:30 Kyiv -> UTC on 2026-03-29"));
                }
            };
            let saved = (ev.on_date.replace(d), ev.on_used);
            ev.on_used = false;
            let r = ev.eval(expr);
            let used = ev.on_used;
            (ev.on_date, ev.on_used) = (saved.0, saved.1 || used);
            if !used {
                return Err(CalqError::new(format!(
                    "'on {d}' has no effect here: it sets the day of a clock time without a date"
                ))
                .hint(format!(
                    "18:30 Kyiv -> UTC on {d}; for an exchange-rate date use @ {d}: 100 USD -> UAH @ {d}"
                )));
            }
            r
        }
        Expr::Range(a, b) => {
            let (va, vb) = (ev.eval(a)?, ev.eval(b)?);
            let da = crate::functions::expect_date(ev, va, "a range start")?;
            let db = crate::functions::expect_date(ev, vb, "a range end")?;
            Ok(Value::Range(da, db))
        }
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
    at: Option<&Expr>,
    via: Option<&str>,
) -> Result<Value> {
    if !matches!(v, Value::Num(_) | Value::Approx(_)) && (at.is_some() || via.is_some()) {
        return Err(CalqError::new(
            "'@ date' and 'via' set an exchange rate, but this is not money",
        )
        .hint("use them on currency conversions: 100 USD -> UAH @ 2026-03-01"));
    }
    match v {
        Value::Num(q) => {
            let unit = units::normalize_currencies(&target.unit, &mut ev.notes);
            let date = match at {
                Some(e) => {
                    let d = ev.eval(e)?;
                    Some(crate::functions::expect_date(ev, d, "a rate date")?)
                }
                None => None,
            };
            let via = via.map(crate::money::parse_source).transpose()?;
            crate::money::convert_quantity(&q, &unit, date, via, ev.ctx.rates, &mut ev.notes)
                .map(Value::Num)
        }
        Value::Approx(a) => {
            let unit = units::normalize_currencies(&target.unit, &mut ev.notes);
            let (_, target_dims) = units::factor_of(&unit)?;
            let money = a.dims.money_code().is_some() || target_dims.money_code().is_some();
            if !money {
                return crate::approx::convert_to(&a, &unit).map(Value::Approx);
            }
            // Money goes through the exact path; the relative error carries over.
            let (v, err, disp) = crate::approx::in_display(&a)?;
            let d = crate::approx::to_decimal(v)
                .ok_or_else(|| CalqError::new("money amount out of calq's exact range"))?;
            let q = crate::value::Quantity {
                value: d,
                dims: a.dims.clone(),
                display: Some(disp),
            };
            let date = match at {
                Some(e) => {
                    let d = ev.eval(e)?;
                    Some(crate::functions::expect_date(ev, d, "a rate date")?)
                }
                None => None,
            };
            let via = via.map(crate::money::parse_source).transpose()?;
            let out =
                crate::money::convert_quantity(&q, &unit, date, via, ev.ctx.rates, &mut ev.notes)?;
            let mut r = crate::approx::Approx::from_quantity(&out)?;
            if v != 0.0 {
                r.err += r.v.abs() * err / v.abs();
            }
            Ok(Value::Approx(r))
        }
        Value::Zoned(z) => {
            let zone = tz::resolve(&target.raw)?;
            tz_source(ev);
            let out = z.with_time_zone(zone.tz.clone());
            ev.notes
                .trace(format!("{} = {}", tz::describe(&z), tz::describe(&out)));
            Ok(Value::Zoned(out))
        }
        Value::Time(t) => Err(no_zone_error(&t.strftime("%H:%M").to_string())),
        Value::DateTime(dt) => Err(no_zone_error(&dt.strftime("%Y-%m-%d %H:%M").to_string())),
        Value::Interval { from, to } => interval_in(ev, from, to, target),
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

/// A time quantity as something jiff can add: calendar days for day/week units,
/// an exact duration otherwise.
pub enum Step {
    Calendar(Span),
    Exact(SignedDuration),
}

pub fn time_step(ev: &mut Evaluator, q: &Quantity) -> Result<Step> {
    if q.dims != Dims::base(2) {
        return Err(CalqError::new(format!(
            "cannot add {} to a date or time",
            q.dims.describe()
        ))
        .hint("add durations such as 3 h, 30 min, 2 days, 1 month"));
    }
    let calendar_unit = q.display.as_ref().and_then(|d| match d.0.as_slice() {
        [(n, 1)] if matches!(n.as_str(), "day" | "days" | "week" | "weeks") => Some(n.clone()),
        _ => None,
    });
    if let Some(unit) = calendar_unit {
        let n = num::to_int(q.value)
            .and_then(|i| i32::try_from(i).ok())
            .ok_or_else(|| {
                CalqError::new(format!(
                    "{} {unit} is not a whole number of days",
                    num::fmt(q.value)
                ))
                .hint("use hours for fractions")
            })?;
        let days = if unit.starts_with("week") { n * 7 } else { n };
        return Span::new()
            .try_days(days)
            .map(Step::Calendar)
            .map_err(|e| CalqError::new(e.to_string()));
    }
    let secs = units::value_in(q, &UnitExpr(vec![("s".into(), 1)]), &mut ev.notes)?;
    let whole = num::to_int(secs.trunc()).ok_or_else(|| CalqError::new("duration too large"))?;
    let nanos = num::to_int(num::round(
        num::mul(secs.fract(), Decimal::from(1_000_000_000))?,
        0,
    ))
    .unwrap_or(0);
    Ok(Step::Exact(SignedDuration::new(whole, nanos as i32)))
}

/// A duration as a quantity in the largest unit that keeps it whole: h, min or s.
fn duration_quantity(d: SignedDuration) -> Result<Value> {
    let secs =
        Decimal::from(d.as_secs()) + Decimal::from(d.subsec_nanos()) / Decimal::from(1_000_000_000);
    let (value, unit) = if d.subsec_nanos() == 0 && d.as_secs() % 3600 == 0 {
        (Decimal::from(d.as_secs() / 3600), "h")
    } else if d.subsec_nanos() == 0 && d.as_secs() % 60 == 0 {
        (Decimal::from(d.as_secs() / 60), "min")
    } else {
        (secs, "s")
    };
    Ok(Value::Num(Quantity {
        value,
        dims: Dims::base(2),
        display: Some(UnitExpr(vec![(unit.into(), 1)])),
    }))
}

fn zoned_step(
    ev: &mut Evaluator,
    z: &ZonedDateTime,
    step: Step,
    sub: bool,
) -> Result<ZonedDateTime> {
    match step {
        Step::Calendar(s) => zoned_calendar(ev, z, s, sub),
        Step::Exact(d) => if sub {
            z.checked_sub(d)
        } else {
            z.checked_add(d)
        }
        .map_err(|e| CalqError::new(e.to_string())),
    }
}

/// Calendar arithmetic on a zoned time: move the wall clock, then localise again, so a
/// result in a DST gap or fold is an error (not resolved silently), a clamped month end
/// warns, and a calendar day that is not 24 h is explained.
fn zoned_calendar(
    ev: &mut Evaluator,
    z: &ZonedDateTime,
    sp: Span,
    sub: bool,
) -> Result<ZonedDateTime> {
    let civil = z.datetime();
    let moved = if sub {
        civil.checked_sub(sp)
    } else {
        civil.checked_add(sp)
    }
    .map_err(|e| CalqError::new(e.to_string()))?;
    if (sp.get_months() != 0 || sp.get_years() != 0) && moved.day() != civil.day() {
        ev.notes.warn(format!(
            "day clamped from {} to {}: {}-{:02} has {} days",
            civil.day(),
            moved.day(),
            moved.year(),
            moved.month(),
            moved.date().days_in_month()
        ));
    }
    let zone = tz::Zone {
        tz: z.time_zone().clone(),
        name: tz::zone_name(z),
    };
    let out = tz::localize(moved, &zone)?;
    if out.offset() != z.offset() {
        let secs = out.duration_since(z).as_secs().abs();
        let days = (sp.get_days() as i64 + sp.get_weeks() as i64 * 7).abs();
        if days > 0 && secs != days * 86_400 {
            ev.notes.trace(format!(
                "{} calendar day(s) across a clock change = {} of elapsed time (use h for exact hours)",
                days,
                fmt_elapsed(secs)
            ));
        }
    }
    Ok(out)
}

fn fmt_elapsed(secs: i64) -> String {
    if secs % 3600 == 0 {
        format!("{} h", secs / 3600)
    } else {
        format!("{} min", secs / 60)
    }
}

pub fn binop_other(ev: &mut Evaluator, op: BinOp, a: Value, b: Value) -> Result<Value> {
    match (op, &a, &b) {
        (BinOp::Add | BinOp::Sub, Value::Zoned(z), Value::Num(q)) => {
            let step = time_step(ev, q)?;
            zoned_step(ev, z, step, op == BinOp::Sub).map(Value::Zoned)
        }
        (BinOp::Add, Value::Num(q), Value::Zoned(z)) => {
            let step = time_step(ev, q)?;
            zoned_step(ev, z, step, false).map(Value::Zoned)
        }
        (BinOp::Add | BinOp::Sub, Value::Zoned(z), Value::CalSpan(s)) => {
            zoned_calendar(ev, z, *s, op == BinOp::Sub).map(Value::Zoned)
        }
        (BinOp::Sub, Value::Zoned(x), Value::Zoned(y)) => duration_quantity(x.duration_since(y)),
        (BinOp::Add | BinOp::Sub, Value::Date(d), Value::CalSpan(sp)) => {
            date_span(ev, *d, *sp, op == BinOp::Sub)
        }
        (BinOp::Add, Value::CalSpan(sp), Value::Date(d)) => date_span(ev, *d, *sp, false),
        (BinOp::Add | BinOp::Sub, Value::Date(d), Value::Num(q)) => match time_step(ev, q)? {
            Step::Calendar(sp) => date_span(ev, *d, sp, op == BinOp::Sub),
            Step::Exact(_) => Err(CalqError::new(
                "cannot add hours or minutes to a date without a time",
            )
            .hint("give it a time and zone: 2026-12-15 09:00 Kyiv + 3 h")),
        },
        (BinOp::Sub, Value::Date(x), Value::Date(y)) => Ok(Value::Interval { from: *y, to: *x }),
        (_, Value::Time(_) | Value::DateTime(_), _)
        | (_, _, Value::Time(_) | Value::DateTime(_)) => Err(no_zone_error("this time")
            .hint("give times a zone before doing arithmetic: 2026-03-28 22:00 Kyiv + 6 h")),
        _ => Err(CalqError::new(format!(
            "cannot apply {} to {} and {}",
            op_symbol(op),
            crate::render::kind_of(&a),
            crate::render::kind_of(&b)
        ))),
    }
}

pub fn op_symbol(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Pow => "^",
    }
}

fn date_span(ev: &mut Evaluator, d: Date, sp: Span, sub: bool) -> Result<Value> {
    let r = if sub {
        d.checked_sub(sp)
    } else {
        d.checked_add(sp)
    }
    .map_err(|e| CalqError::new(e.to_string()))?;
    if (sp.get_months() != 0 || sp.get_years() != 0) && r.day() != d.day() {
        ev.notes.warn(format!(
            "day clamped from {} to {}: {}-{:02} has {} days",
            d.day(),
            r.day(),
            r.year(),
            r.month(),
            r.days_in_month()
        ));
    }
    Ok(Value::Date(r))
}

fn interval_in(ev: &mut Evaluator, from: Date, to: Date, target: &Target) -> Result<Value> {
    let unit = match target.raw.to_lowercase().as_str() {
        "day" | "days" => Some(Unit::Day),
        "week" | "weeks" => Some(Unit::Week),
        "month" | "months" => Some(Unit::Month),
        "year" | "years" => Some(Unit::Year),
        _ => None,
    };
    match unit {
        Some(u) => from
            .until((u, to))
            .map(Value::CalSpan)
            .map_err(|e| CalqError::new(e.to_string())),
        None => {
            let days = from
                .until(to)
                .map_err(|e| CalqError::new(e.to_string()))?
                .get_days();
            let q = Quantity {
                value: Decimal::from(days),
                dims: Dims::base(2),
                display: Some(UnitExpr(vec![("days".into(), 1)])),
            };
            units::convert_to(&q, &target.unit, &mut ev.notes).map(Value::Num)
        }
    }
}
