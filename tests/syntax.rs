mod common;
use calq::ast::{Expr, Stmt};
use calq::parse::parse_statement;
use common::*;

fn expr(src: &str) -> Expr {
    match parse_statement(src).unwrap() {
        Stmt::Expr(e) => e,
        other => panic!("{other:?}"),
    }
}

#[test]
fn primes_and_equations_inside_calls() {
    let Expr::Call(name, args) = expr("ode(y'' = -y, y(0) = 0, y'(0) = 1, y(3))") else {
        panic!()
    };
    assert_eq!(name, "ode");
    assert_eq!(args.len(), 4);
    match &args[0] {
        Expr::Equation(l, r) => {
            assert_eq!(**l, Expr::Var("y''".into()));
            assert!(matches!(**r, Expr::Neg(_)));
        }
        other => panic!("{other:?}"),
    }
    match &args[2] {
        Expr::Equation(l, _) => assert!(matches!(&**l, Expr::Call(n, _) if n == "y'")),
        other => panic!("{other:?}"),
    }
    assert!(matches!(&args[3], Expr::Call(n, a) if n == "y" && a.len() == 1));
}

#[test]
fn stepped_ranges() {
    let Expr::Call(_, args) = expr("y(0..3 by 0.5)") else {
        panic!()
    };
    assert!(matches!(args[0], Expr::Steps(..)));
}

#[test]
fn equations_and_steps_alone_are_errors() {
    let a = err("1 = 1");
    assert!(a["error"].is_string());
    let a = err("abs(1 = 1)");
    assert!(a["error"].as_str().unwrap().contains("equation"), "{a}");
    err("abs(0..3 by 1)");
}

#[test]
fn date_ranges_still_work() {
    ok("workdays(UA, 2026-12-01..2026-12-31)");
}
