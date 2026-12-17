//! Regression tests from the whole-branch review: every approximate answer must be
//! within its stated error of the truth, or be an error that says why.
mod common;
use common::*;

fn no_inf(q: &str) {
    let a = run(q).remove(0);
    let s = a.to_string();
    assert!(!s.contains("inf"), "{q}: output mentions inf: {s}");
    assert!(!s.contains("NaN"), "{q}: output mentions NaN: {s}");
}

/// Every element of a list answer, each within the stated error of some truth value.
fn check_list(q: &str, truths: &[f64]) {
    let a = ok(q);
    assert_eq!(a["type"], "list", "{a}");
    let err = reported_err(&a);
    let got: Vec<f64> = a["value"]
        .as_str()
        .unwrap()
        .split(", ")
        .map(|s| s.parse().unwrap())
        .collect();
    assert_eq!(got.len(), truths.len(), "{q}: {got:?}");
    for (g, t) in got.iter().zip(truths) {
        assert!(
            (g - t).abs() <= err + display_half_digit(*g, err) + 1e-300,
            "{q}: got {g} ±{err}, truth {t}"
        );
    }
}

#[test]
fn derivative_step_does_not_scale_with_x() {
    check_num("diff(sin(x), x, 100)", 100f64.cos());
    check_num("diff(sin(x), x, 100000)", 1e5f64.cos());
    check_num("diff(1/x, x, 0.001)", -1e6);
    check_num("diff(sin(50*x), x, 0)", 50.0);
    check_num("diff(tan(x), x, 1.5)", 1.0 / 1.5f64.cos().powi(2));
    check_num(
        "diff(exp(-1000*x^2), x, 0.01)",
        -2000.0 * 0.01 * (-0.1f64).exp(),
    );
}

#[test]
fn derivative_at_a_kink_is_an_error() {
    let a = err("diff(abs(x), x, 0)");
    assert!(
        a["error"].as_str().unwrap().contains("not differentiable"),
        "{a}"
    );
}

#[test]
fn check_accepts_correct_solutions_with_fast_change() {
    for q in [
        "check(y = e^(-20*x), y' = -20*y)",
        "check(y = tan(x), y' = 1 + y^2)",
        "check(y = 1/(1-x), y' = y^2)",
        "check(y = sin(50*x), y'' = -2500*y)",
    ] {
        assert_eq!(value(q), "true", "{q}: {}", joined(&ok(q), "trace"));
    }
}

#[test]
fn check_rejects_small_wrong_solutions() {
    for q in [
        "check(y = 1e-7*x, y' = -2*y)",
        "check(y = 1e-9*sin(x), y'' = -4*y)",
        "check(y = e^(-2*x) + 1e-7, y' = -2*y)",
    ] {
        assert_eq!(value(q), "false", "{q}");
    }
}

#[test]
fn root_error_covers_rounding_noise() {
    check_num("solve(x^3 - 3*x^2 + 3*x - 1 = 0, x, 0.123..2)", 1.0);
    check_list(
        "solve(cos(x) = 0.999999999, x, -1..1)",
        &[-4.472135955372e-5, 4.472135955372e-5],
    );
    check_list(
        "solve(x^2 - 2*x + 1 = 1e-12, x, 0..2)",
        &[1.0 - 1e-6, 1.0 + 1e-6],
    );
}

#[test]
fn underflow_to_zero_is_not_a_root() {
    let a = err("solve(exp(-x) = 0, x)");
    assert!(a["error"].as_str().unwrap().contains("zero"), "{a}");
    err("solve(exp(-x^2) = 0, x, -50..50)");
}

#[test]
fn dense_roots_are_flagged() {
    let a = run("solve(sin(100*x) = 0, x, 0..1000)").remove(0);
    let said = format!("{} {}", joined(&a, "warnings"), a["error"]);
    assert!(said.contains("missed") || said.contains("narrow"), "{a}");
    assert!(
        joined(&a, "assumptions").matches("approximate").count() <= 1,
        "{a}"
    );
}

#[test]
fn integral_finds_peaks_away_from_the_origin() {
    let sqrt_pi = std::f64::consts::PI.sqrt();
    check_num("integral(exp(-(x-50)^2), x, -inf, inf)", sqrt_pi);
    check_num("integral(exp(-(x-20)^2), x, 0, inf)", sqrt_pi);
    check_num("integral(exp(-(x+300)^2), x, -inf, 0)", sqrt_pi);
}

#[test]
fn integral_states_that_narrow_peaks_can_be_missed() {
    let a = ok("integral(exp(-x^2), x, 0, 1)");
    assert!(joined(&a, "assumptions").contains("narrower"), "{a}");
}

#[test]
fn function_error_is_not_just_the_endpoints() {
    let a = ok("sin(pi*4510000000000000)");
    let v: f64 = a["value"].as_str().unwrap().parse().unwrap();
    assert!(v.abs() <= reported_err(&a), "{a}");
    let a = err("ln(sin(pi))");
    assert!(a["error"].as_str().unwrap().contains("may be"), "{a}");
    // a value within its error of a closed domain edge is still fine
    check_num("acos(cos(0))", 0.0);
    check_num("sqrt(sin(pi/2) - 1)", 0.0);
}

#[test]
fn ode_over_a_huge_span() {
    check_num("ode(y' = -y/1e12, y(0) = 1, y(1e12))", (-1f64).exp());
}

#[test]
fn ode_table_size_is_checked_before_the_cast() {
    err("ode(y' = -y, y(0) = 1, y(0..1 by 1e-300))");
    err("ode(y' = -y, y(0) = 1, y(-1e308..1e308 by 1e307))");
}

#[test]
fn no_infinity_in_answers() {
    no_inf("(1e-200)^-1");
    no_inf("1e-200^(-1.5)");
    no_inf("integral(1, x, 0, 1e308)");
    no_inf("solve(x = 0, x, -1e308..1e308)");
    check_num("(1e-200)^-1", 1e200);
}

#[test]
fn approximate_stays_marked() {
    let a = ok("round(sqrt(2), 20)");
    assert!(a["text"].as_str().unwrap().starts_with('≈'), "{a}");
    assert_eq!(value("round(sqrt(2), 6)"), "1.414214");
    assert_eq!(value("floor(sqrt(2)*1e14)"), "141421356237309");
    let a = err("interest(5000 EUR, 4% * sqrt(2), 180 days)");
    assert!(!a.to_string().contains("round("), "{a}");
    let a = err("compound(1000 USD * sqrt(2), 5%, 10 years, 12)");
    assert!(!a.to_string().contains("round("), "{a}");
}

#[test]
fn small_approximate_values_convert() {
    let a = ok("sign(sin(pi))");
    assert!(joined(&a, "warnings").contains("uncertain"), "{a}");
    assert_eq!(value("sign(1e-17*sqrt(2))"), "1");
    ok("100 USD * sqrt(2) * 1e-20");
}

#[test]
fn mod_near_a_jump_says_so() {
    let a = ok("mod(sqrt(3)^2, 3)");
    let v: f64 = a["value"].as_str().unwrap().parse().unwrap();
    assert!(v.abs() <= reported_err(&a), "{a}");
    assert!(!joined(&a, "warnings").is_empty(), "{a}");
}

#[test]
fn underflow_is_not_exact_zero() {
    err("1e-400");
    let a = ok("exp(-800)");
    assert!(reported_err(&a) > 0.0, "{a}");
    let a = ok("1e-320 * 1");
    assert!(reported_err(&a) > 0.0, "{a}");
}

#[test]
fn lists_of_approximate_values_are_marked() {
    let a = ok("solve(x^2 = 2, x)");
    assert!(a["text"].as_str().unwrap().contains('≈'), "{a}");
}

#[test]
fn approximate_money_text_has_no_fake_digits() {
    let a = ok("1 USD * sqrt(2) * 1e25");
    assert!(!a["text"].as_str().unwrap().contains(",000,000"), "{a}");
    let a = ok("100 USD * sqrt(2)");
    assert_eq!(a["text"], "≈ 141.42 USD");
}

#[test]
fn short_integrals_have_no_gaps_between_panels() {
    check_num("integral(1, x, 2, 2.001)", 0.001);
    check_num(
        "integral(x, x, 2.0762593340729354, 2.0774569475682383)",
        0.0024872733372762745,
    );
    // the bounds themselves are rounded to binary; that error is part of the answer
    check_num("integral(1, x, 1000, 1000.001)", 0.001);
}
