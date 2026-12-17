mod common;
use common::*;
use std::time::{Duration, Instant};

#[test]
fn first_order() {
    check_num("ode(y' = -2*y, y(0) = 1, y(3))", (-6.0f64).exp());
    check_num("ode(y' = t, y(0) = 0, y(2))", 2.0);
    check_num(
        "ode(y' = x*y, y(0) = 1, y(1.5))",
        (1.5f64 * 1.5 / 2.0).exp(),
    );
}

#[test]
fn backwards_in_time() {
    check_num("ode(y' = -2*y, y(1) = 1, y(0))", 2.0f64.exp());
}

#[test]
fn second_order_and_systems() {
    check_num("ode(y'' = -y, y(0) = 0, y'(0) = 1, y(5))", 5.0f64.sin());
    check_num("ode(y'' = -y, y(0) = 0, y'(0) = 1, y'(5))", 5.0f64.cos());
    check_num(
        "ode(x' = y, y' = -x, x(0) = 1, y(0) = 0, x(5))",
        5.0f64.cos(),
    );
}

#[test]
fn table_of_values() {
    assert_eq!(list_len("ode(y' = -2*y, y(0) = 1, y(0..3 by 0.5))"), 7);
    let a = ok("ode(y' = -2*y, y(0) = 1, y(0..1 by 0.5))");
    assert!(
        a["value"]
            .as_str()
            .unwrap()
            .contains("y(0.5) = 0.367879441"),
        "{a}"
    );
}

#[test]
fn blow_up_is_named() {
    let a = err("ode(y' = y^2, y(0) = 1, y(2))");
    let msg = a["error"].as_str().unwrap();
    assert!(msg.contains("blows up") && msg.contains("1"), "{a}");
}

#[test]
fn ambiguous_or_incomplete_problems() {
    let a = err("ode(y' = x + t, y(0) = 1, y(1))");
    assert!(
        a["error"].as_str().unwrap().contains("x") && a["hint"].is_string(),
        "{a}"
    );
    let a = err("ode(y'' = -y, y(0) = 0, y(1))");
    assert!(a["error"].as_str().unwrap().contains("y'(0)"), "{a}");
    err("ode(y' = -y, y(1))");
}

#[test]
fn stiff_problem_finishes_in_time() {
    let t = Instant::now();
    let r = run("ode(y' = -1e7*(y - cos(t)), y(0) = 0, y(10))");
    assert!(
        t.elapsed() < Duration::from_secs(20),
        "took {:?}",
        t.elapsed()
    );
    let a = &r[0];
    if a["ok"] == false {
        assert!(a["error"].as_str().unwrap().contains("stiff"), "{a}");
    }
}
