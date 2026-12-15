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
