mod common;
use calq::calendar::orthodox_easter;
use common::*;
use jiff::civil::date;

#[test]
fn orthodox_easter_dates() {
    assert_eq!(orthodox_easter(2026), date(2026, 4, 12));
    assert_eq!(orthodox_easter(2025), date(2025, 4, 20));
    assert_eq!(orthodox_easter(2027), date(2027, 5, 2));
    assert_eq!(orthodox_easter(2024), date(2024, 5, 5));
}

#[test]
fn ua_under_martial_law_counts_weekends_only() {
    let a = ok("workdays(UA, 2026-12-20..2027-01-10)");
    assert_eq!(a["value"], "15");
    assert!(joined(&a, "sources").contains("2136-IX"), "{a}");
    assert!(joined(&a, "warnings").contains("continues"), "{a}");
}

#[test]
fn ua_calendar_skips_article_73_holidays() {
    assert_eq!(value("workdays(UA_CAL, 2026-12-20..2027-01-10)"), "13");
}

#[test]
fn weekend_holiday_moves_to_monday_in_peacetime_calendar() {
    assert_eq!(value("is_workday(UA_CAL, 2026-03-09)"), "false");
    assert_eq!(value("is_workday(UA, 2026-03-09)"), "true");
}

#[test]
fn add_workdays_skips_holidays() {
    assert_eq!(value("add_workdays(UA_CAL, 2026-12-24, 5)"), "2027-01-04");
    assert_eq!(value("add_workdays(UA, 2026-12-24, 5)"), "2026-12-31");
    assert_eq!(value("add_workdays(UA, 2026-12-28, -1)"), "2026-12-25");
}

#[test]
fn other_countries_are_weekends_only_and_say_so() {
    let a = ok("workdays(DE, 2026-12-21..2026-12-27)");
    assert_eq!(a["value"], "5");
    assert!(joined(&a, "assumptions").contains("weekends only"), "{a}");
}

#[test]
fn holiday_list_for_2026() {
    let a = ok("holidays(UA_CAL, 2026)");
    let v = a["value"].as_str().unwrap();
    assert_eq!(v.split(", ").count(), 11, "{a}");
    assert!(v.contains("2026-04-12") && v.contains("2026-05-31"), "{a}");
}

#[test]
fn unknown_region_is_an_error() {
    let a = err("workdays(XX, 2026-01-01..2026-01-02)");
    assert!(a["error"].as_str().unwrap().contains("XX"), "{a}");
}

#[test]
fn before_2024_says_list_changes_are_not_modelled() {
    let a = ok("is_workday(UA_CAL, 2021-01-07)");
    assert!(joined(&a, "assumptions").contains("not modelled"), "{a}");
}

#[test]
fn workdays_as_a_unit_points_to_add_workdays() {
    let a = err("2026-12-15 + 5 workdays");
    assert!(a["hint"].as_str().unwrap().contains("add_workdays("), "{a}");
}
