//! Precedence-climbing parser.
//!
//! Lowest to highest: conversion (`->`, `in`, `to`, with `@`, `via`, `on`), range (`..`),
//! additive, multiplicative (`*`, `/`, `per`), unary minus, power, postfix `%`, primary.

use crate::ast::{BinOp, Expr, Stmt, Target, UnitExpr};
use crate::error::{CalqError, Result};
use crate::lex::{Kw, Tok, Token, lex, split_statements};

/// Each statement is parsed on its own, so one bad line does not sink the batch.
pub fn parse_batch(src: &str) -> Vec<Result<Stmt>> {
    split_statements(src)
        .into_iter()
        .map(parse_statement)
        .collect()
}

/// Limits that keep recursion far from the stack size, even on a 2 MB thread.
const MAX_TOKENS: usize = 400;
const MAX_NESTING: usize = 32;

pub fn parse_statement(src: &str) -> Result<Stmt> {
    let toks = lex(src)?;
    if toks.len() > MAX_TOKENS {
        return Err(CalqError::new(format!(
            "statement too long ({} tokens, at most {MAX_TOKENS})",
            toks.len()
        ))
        .hint("split it into several lines; use 'let' to carry values between them"));
    }
    let (mut depth, mut deepest, mut unary_run, mut longest_run) = (0usize, 0usize, 0usize, 0usize);
    for t in &toks {
        match t.tok {
            Tok::LParen => depth += 1,
            Tok::RParen => depth = depth.saturating_sub(1),
            _ => {}
        }
        deepest = deepest.max(depth);
        unary_run = if matches!(t.tok, Tok::Minus | Tok::Plus) {
            unary_run + 1
        } else {
            0
        };
        longest_run = longest_run.max(unary_run);
    }
    if deepest > MAX_NESTING || longest_run > MAX_NESTING {
        return Err(CalqError::new(format!(
            "expression nested too deeply (at most {MAX_NESTING} levels)"
        ))
        .hint("split it into several lines with 'let'"));
    }
    let mut p = Parser { toks, i: 0 };
    let stmt = if p.eat(&Tok::Kw(Kw::Let)) {
        let name = match p.next() {
            Some(Tok::Ident(n)) => n,
            _ => {
                return Err(
                    CalqError::new("expected a name after 'let'").hint("let rate = 41.20 UAH/USD")
                );
            }
        };
        if !p.eat(&Tok::Eq) {
            return Err(CalqError::new(format!("expected '=' after 'let {name}'"))
                .hint("let rate = 41.20 UAH/USD"));
        }
        Stmt::Let(name, p.expr()?)
    } else {
        Stmt::Expr(p.expr()?)
    };
    if let Some(t) = p.peek() {
        return Err(CalqError::new(format!(
            "unexpected '{}' after the expression",
            t.describe()
        ))
        .hint("one expression per line; separate several with ';'"));
    }
    Ok(stmt)
}

struct Parser {
    toks: Vec<Token>,
    i: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.i).map(|t| &t.tok)
    }
    fn peek_at(&self, k: usize) -> Option<&Token> {
        self.toks.get(self.i + k)
    }
    fn next(&mut self) -> Option<Tok> {
        let t = self.toks.get(self.i).map(|t| t.tok.clone());
        self.i += 1;
        t
    }
    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == Some(t) {
            self.i += 1;
            true
        } else {
            false
        }
    }

    fn expr(&mut self) -> Result<Expr> {
        let mut e = self.range()?;
        loop {
            match self.peek() {
                Some(Tok::Arrow) | Some(Tok::Kw(Kw::In)) | Some(Tok::Kw(Kw::To)) => {
                    self.i += 1;
                    let target = self.target()?;
                    e = Expr::Convert {
                        expr: Box::new(e),
                        target,
                        at: None,
                        via: None,
                    };
                }
                Some(Tok::Kw(Kw::On)) => {
                    self.i += 1;
                    let date = self.additive()?;
                    e = Expr::On {
                        expr: Box::new(e),
                        date: Box::new(date),
                    };
                }
                Some(Tok::At) => {
                    self.i += 1;
                    let date = self.additive()?;
                    match attach(&mut e) {
                        Some(Expr::Convert { at, .. }) => *at = Some(Box::new(date)),
                        _ => {
                            return Err(CalqError::new("'@ date' needs a currency conversion")
                                .hint("write: 100 USD -> UAH @ 2026-03-01"));
                        }
                    }
                }
                Some(Tok::Kw(Kw::Via)) => {
                    self.i += 1;
                    let src = match self.next() {
                        Some(Tok::Ident(s)) => s,
                        _ => {
                            return Err(CalqError::new("expected a source after 'via'")
                                .suggest(["nbu", "ecb"]));
                        }
                    };
                    match attach(&mut e) {
                        Some(Expr::Convert { via, .. }) => *via = Some(src),
                        _ => {
                            return Err(CalqError::new("'via' needs a currency conversion")
                                .hint("write: 100 EUR -> PLN via ecb"));
                        }
                    }
                }
                _ => break,
            }
        }
        Ok(e)
    }

    fn target(&mut self) -> Result<Target> {
        if let Some((name, n)) = self.multiword_city() {
            self.i += n;
            return Ok(Target {
                raw: name.clone(),
                unit: UnitExpr(vec![(name, 1)]),
            });
        }
        let mut raw = String::new();
        let mut unit = Vec::new();
        let mut sign = 1;
        loop {
            match self.next() {
                Some(Tok::Ident(name)) => {
                    raw.push_str(&name);
                    let mut exp = 1;
                    if self.peek() == Some(&Tok::Caret) {
                        if let Some(Token {
                            tok: Tok::Num(n, nraw),
                            ..
                        }) = self.peek_at(1).cloned()
                        {
                            exp = int_exp(&n, &nraw)?;
                            raw.push('^');
                            raw.push_str(&nraw);
                            self.i += 2;
                        }
                    }
                    unit.push((name, sign * exp));
                }
                other => {
                    let got = other
                        .map(|t| t.describe())
                        .unwrap_or_else(|| "end of input".into());
                    return Err(CalqError::new(format!("expected a unit, currency or time zone after the conversion arrow, got '{got}'"))
                        .hint("examples: -> km, -> UAH, -> UTC, in days"));
                }
            }
            match self.peek() {
                Some(Tok::Slash) => {
                    raw.push('/');
                    sign = -1;
                    self.i += 1;
                }
                Some(Tok::Star) => {
                    raw.push('*');
                    self.i += 1;
                }
                _ => break,
            }
        }
        Ok(Target {
            raw,
            unit: UnitExpr(unit),
        })
    }

    fn range(&mut self) -> Result<Expr> {
        let a = self.additive()?;
        if self.eat(&Tok::DotDot) {
            let b = self.additive()?;
            if self.eat(&Tok::Kw(Kw::By)) {
                let step = self.additive()?;
                return Ok(Expr::Steps(Box::new(a), Box::new(b), Box::new(step)));
            }
            return Ok(Expr::Range(Box::new(a), Box::new(b)));
        }
        Ok(a)
    }

    fn additive(&mut self) -> Result<Expr> {
        let mut l = self.multiplicative()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Plus) => BinOp::Add,
                Some(Tok::Minus) => BinOp::Sub,
                _ => break,
            };
            self.i += 1;
            let r = self.multiplicative()?;
            l = Expr::Bin(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn multiplicative(&mut self) -> Result<Expr> {
        let mut l = self.unary()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Star) => BinOp::Mul,
                Some(Tok::Slash) | Some(Tok::Kw(Kw::Per)) => BinOp::Div,
                _ => break,
            };
            self.i += 1;
            let r = self.unary()?;
            l = Expr::Bin(op, Box::new(l), Box::new(r));
        }
        Ok(l)
    }

    fn unary(&mut self) -> Result<Expr> {
        if self.eat(&Tok::Minus) {
            return Ok(Expr::Neg(Box::new(self.unary()?)));
        }
        if self.eat(&Tok::Plus) {
            return self.unary();
        }
        self.power()
    }

    fn power(&mut self) -> Result<Expr> {
        let base = self.postfix()?;
        if self.eat(&Tok::Caret) {
            let exp = self.unary()?;
            return Ok(Expr::Bin(BinOp::Pow, Box::new(base), Box::new(exp)));
        }
        Ok(base)
    }

    fn postfix(&mut self) -> Result<Expr> {
        let mut e = self.primary()?;
        while self.eat(&Tok::Bang) {
            e = Expr::Fact(Box::new(e));
        }
        if self.eat(&Tok::Percent) {
            e = Expr::Percent(Box::new(e));
            if self.eat(&Tok::Kw(Kw::Of)) {
                let of = self.power()?;
                let Expr::Percent(p) = e else { unreachable!() };
                return Ok(Expr::PercentOf(p, Box::new(of)));
            }
        }
        Ok(e)
    }

    /// Unit right after a number: `kg`, `UAH/kg`, `m^2`, `MB/s`. A `/` belongs to the
    /// unit only when written without spaces (`UAH/kg`); `x / y` stays a division.
    fn unit_after_number(&mut self) -> Result<Option<UnitExpr>> {
        let Some(Token {
            tok: Tok::Ident(_), ..
        }) = self.peek_at(0)
        else {
            return Ok(None);
        };
        if matches!(
            self.peek_at(1),
            Some(Token {
                tok: Tok::LParen,
                ..
            })
        ) {
            return Ok(None);
        }
        let mut parts = Vec::new();
        let mut sign = 1;
        loop {
            let Some(Tok::Ident(name)) = self.next() else {
                unreachable!()
            };
            let mut exp = 1;
            if self.peek() == Some(&Tok::Caret) {
                if let Some(Token {
                    tok: Tok::Num(n, raw),
                    ..
                }) = self.peek_at(1).cloned()
                {
                    exp = int_exp(&n, &raw)?;
                    self.i += 2;
                }
            }
            parts.push((name, sign * exp));
            let slash = self.peek_at(0).cloned();
            let after = self.peek_at(1).cloned();
            match (slash, after) {
                (
                    Some(Token {
                        tok: Tok::Slash,
                        space_before: false,
                    }),
                    Some(Token {
                        tok: Tok::Ident(_),
                        space_before: false,
                    }),
                ) => {
                    sign = -1;
                    self.i += 1;
                }
                _ => break,
            }
        }
        Ok(Some(UnitExpr(parts)))
    }

    /// A city name of two or three words (`New York`, `Rio de Janeiro`) at the cursor:
    /// the longest run of identifiers that is a known alias, joined with spaces.
    fn multiword_city(&self) -> Option<(String, usize)> {
        let mut words = Vec::new();
        for k in 0..3 {
            match self.peek_at(k) {
                Some(Token {
                    tok: Tok::Ident(w), ..
                }) => words.push(w.clone()),
                _ => break,
            }
        }
        (2..=words.len()).rev().find_map(|n| {
            let ws: Vec<&str> = words[..n].iter().map(String::as_str).collect();
            crate::tz::is_alias(&ws).then(|| (ws.join(" "), n))
        })
    }

    fn zone_name(&mut self) -> Option<String> {
        if let Some((name, n)) = self.multiword_city() {
            self.i += n;
            return Some(name);
        }
        let Some(Tok::Ident(first)) = self.peek().cloned() else {
            return None;
        };
        self.i += 1;
        let mut name = first;
        // IANA names: Area/City[/Sub], written without spaces.
        while let (
            Some(Token {
                tok: Tok::Slash,
                space_before: false,
            }),
            Some(Token {
                tok: Tok::Ident(next),
                space_before: false,
            }),
        ) = (self.peek_at(0).cloned(), self.peek_at(1).cloned())
        {
            name.push('/');
            name.push_str(&next);
            self.i += 2;
        }
        Some(name)
    }

    fn primary(&mut self) -> Result<Expr> {
        match self.next() {
            Some(Tok::Big(f, _)) => {
                let unit = self.unit_after_number()?;
                Ok(Expr::ApproxNum(f, unit))
            }
            Some(Tok::Num(n, raw)) => {
                let unit = self.unit_after_number()?;
                if unit.is_none() {
                    if let Some(Token {
                        tok: Tok::Num(_, raw2),
                        ..
                    }) = self.peek_at(0).cloned()
                    {
                        return Err(CalqError::new(format!("two numbers in a row: '{raw} {raw2}'"))
                            .hint("write numbers without spaces (1500, or 1_500); put an operator between two numbers")
                            .suggest([format!("{raw}{raw2}")]));
                    }
                    return Ok(Expr::Num(n, None));
                }
                let mut parts = vec![Expr::Num(n, unit)];
                // `2h 30min`: more number+unit pairs right after.
                while let (
                    Some(Token {
                        tok: Tok::Num(n2, _),
                        ..
                    }),
                    Some(Token {
                        tok: Tok::Ident(_), ..
                    }),
                ) = (self.peek_at(0).cloned(), self.peek_at(1).cloned())
                {
                    self.i += 1;
                    let u = self.unit_after_number()?;
                    parts.push(Expr::Num(n2, u));
                }
                Ok(if parts.len() == 1 {
                    parts.pop().unwrap()
                } else {
                    Expr::Juxt(parts)
                })
            }
            Some(Tok::Date(d)) => Ok(Expr::Date(d)),
            Some(Tok::Time(t)) => {
                let zone = self.zone_name();
                Ok(Expr::Local {
                    time: Some(t),
                    datetime: None,
                    zone,
                })
            }
            Some(Tok::DateTime(dt)) => {
                let zone = self.zone_name();
                Ok(Expr::Local {
                    time: None,
                    datetime: Some(dt),
                    zone,
                })
            }
            Some(Tok::Instant(ts)) => Ok(Expr::Instant(ts)),
            Some(Tok::Ident(name)) => {
                if self.eat(&Tok::LParen) {
                    let mut args = Vec::new();
                    if !self.eat(&Tok::RParen) {
                        loop {
                            let arg = self.expr()?;
                            if self.eat(&Tok::Eq) {
                                let rhs = self.expr()?;
                                args.push(Expr::Equation(Box::new(arg), Box::new(rhs)));
                            } else {
                                args.push(arg);
                            }
                            if self.eat(&Tok::Comma) {
                                continue;
                            }
                            if self.eat(&Tok::RParen) {
                                break;
                            }
                            return Err(CalqError::new(format!(
                                "expected ',' or ')' in the arguments of {name}(…)"
                            )));
                        }
                    }
                    return Ok(Expr::Call(name, args));
                }
                Ok(Expr::Var(name))
            }
            Some(Tok::LParen) => {
                let e = self.expr()?;
                if !self.eat(&Tok::RParen) {
                    return Err(CalqError::new("missing ')'"));
                }
                Ok(e)
            }
            Some(t) => Err(CalqError::new(format!("unexpected '{}'", t.describe()))
                .hint("call explain for the syntax")),
            None => {
                Err(CalqError::new("unexpected end of input").hint("the expression is incomplete"))
            }
        }
    }
}

fn int_exp(n: &rust_decimal::Decimal, raw: &str) -> Result<i32> {
    if n.fract().is_zero() && *n <= rust_decimal::Decimal::from(9) {
        Ok(n.trunc().to_string().parse().unwrap_or(1))
    } else {
        Err(CalqError::new(format!(
            "unit exponent must be a whole number up to 9, got {raw}"
        )))
    }
}

/// The conversion that `@`/`via` should attach to: the expression itself, or the
/// conversion inside an `on` wrapper.
fn attach(e: &mut Expr) -> Option<&mut Expr> {
    match e {
        Expr::Convert { .. } => Some(e),
        Expr::On { expr, .. } => attach(expr),
        _ => None,
    }
}
