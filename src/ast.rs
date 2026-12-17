//! Syntax tree.

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time};
use rust_decimal::Decimal;

/// A product of unit names with integer exponents, e.g. `UAH/kg` = [(UAH,1),(kg,-1)].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct UnitExpr(pub Vec<(String, i32)>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// The target as written, e.g. `Europe/Kyiv` or `USD/kg`.
    pub raw: String,
    pub unit: UnitExpr,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expr {
    Num(Decimal, Option<UnitExpr>),
    /// A literal outside the exact decimal range, kept as a float.
    ApproxNum(f64, Option<UnitExpr>),
    /// Adjacent quantities that are summed: `2h 30min`.
    Juxt(Vec<Expr>),
    Date(Date),
    /// A time of day or a civil date-time, with an optional zone name.
    Local {
        time: Option<Time>,
        datetime: Option<DateTime>,
        zone: Option<String>,
    },
    Instant(Timestamp),
    Var(String),
    Call(String, Vec<Expr>),
    Neg(Box<Expr>),
    Bin(BinOp, Box<Expr>, Box<Expr>),
    Percent(Box<Expr>),
    /// `lhs = rhs` inside the arguments of solve, ode and check.
    Equation(Box<Expr>, Box<Expr>),
    /// `a..b by step`: evenly spaced points, for ODE tables.
    Steps(Box<Expr>, Box<Expr>, Box<Expr>),
    /// Postfix factorial: `5!`.
    Fact(Box<Expr>),
    PercentOf(Box<Expr>, Box<Expr>),
    Range(Box<Expr>, Box<Expr>),
    Convert {
        expr: Box<Expr>,
        target: Target,
        at: Option<Box<Expr>>,
        via: Option<String>,
    },
    On {
        expr: Box<Expr>,
        date: Box<Expr>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum Stmt {
    Let(String, Expr),
    Expr(Expr),
}
