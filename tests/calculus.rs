mod common;
use common::*;
use std::f64::consts::PI;

#[test]
fn derivatives() {
    check_num("diff(x^3, x, 2)", 12.0);
    check_num("diff(sin(x), x, 0)", 1.0);
    check_num("diff(sin(x), x, 0, 2)", 0.0);
    check_num("diff(e^x, x, 1, 3)", std::f64::consts::E);
    check_num("diff(ln(x), x, 0.5)", 2.0);
}

#[test]
fn integrals() {
    check_num("integral(sin(x), x, 0, pi)", 2.0);
    check_num("integral(x^2, x, 0, 3)", 9.0);
    check_num("integral(e^(-x), x, 0, inf)", 1.0);
    check_num("integral(1/(1+x^2), x, -inf, inf)", PI);
    check_num("integral(e^(-t^2), t, -inf, inf)", PI.sqrt());
    check_num("integral(sqrt(x), x, 0, 1)", 2.0 / 3.0);
}

#[test]
fn roots() {
    assert_eq!(list_len("solve(x^2 = 2, x)"), 2);
    check_num("solve(x^3 = 2 + x, x)", 1.5213797068045676);
    assert!(joined(&ok("solve(x^2 = 2, x)"), "assumptions").contains("-1000..1000"));
    check_num("solve(cos(x) = x, x, 0..1)", 0.7390851332151607);
    let a = err("solve(x^2 = -1, x)");
    assert!(a["hint"].is_string());
    // tan's poles are not roots
    assert_eq!(list_len("solve(tan(x) = 0, x, -4..4)"), 3);
}

#[test]
fn defined_variables_are_constants() {
    let r = calq_run("let k = 3; integral(k*x, x, 0, 2)");
    assert_eq!(r, "6");
}

#[test]
fn calculus_rejects_units_and_implied_multiplication() {
    let a = err("integral(5 m, x, 0, 1)");
    assert!(a["hint"].as_str().unwrap().contains("units"), "{a}");
    let a = err("integral(2t, t, 0, 1)");
    assert!(a["hint"].as_str().unwrap().contains("2*t"), "{a}");
    let a = err("integral(1/x, x, -1, 1)");
    assert!(a["error"].is_string());
}

fn calq_run(q: &str) -> String {
    let all = run(q);
    let last = all.last().unwrap();
    assert_eq!(last["ok"], true, "{last}");
    last["value"].as_str().unwrap().to_string()
}

#[test]
fn error_estimates_are_honest_across_many_points() {
    for i in 0..25 {
        let x = -3.0 + 0.27 * i as f64;
        check_num(&format!("diff(sin(x), x, {x})"), x.cos());
        check_num(&format!("diff(exp(x), x, {x}, 2)"), x.exp());
        check_num(&format!("diff(x^5, x, {x})"), 5.0 * x.powi(4));
        let p = 0.1 + 0.4 * i as f64;
        check_num(&format!("diff(sqrt(x), x, {p})"), 0.5 / p.sqrt());
        check_num(&format!("integral(cos(x), x, 0, {x})"), x.sin());
        check_num(&format!("integral(1/x, x, 1, {})", p + 1.0), (p + 1.0).ln());
    }
}
