mod common;
use common::*;

#[test]
fn month_end_clamps_with_warning() {
    let a = ok("2026-01-31 + 1 month");
    assert_eq!(a["value"], "2026-02-28");
    assert!(joined(&a, "warnings").contains("clamped"), "{a}");
}

#[test]
fn leap_day_plus_year_clamps() {
    let a = ok("2024-02-29 + 1 year");
    assert_eq!(a["value"], "2025-02-28");
    assert!(!a["warnings"].as_array().unwrap().is_empty(), "{a}");
}

#[test]
fn date_difference_is_an_interval_in_days() {
    let a = ok("2026-06-01 - 2026-03-15");
    assert_eq!(a["value"], "78 days");
    assert_eq!(a["type"], "interval");
}

#[test]
fn interval_in_weeks() {
    assert_eq!(value("2026-06-01 - 2026-03-15 in weeks"), "11 weeks 1 day");
}

#[test]
fn interval_in_months() {
    assert_eq!(value("2026-03-31 - 2026-01-31 in months"), "2 months");
}

#[test]
fn weekday_name() {
    assert_eq!(value("weekday(2026-12-25)"), "Friday");
}

#[test]
fn adding_days_to_a_date() {
    assert_eq!(value("2026-12-15 + 10 days"), "2026-12-25");
    assert_eq!(value("2026-12-15 - 2 weeks"), "2026-12-01");
}

#[test]
fn rounding_and_extremes() {
    assert_eq!(value("round(2.345, 2)"), "2.35");
    assert_eq!(value("max(3, 7, 5)"), "7");
    assert_eq!(value("min(3, 7, 5)"), "3");
    assert_eq!(value("abs(-4.5)"), "4.5");
}

#[test]
fn days_in_month_of_february() {
    assert_eq!(value("days_in_month(2028-02-10)"), "29");
}

#[test]
fn hours_cannot_be_added_to_a_bare_date() {
    let a = err("2026-12-15 + 3 h");
    assert!(a["hint"].as_str().unwrap().contains("Kyiv"), "{a}");
}

#[test]
fn round_keeps_the_unit() {
    assert_eq!(value("round(100 km/h -> m/s, 2)"), "27.78 m/s");
}
