//! Runtime values.

use crate::ast::UnitExpr;
use jiff::civil::{Date, DateTime, Time};
use jiff::{Span, ZonedDateTime as Zoned};
use rust_decimal::Decimal;
use std::collections::BTreeMap;

/// Physical dimensions: length, mass, time, temperature, data; plus currencies.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Dims {
    pub base: [i8; 5],
    pub cur: BTreeMap<String, i8>,
}

pub const DIM_NAMES: [&str; 5] = ["length", "mass", "time", "temperature", "data"];

impl Dims {
    pub fn none() -> Self {
        Dims::default()
    }
    pub fn is_none(&self) -> bool {
        self.base == [0; 5] && self.cur.is_empty()
    }
    pub fn base(i: usize) -> Self {
        let mut d = Dims::default();
        d.base[i] = 1;
        d
    }
    pub fn currency(code: &str) -> Self {
        let mut d = Dims::default();
        d.cur.insert(code.to_string(), 1);
        d
    }
    pub fn combine(&self, other: &Dims, sign: i8) -> Dims {
        let mut out = self.clone();
        for i in 0..5 {
            out.base[i] = out.base[i].saturating_add(sign.saturating_mul(other.base[i]));
        }
        for (k, v) in &other.cur {
            let e = out.cur.entry(k.clone()).or_insert(0);
            *e = e.saturating_add(sign.saturating_mul(*v));
        }
        out.cur.retain(|_, v| *v != 0);
        out
    }
    pub fn pow(&self, n: i8) -> Dims {
        let mut out = self.clone();
        for b in out.base.iter_mut() {
            *b = b.saturating_mul(n);
        }
        for v in out.cur.values_mut() {
            *v = v.saturating_mul(n);
        }
        out.cur.retain(|_, v| *v != 0);
        out
    }
    /// The largest exponent in absolute value (to refuse absurd units like m^254).
    pub fn max_exponent(&self) -> i8 {
        self.base
            .iter()
            .chain(self.cur.values())
            .map(|e| e.saturating_abs())
            .max()
            .unwrap_or(0)
    }
    /// Only money: exactly one currency to the first power, nothing else.
    pub fn money_code(&self) -> Option<&str> {
        if self.base == [0; 5] && self.cur.len() == 1 {
            let (k, v) = self.cur.iter().next().unwrap();
            if *v == 1 {
                return Some(k);
            }
        }
        None
    }
    pub fn describe(&self) -> String {
        if self.is_none() {
            return "a plain number".into();
        }
        let mut parts = Vec::new();
        for (i, e) in self.base.iter().enumerate() {
            match e {
                0 => {}
                1 => parts.push(DIM_NAMES[i].to_string()),
                _ => parts.push(format!("{}^{}", DIM_NAMES[i], e)),
            }
        }
        for (k, e) in &self.cur {
            if *e == 1 {
                parts.push(k.clone())
            } else {
                parts.push(format!("{k}^{e}"))
            }
        }
        parts.join("·")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Quantity {
    /// In the units of `display` (base units when `display` is None).
    pub value: Decimal,
    pub dims: Dims,
    /// How to show it, if known.
    pub display: Option<UnitExpr>,
}

impl Quantity {
    pub fn number(value: Decimal) -> Self {
        Quantity {
            value,
            dims: Dims::none(),
            display: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Value {
    Num(Quantity),
    /// A 64-bit float with an error bound (see `approx`).
    Approx(crate::approx::Approx),
    Date(Date),
    Time(Time),
    DateTime(DateTime),
    Zoned(Zoned),
    Interval {
        from: Date,
        to: Date,
    },
    CalSpan(Span),
    Range(Date, Date),
    List(Vec<Value>),
    Bool(bool),
    /// A bare name that is not a variable: a region, a source, or a typo.
    Name(String),
    Text(String),
}
