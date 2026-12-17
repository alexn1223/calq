mod common;
use common::*;

#[test]
fn exact_stays_exact() {
    assert_eq!(value("0.1 + 0.2"), "0.3");
    let a = ok("0.1 + 0.2");
    assert!(!a["text"].as_str().unwrap().starts_with('≈'));
}

#[test]
fn exact_overflow_becomes_approximate() {
    let a = ok("10^30");
    assert_eq!(a["value"], "1e30");
    assert!(a["text"].as_str().unwrap().starts_with("≈"));
    assert!(joined(&a, "assumptions").contains("approximate"));
    assert_eq!(value("1e30 / 1e29"), "10");
    assert_eq!(value("1e15 * 1e15"), "1e30");
}

#[test]
fn out_of_range_literals_are_approximate() {
    let a = ok("6.626e-34");
    assert_eq!(a["value"], "6.626e-34");
    assert!(joined(&a, "assumptions").contains("approximate"));
    assert_eq!(value("0.1^30"), "1e-30");
}

#[test]
fn money_stays_exact() {
    err("1e30 USD");
    err("1e20 USD * 1e20");
}

#[test]
fn approx_with_units_converts() {
    assert_eq!(value("1e30 m -> km"), "1e27 km");
}

#[test]
fn fractional_power() {
    let a = ok("2^0.5");
    assert!(
        a["text"].as_str().unwrap().starts_with("≈ 1.41421356237"),
        "{a}"
    );
    let e = err("(-8)^(1/3)");
    assert!(e["hint"].as_str().unwrap().contains("cbrt(-8)"));
}
