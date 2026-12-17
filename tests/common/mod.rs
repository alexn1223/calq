#![allow(dead_code)]
use calq::Ctx;
use calq::money::FixedRates;
use serde_json::Value;

pub const NOW: &str = "2026-12-15T12:00:00Z";

pub fn run_with(q: &str, rates: &FixedRates) -> Vec<Value> {
    let tz = jiff::tz::TimeZone::get("Europe/Kyiv").unwrap();
    let ctx = Ctx {
        now: NOW.parse().unwrap(),
        local_zone: tz,
        local_zone_name: "Europe/Kyiv".to_string(),
        rates,
    };
    calq::eval_query(q, &ctx)
        .into_iter()
        .map(|a| serde_json::to_value(a).unwrap())
        .collect()
}

pub fn run(q: &str) -> Vec<Value> {
    run_with(q, &FixedRates::empty())
}

/// Single-statement query that must succeed; returns the answer object.
pub fn ok(q: &str) -> Value {
    let mut v = run(q);
    assert_eq!(v.len(), 1, "expected one answer for {q:?}, got {v:?}");
    let a = v.remove(0);
    assert_eq!(a["ok"], true, "expected ok for {q:?}, got {a}");
    a
}

/// Single-statement query that must fail; returns the answer object.
pub fn err(q: &str) -> Value {
    let mut v = run(q);
    assert_eq!(v.len(), 1, "expected one answer for {q:?}, got {v:?}");
    let a = v.remove(0);
    assert_eq!(a["ok"], false, "expected error for {q:?}, got {a}");
    a
}

pub fn value(q: &str) -> String {
    ok(q)["value"].as_str().unwrap().to_string()
}

pub fn joined(a: &Value, field: &str) -> String {
    a[field]
        .as_array()
        .map(|xs| {
            xs.iter()
                .map(|x| x.as_str().unwrap_or("").to_string())
                .collect::<Vec<_>>()
                .join(" | ")
        })
        .unwrap_or_default()
}

/// The estimated error from the "approximate ... ±x" assumption.
pub fn reported_err(a: &Value) -> f64 {
    let s = joined(a, "assumptions");
    let i = s.find('±').expect("an approximate result states its error");
    s[i + '±'.len_utf8()..]
        .split([' ', '|', ')'])
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

/// An approximate answer within its stated error of the truth, plus half a unit in the
/// last digit the error lets the display show (derived from the error, not from the
/// trimmed text, so "2" does not get ±0.5).
pub fn check_num(q: &str, truth: f64) {
    let a = ok(q);
    let v: f64 = a["value"].as_str().unwrap().parse().unwrap();
    let err = reported_err(&a);
    let tol = err + display_half_digit(v, err) + 1e-300;
    assert!(
        (v - truth).abs() <= tol,
        "{q}: got {v} ±{err}, truth {truth}, off by {}",
        (v - truth).abs()
    );
}

/// Half a unit in the last significant digit shown for `v` with error `err`.
pub fn display_half_digit(v: f64, err: f64) -> f64 {
    if v == 0.0 || v.abs() <= err {
        return 0.0;
    }
    let digits = if err == 0.0 {
        15.0
    } else {
        (v.abs() / err).log10().floor().clamp(1.0, 15.0)
    };
    0.5 * 10f64.powf(v.abs().log10().floor() - digits + 1.0)
}

pub fn list_len(q: &str) -> usize {
    let a = ok(q);
    assert_eq!(a["type"], "list", "{a}");
    a["value"].as_str().unwrap().split(", ").count()
}

/// Half a unit in the last digit shown: the display rounds to the digits the error supports.
pub fn half_last_digit(s: &str) -> f64 {
    let (mant, exp) = match s.split_once('e') {
        Some((m, e)) => (m, e.parse::<i32>().unwrap()),
        None => (s, 0),
    };
    let decimals = mant.split_once('.').map_or(0, |(_, f)| f.len()) as i32;
    0.5 * 10f64.powi(exp - decimals)
}
