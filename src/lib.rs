//! calq: an exact real-world calculator for AI agents.
//!
//! The engine is free of I/O: the current time, the local zone and the rates all come
//! in through [`Ctx`].

pub mod answer;
pub mod approx;
pub mod ast;
pub mod calculus;
pub mod calendar;
pub mod error;
pub mod eval;
pub mod eval_time;
pub mod explain;
pub mod finance;
pub mod functions;
pub mod lex;
pub mod math;
pub mod mcp;
pub mod money;
pub mod num;
pub mod parse;
pub mod rates;
pub mod render;
pub mod tz;
pub mod units;
pub mod value;

use answer::{Answer, Notes};

pub struct Ctx<'r> {
    pub now: jiff::Timestamp,
    /// Used only when a query names no zone, and always recorded as an assumption.
    pub local_zone: jiff::tz::TimeZone,
    pub local_zone_name: String,
    pub rates: &'r dyn money::RateSource,
}

/// Evaluate a batch: one answer per statement, in order.
pub fn eval_query(query: &str, ctx: &Ctx) -> Vec<Answer> {
    let mut ev = eval::Evaluator::new(ctx);
    parse::parse_batch(query)
        .into_iter()
        .map(|stmt| {
            ev.notes = Notes::default();
            ev.on_date = None;
            let result = stmt
                .and_then(|s| ev.eval_stmt(&s))
                .and_then(|v| render::render(&v, &mut ev.notes));
            let notes = std::mem::take(&mut ev.notes);
            match result {
                Ok(r) => Answer::ok(r.value, r.text, r.kind, notes),
                Err(e) => Answer::err(e),
            }
        })
        .collect()
}
