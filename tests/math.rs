mod common;
use common::*;

fn text(q: &str) -> String {
    ok(q)["text"].as_str().unwrap().to_string()
}

#[test]
fn roots_are_exact_when_they_can_be() {
    assert_eq!(value("sqrt(16)"), "4");
    assert_eq!(text("sqrt(16)"), "4");
    assert_eq!(value("sqrt(2.25)"), "1.5");
    assert_eq!(value("sqrt(16 m^2)"), "4 m");
    assert_eq!(value("cbrt(-8)"), "-2");
    assert_eq!(value("root(81, 4)"), "3");
    assert!(text("sqrt(2)").starts_with("≈ 1.41421356237"));
    assert!(text("sqrt(2 m^2)").ends_with(" m"));
}

#[test]
fn logs_and_exp() {
    assert_eq!(value("ln(e)"), "1");
    assert_eq!(value("log10(1000)"), "3");
    assert_eq!(value("log2(1024)"), "10");
    assert_eq!(value("log(8, 2)"), "3");
    assert_eq!(value("exp(0)"), "1");
    assert!(text("exp(1)").starts_with("≈ 2.7182818284590"));
    let a = err("log(8)");
    assert!(a["hint"].as_str().unwrap().contains("ln"));
}

#[test]
fn trig_and_angles() {
    let a = ok("sin(pi)");
    assert_eq!(a["value"], "0");
    assert!(a["text"].as_str().unwrap().contains("±"), "{a}");
    assert_eq!(value("sin(30 deg)"), "0.5");
    assert_eq!(value("cos(60°)"), "0.5");
    assert!(value("1 rad -> deg").starts_with("57.2957795130823"));
    assert!(value("180 deg -> rad").starts_with("3.14159265358979"));
    assert!(joined(&ok("sin(30)"), "warnings").contains("30 deg"));
    assert!(joined(&ok("sin(1)"), "warnings").is_empty());
    assert!(joined(&ok("sin(1)"), "assumptions").contains("radians"));
    assert_eq!(value("atan2(1, 1) -> deg"), "45 deg");
    assert!(value("asin(1)").starts_with("1.570796326794"));
    assert_eq!(value("tanh(0)"), "0");
    assert_eq!(value("cosh(0)"), "1");
}

#[test]
fn domain_errors_have_hints() {
    for bad in [
        "ln(0)",
        "ln(-1)",
        "sqrt(-4)",
        "acos(2)",
        "tan(pi/2)",
        "ln(5 USD)",
        "(-8)^(1/3)",
        "log(8, 1)",
        "sqrt(2 m)",
        "acosh(0.5)",
        "0!",
        "(-1)!",
    ] {
        if bad == "0!" {
            continue;
        }
        let a = err(bad);
        assert!(a["hint"].is_string(), "{bad}: {a}");
    }
    assert_eq!(value("0!"), "1");
}

#[test]
fn combinatorics() {
    assert_eq!(value("5!"), "120");
    assert_eq!(value("factorial(10)"), "3628800");
    assert_eq!(value("binom(50, 25)"), "126410606437752");
    assert_eq!(value("perm(5, 2)"), "20");
    assert_eq!(value("30!"), "2.65252859812191e32");
    assert_eq!(value("2^3!"), "64");
}

#[test]
fn rounding_helpers() {
    assert_eq!(value("mod(-7, 3)"), "2");
    assert_eq!(value("mod(7.5, 2)"), "1.5");
    assert_eq!(value("floor(-2.5)"), "-3");
    assert_eq!(value("ceil(2.1)"), "3");
    assert_eq!(value("sign(-0.3)"), "-1");
    assert_eq!(value("round(sqrt(2), 3)"), "1.414");
}

#[test]
fn constants_are_reserved() {
    err("let pi = 3");
    err("let e = 2");
    assert!(text("pi").starts_with("≈ 3.14159265358979"));
}

#[test]
fn approx_money_is_marked() {
    let a = ok("100 USD * sqrt(2)");
    assert!(a["text"].as_str().unwrap().starts_with("≈ 141.42"), "{a}");
    assert_eq!(a["type"], "money");
}

#[test]
fn powers_combine() {
    assert_eq!(value("2^0.5 * 2^0.5"), "2");
    assert_eq!(value("8^(1/3)"), "2");
}
