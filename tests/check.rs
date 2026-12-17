mod common;
use common::*;

#[test]
fn correct_solutions_pass() {
    assert_eq!(value("check(y = C*e^(-2*x), y' = -2*y)"), "true");
    assert_eq!(value("check(y = C1*sin(x) + C2*cos(x), y'' = -y)"), "true");
    assert_eq!(value("check(y = e^(-2*x), y' = -2*y, y(0) = 1)"), "true");
    assert_eq!(
        value("check(x = cos(t), y = -sin(t), x' = y, y' = -x)"),
        "true"
    );
    assert_eq!(value("check(y = A*e^(k*t), y' = k*y)"), "true");
    assert_eq!(value("check(y = C*e^(x^2/2), y' = x*y)"), "true");
}

#[test]
fn wrong_solutions_fail_with_the_place() {
    let a = ok("check(y = C*e^(2*x), y' = -2*y)");
    assert_eq!(a["value"], "false");
    assert!(joined(&a, "trace").contains("residual"), "{a}");
    assert_eq!(value("check(y = 2*e^(-2*x), y' = -2*y, y(0) = 1)"), "false");
    assert_eq!(
        value("check(y = C1*sin(x) + C2*cos(2*x), y'' = -y)"),
        "false"
    );
}

#[test]
fn constants_are_stated() {
    let a = ok("check(y = C*e^(-2*x), y' = -2*y)");
    assert!(joined(&a, "assumptions").contains("C"), "{a}");
}

#[test]
fn constants_fitted_to_conditions() {
    assert_eq!(
        value("check(y = C1*sin(x) + C2*cos(x), y'' = -y, y(0) = 2, y'(0) = 3)"),
        "true"
    );
    let a = ok("check(y = C1*sin(x) + C2*cos(x), y'' = -y, y(0) = 2, y'(0) = 3)");
    assert!(joined(&a, "trace").contains("C2 = 2"), "{a}");
}

#[test]
fn implicit_solutions_are_refused() {
    let a = err("check(x^2 + y^2 = C, y' = -x/y)");
    assert!(a["hint"].as_str().unwrap().contains("y ="), "{a}");
}
