mod common;
use common::*;

#[test]
fn precedence() {
    let a = ok("2 + 2 * 3");
    assert_eq!(a["value"], "8");
    assert_eq!(a["type"], "number");
}

#[test]
fn percent_of() {
    assert_eq!(value("20% of 1500"), "300");
}

#[test]
fn percent_add_traced() {
    let a = ok("1500 + 20%");
    assert_eq!(a["value"], "1800");
    assert!(joined(&a, "trace").contains("1500 × 1.2"), "{a}");
}

#[test]
fn exact_division_has_no_warning() {
    let a = ok("10 / 4");
    assert_eq!(a["value"], "2.5");
    assert_eq!(a["warnings"].as_array().unwrap().len(), 0);
}

#[test]
fn inexact_division_warns() {
    let a = ok("10 / 3");
    assert!(
        a["value"]
            .as_str()
            .unwrap()
            .starts_with("3.333333333333333333333333333"),
        "{a}"
    );
    assert!(joined(&a, "warnings").contains("rounded"), "{a}");
}

#[test]
fn power_and_unary() {
    assert_eq!(value("2 ^ 10"), "1024");
    assert_eq!(value("-3 + 1"), "-2");
}

#[test]
fn let_binds_across_batch() {
    let v = run("let x = 5; x * 2");
    assert_eq!(v.len(), 2);
    assert_eq!(v[1]["value"], "10");
}

#[test]
fn division_by_zero() {
    let a = err("1 / 0");
    assert!(a["error"].as_str().unwrap().contains("division by zero"));
}

#[test]
fn locale_comma_number_is_rejected_with_suggestion() {
    let a = err("1,500.50 + 1");
    assert!(joined(&a, "suggestions").contains("1500.50"), "{a}");
}

#[test]
fn space_grouped_number_is_rejected() {
    err("1 500 + 1");
}

#[test]
fn failing_line_does_not_sink_batch() {
    let v = run("1 + 1; foo + 1; 2 + 2");
    assert_eq!(v.len(), 3);
    assert_eq!(v[0]["ok"], true);
    assert_eq!(v[1]["ok"], false);
    assert!(v[1]["error"].as_str().unwrap().contains("foo"));
    assert_eq!(v[2]["value"], "4");
}

#[test]
fn scientific_notation_is_exact() {
    assert_eq!(value("1e6 * 2"), "2000000");
    assert_eq!(value("2.5E-3 * 4"), "0.01");
}

#[test]
fn currency_symbols_point_to_iso_codes() {
    let a = err("100$ -> UAH");
    assert!(a["hint"].as_str().unwrap().contains("100 USD"), "{a}");
    let b = err("€50 -> USD");
    assert!(b["hint"].as_str().unwrap().contains("EUR"), "{b}");
    let c = err("500 ₴ -> USD");
    assert!(c["hint"].as_str().unwrap().contains("UAH"), "{c}");
}
