//! Small follow-ups deferred from the v0.2.0 review.
mod common;
use common::*;

#[test]
fn integral_to_infinity_that_does_not_settle_says_so() {
    for q in [
        "integral(sin(x), x, 0, inf)",
        "integral(sin(x)/x, x, 0, inf)",
    ] {
        let a = err(q);
        let msg = a["error"].as_str().unwrap();
        assert!(!msg.contains("x = 0"), "{q}: {a}");
        assert!(
            !a["hint"].as_str().unwrap_or("").contains("overflow"),
            "{q}: {a}"
        );
        assert!(
            msg.contains("settle") || msg.contains("converge"),
            "{q}: {a}"
        );
    }
}

#[test]
fn integrable_singularity_inside_the_range() {
    let truth = 2.0 * 0.3f64.sqrt() + 2.0 * 0.7f64.sqrt();
    check_num("integral(1/sqrt(abs(x-0.3)), x, 0, 1)", truth);
    check_num("integral(1/sqrt(x), x, 0, 1)", 2.0);
}

#[test]
fn integral_failing_inside_the_range_hints_a_split() {
    // the singularity sits exactly on a first-pass node: 1/16 of the way
    let a = err("integral(1/(x - 0.03125), x, 0, 0.5)");
    assert!(a["hint"].as_str().unwrap_or("").contains("split"), "{a}");
}

#[test]
fn angle_times_length_is_a_length() {
    let a = ok("30 deg * 2 m");
    assert_eq!(a["type"], "quantity", "{a}");
    assert!(a["value"].as_str().unwrap().ends_with(" m"), "{a}");
    assert!(
        a["value"].as_str().unwrap().starts_with("1.0471975511"),
        "{a}"
    );
}

#[test]
fn derivative_names_cannot_be_variables() {
    let a = err("let y' = 3");
    assert!(a["hint"].as_str().unwrap().contains("derivative"), "{a}");
}

#[test]
fn zero_to_a_negative_power_has_a_hint() {
    for q in ["0^-1", "0^-2", "(0*sqrt(2))^-1"] {
        let a = err(q);
        assert!(a["hint"].is_string(), "{q}: {a}");
    }
}

#[test]
fn a_long_smooth_run_is_not_called_stiff() {
    let a = err("ode(y'' = -y, y(0) = 0, y'(0) = 1, y(1e6))");
    let msg = a["error"].as_str().unwrap();
    assert!(msg.contains("long") || msg.contains("steps"), "{a}");
    assert!(!msg.starts_with("the problem looks stiff"), "{a}");
}

#[test]
fn ode_has_a_time_limit() {
    // A right-hand side heavy enough that the step budget alone would take far longer.
    let started = std::time::Instant::now();
    let q = "ode(y' = 1e-3*(sin(y)*cos(t)*exp(-t/1e9)*ln(2+sin(t)) + sin(y)*cos(t)*exp(-t/1e9)*ln(2+sin(t)) + sin(y)*cos(t)*exp(-t/1e9)*ln(2+sin(t)) + sin(y)*cos(t)*exp(-t/1e9)*ln(2+sin(t)) + sin(y)*cos(t)*exp(-t/1e9)*ln(2+sin(t)) + sin(y)*cos(t)*exp(-t/1e9)*ln(2+sin(t)) + sin(y)*cos(t)*exp(-t/1e9)*ln(2+sin(t)) + sin(y)*cos(t)*exp(-t/1e9)*ln(2+sin(t))), y(0) = 0.1, y(1e7))";
    let a = run(q).remove(0);
    assert!(a["error"].as_str().unwrap_or("").contains("seconds"), "{a}");
    assert!(
        started.elapsed().as_secs_f64() < 15.0,
        "{:?}",
        started.elapsed()
    );
}
