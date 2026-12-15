mod common;
use common::*;

#[test]
fn money_from_price_per_kg() {
    let a = ok("5 kg * 12.50 UAH/kg");
    assert_eq!(a["value"], "62.5 UAH");
    assert_eq!(a["type"], "money");
    assert_eq!(a["text"], "62.50 UAH");
}

#[test]
fn fahrenheit_to_celsius() {
    let a = ok("72 degF -> degC");
    assert!(
        a["value"].as_str().unwrap().starts_with("22.2222222"),
        "{a}"
    );
    assert_eq!(a["text"], "22.22 °C");
}

#[test]
fn data_over_rate_warns_about_decimal_prefixes() {
    let a = ok("3.5 GB / 20 MB/s -> min");
    assert!(a["value"].as_str().unwrap().starts_with("2.91666"), "{a}");
    assert!(joined(&a, "warnings").contains("decimal"), "{a}");
}

#[test]
fn miles_to_km() {
    assert_eq!(value("1 mi -> km"), "1.609344 km");
}

#[test]
fn juxtaposed_durations_sum() {
    assert_eq!(value("2h 30min -> min"), "150 min");
}

#[test]
fn adding_different_dimensions_fails() {
    let a = err("5 kg + 3 m");
    let msg = a["error"].as_str().unwrap();
    assert!(msg.contains("cannot add"), "{a}");
    assert!(msg.contains("mass") && msg.contains("length"), "{a}");
}

#[test]
fn month_has_no_fixed_length() {
    let a = err("1 month -> s");
    assert!(a["hint"].as_str().unwrap().contains("dates"), "{a}");
}

#[test]
fn temperature_arithmetic_is_refused() {
    let a = err("100 degC + 1 degC");
    assert!(a["error"].as_str().unwrap().contains("temperature"), "{a}");
}

#[test]
fn unknown_unit_suggests_close_one() {
    let a = err("10 kgg");
    assert!(joined(&a, "suggestions").contains("kg"), "{a}");
}

#[test]
fn speed_from_distance_over_time() {
    assert_eq!(value("150 km / 2 h"), "75 km/h");
    assert!(value("100 km/h -> m/s").starts_with("27.7777777"));
}

#[test]
fn area_with_power() {
    assert_eq!(value("2 ha -> m^2"), "20000 m^2");
}
