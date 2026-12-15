mod common;
use calq::money::{FixedRates, Source};
use common::*;
use jiff::civil::date;
use rust_decimal::Decimal;
use serde_json::Value;
use std::str::FromStr;

fn d(s: &str) -> Decimal {
    Decimal::from_str(s).unwrap()
}

fn rates() -> FixedRates {
    FixedRates::empty()
        .with(Source::Nbu, "USD", date(2026, 3, 1), d("41.50"))
        .with(Source::Nbu, "EUR", date(2026, 3, 1), d("48.00"))
        .with(Source::Ecb, "USD", date(2026, 2, 27), d("1.1805"))
        .with(Source::Ecb, "PLN", date(2026, 2, 27), d("4.2243"))
}

fn one(q: &str) -> Value {
    let mut v = run_with(q, &rates());
    assert_eq!(v.len(), 1);
    v.remove(0)
}

fn good(q: &str) -> Value {
    let a = one(q);
    assert_eq!(a["ok"], true, "{a}");
    a
}

#[test]
fn usd_to_uah_on_a_date() {
    let a = good("100 USD -> UAH @ 2026-03-01");
    assert_eq!(a["value"], "4150 UAH");
    assert_eq!(a["text"], "4,150.00 UAH");
    assert!(joined(&a, "trace").contains("41.5"), "{a}");
    assert!(joined(&a, "sources").contains("NBU"), "{a}");
}

#[test]
fn ecb_uses_last_published_working_day() {
    let a = good("100 EUR -> PLN @ 2026-03-01 via ecb");
    assert_eq!(a["value"], "422.43 PLN");
    assert!(joined(&a, "trace").contains("2026-02-27"), "{a}");
}

#[test]
fn cross_rate_through_uah() {
    let a = good("100 USD -> EUR @ 2026-03-01 via nbu");
    let v = a["value"].as_str().unwrap();
    assert!(v.starts_with("86.4583333") && v.ends_with(" EUR"), "{a}");
    assert_eq!(a["text"], "86.46 EUR");
    assert_eq!(a["trace"].as_array().unwrap().len(), 2, "{a}");
}

#[test]
fn price_per_kg_in_another_currency() {
    let a = good("12.50 UAH/kg -> USD/kg @ 2026-03-01");
    assert!(
        a["value"].as_str().unwrap().starts_with("0.30120481"),
        "{a}"
    );
}

#[test]
fn adding_two_currencies_asks_to_convert_first() {
    let a = one("100 USD + 5 EUR");
    assert_eq!(a["ok"], false);
    assert!(
        a["error"].as_str().unwrap().contains("convert first"),
        "{a}"
    );
}

#[test]
fn lower_case_codes_are_read_as_iso() {
    let a = good("100 usd -> uah @ 2026-03-01");
    assert_eq!(a["value"], "4150 UAH");
    assert!(joined(&a, "assumptions").contains("USD"), "{a}");
}

#[test]
fn missing_rate_names_source_and_latest_date() {
    let a = one("100 USD -> UAH @ 2027-06-01");
    assert_eq!(a["ok"], false);
    assert!(a["error"].as_str().unwrap().contains("NBU"), "{a}");
    assert!(a["hint"].as_str().unwrap().contains("latest"), "{a}");
}

#[test]
fn no_date_means_latest_and_says_so() {
    let a = good("100 USD -> UAH");
    assert!(
        joined(&a, "assumptions").contains("latest available"),
        "{a}"
    );
}

#[test]
fn at_without_currency_is_an_error() {
    let a = one("5 km -> m @ 2026-03-01");
    assert_eq!(a["ok"], false, "{a}");
}

#[test]
fn unknown_source_suggests_known_ones() {
    let a = one("100 USD -> UAH via nbuu");
    assert_eq!(a["ok"], false);
    assert!(joined(&a, "suggestions").contains("nbu"), "{a}");
}

#[test]
fn non_uah_pair_uses_ecb_by_default() {
    // 100 / 1.1805, ECB's last rate on or before the date
    let a = good("100 USD -> EUR @ 2026-03-01");
    assert!(a["value"].as_str().unwrap().starts_with("84.7098"), "{a}");
    assert!(joined(&a, "sources").contains("ECB"), "{a}");
    assert!(joined(&a, "assumptions").contains("2026-02-27"), "{a}");
}

#[test]
fn ecb_cannot_price_uah() {
    let a = one("100 UAH -> EUR @ 2026-03-01 via ecb");
    assert_eq!(a["ok"], false);
    assert!(a["error"].as_str().unwrap().contains("UAH"), "{a}");
    assert!(a["hint"].as_str().unwrap().contains("NBU"), "{a}");
}

#[test]
fn dividing_by_a_rate_does_not_warn_about_rounding() {
    // 12.50 / 43.2081 does not terminate, so the division itself rounds.
    let r = FixedRates::empty().with(Source::Nbu, "USD", date(2026, 3, 1), d("43.2081"));
    let a = run_with("12.50 UAH/kg -> USD/kg @ 2026-03-01", &r).remove(0);
    assert_eq!(a["ok"], true, "{a}");
    assert_eq!(a["warnings"].as_array().unwrap().len(), 0, "{a}");
}
