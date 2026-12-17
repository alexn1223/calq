//! Lexer. Dates, times and date-times are single tokens, so `2026-03-29` is a date,
//! never a subtraction.

use crate::error::{CalqError, Result};
use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::Offset;
use rust_decimal::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kw {
    In,
    To,
    Of,
    On,
    Via,
    Per,
    Let,
    By,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Tok {
    Num(Decimal, String),
    /// A number outside the exact decimal range: kept as a float.
    Big(f64, String),
    Date(Date),
    Time(Time),
    DateTime(DateTime),
    Instant(Timestamp),
    Ident(String),
    Kw(Kw),
    Plus,
    Minus,
    Star,
    Slash,
    Caret,
    Percent,
    Bang,
    LParen,
    RParen,
    Comma,
    DotDot,
    Arrow,
    Eq,
    At,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub tok: Tok,
    pub space_before: bool,
}

impl Tok {
    pub fn describe(&self) -> String {
        match self {
            Tok::Num(_, raw) | Tok::Big(_, raw) => raw.clone(),
            Tok::Date(d) => d.to_string(),
            Tok::Time(t) => t.to_string(),
            Tok::DateTime(dt) => dt.to_string(),
            Tok::Instant(ts) => ts.to_string(),
            Tok::Ident(s) => s.clone(),
            Tok::Kw(k) => format!("{k:?}").to_lowercase(),
            Tok::Plus => "+".into(),
            Tok::Minus => "-".into(),
            Tok::Star => "*".into(),
            Tok::Slash => "/".into(),
            Tok::Caret => "^".into(),
            Tok::Percent => "%".into(),
            Tok::Bang => "!".into(),
            Tok::LParen => "(".into(),
            Tok::RParen => ")".into(),
            Tok::Comma => ",".into(),
            Tok::DotDot => "..".into(),
            Tok::Arrow => "->".into(),
            Tok::Eq => "=".into(),
            Tok::At => "@".into(),
        }
    }
}

fn digits_at(c: &[char], i: usize, n: usize) -> bool {
    i + n <= c.len() && c[i..i + n].iter().all(|ch| ch.is_ascii_digit())
}

fn num_at(c: &[char], i: usize, n: usize) -> i64 {
    c[i..i + n]
        .iter()
        .fold(0, |acc, ch| acc * 10 + ch.to_digit(10).unwrap() as i64)
}

/// `HH:MM` or `H:MM`, optional `:SS`. Returns (time, chars consumed).
fn time_at(c: &[char], i: usize) -> Option<(i64, i64, i64, usize)> {
    let hlen = if digits_at(c, i, 2) && c.get(i + 2) == Some(&':') {
        2
    } else if digits_at(c, i, 1) && c.get(i + 1) == Some(&':') {
        1
    } else {
        return None;
    };
    let m0 = i + hlen + 1;
    if !digits_at(c, m0, 2) {
        return None;
    }
    let mut end = m0 + 2;
    let mut sec = 0;
    if c.get(end) == Some(&':') && digits_at(c, end + 1, 2) {
        sec = num_at(c, end + 1, 2);
        end += 3;
    }
    if c.get(end).is_some_and(|ch| ch.is_ascii_digit()) {
        return None;
    }
    Some((num_at(c, i, hlen), num_at(c, m0, 2), sec, end - i))
}

fn make_time(h: i64, m: i64, s: i64) -> Result<Time> {
    Time::new(h as i8, m as i8, s as i8, 0).map_err(|_| {
        CalqError::new(format!("invalid time {h:02}:{m:02}")).hint("hours 0-23, minutes 0-59")
    })
}

/// `100$`, `$100`, `€50`, `500 ₴`: point to the ISO code, with the amount if one is next to it.
fn currency_symbol_hint(c: &[char], i: usize) -> Option<String> {
    let (code, note) = match c[i] {
        '$' => (
            "USD",
            " ($ also means CAD, AUD and others; use the code you mean)",
        ),
        '€' => ("EUR", ""),
        '£' => ("GBP", ""),
        '₴' => ("UAH", ""),
        '₹' => ("INR", ""),
        '₸' => ("KZT", ""),
        '¥' => ("JPY", " (¥ also means CNY)"),
        '₽' => ("RUB", ""),
        _ => return None,
    };
    let is_num = |x: &char| x.is_ascii_digit() || *x == '.';
    let mut a = i;
    while a > 0 && c[a - 1] == ' ' {
        a -= 1;
    }
    let mut s = a;
    while s > 0 && is_num(&c[s - 1]) {
        s -= 1;
    }
    let mut amount: String = c[s..a].iter().collect();
    if amount.is_empty() {
        let mut e = i + 1;
        while e < c.len() && c[e] == ' ' {
            e += 1;
        }
        let start = e;
        while e < c.len() && is_num(&c[e]) {
            e += 1;
        }
        amount = c[start..e].iter().collect();
    }
    if amount.is_empty() {
        amount = "100".into();
    }
    Some(format!(
        "write the ISO code after the number: {amount} {code}{note}"
    ))
}

fn number_format_error(raw: &str) -> CalqError {
    let compact: String = raw
        .chars()
        .filter(|ch| !matches!(ch, ' ' | '\u{a0}' | '\u{202f}'))
        .collect();
    let suggestion = if compact.contains('.') && compact.contains(',') {
        // The separator that comes last is the decimal one: 1.500,50 or 1,500.50.
        if compact.rfind(',') > compact.rfind('.') {
            compact.replace('.', "").replace(',', ".")
        } else {
            compact.replace(',', "")
        }
    } else if compact.contains('.') {
        compact.replace(',', "")
    } else {
        let raw = compact.as_str();
        let last = raw.rsplit(',').next().unwrap_or("");
        if last.len() == 3 {
            raw.replace(',', "")
        } else {
            raw.replace(',', ".")
        }
    };
    CalqError::new(format!("unsupported number format '{raw}'"))
        .hint("write numbers like 1500.50 (dot for decimals, _ to group thousands); in a call, put a space after each comma: max(1, 500)")
        .suggest([suggestion])
}

pub fn lex(src: &str) -> Result<Vec<Token>> {
    let c: Vec<char> = src.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let mut depth = 0i32;
    let mut space = true;
    while i < c.len() {
        let ch = c[i];
        if ch.is_whitespace() {
            space = true;
            i += 1;
            continue;
        }
        let push = |out: &mut Vec<Token>, tok: Tok, space: &mut bool| {
            out.push(Token {
                tok,
                space_before: *space,
            });
            *space = false;
        };

        // Date, date-time, instant.
        if digits_at(&c, i, 4)
            && c.get(i + 4) == Some(&'-')
            && digits_at(&c, i + 5, 2)
            && c.get(i + 7) == Some(&'-')
            && digits_at(&c, i + 8, 2)
            && !c.get(i + 10).is_some_and(|x| x.is_ascii_digit())
        {
            let (y, mo, d) = (num_at(&c, i, 4), num_at(&c, i + 5, 2), num_at(&c, i + 8, 2));
            let date = Date::new(y as i16, mo as i8, d as i8).map_err(|_| {
                CalqError::new(format!("invalid date {y:04}-{mo:02}-{d:02}"))
                    .hint("dates are YYYY-MM-DD and must exist")
            })?;
            let mut j = i + 10;
            let sep = c.get(j).copied();
            let time = match sep {
                Some('T') | Some('t') | Some(' ') => time_at(&c, j + 1),
                _ => None,
            };
            if let Some((h, m, s, len)) = time {
                j += 1 + len;
                let dt = date.to_datetime(make_time(h, m, s)?);
                // Attached offset: Z or ±HH:MM.
                let offset = match c.get(j) {
                    Some('Z') | Some('z') if !c.get(j + 1).is_some_and(|x| x.is_alphanumeric()) => {
                        j += 1;
                        Some(0)
                    }
                    Some(sign @ ('+' | '-'))
                        if digits_at(&c, j + 1, 2)
                            && c.get(j + 3) == Some(&':')
                            && digits_at(&c, j + 4, 2) =>
                    {
                        let secs = (num_at(&c, j + 1, 2) * 3600 + num_at(&c, j + 4, 2) * 60) as i32;
                        let secs = if *sign == '-' { -secs } else { secs };
                        j += 6;
                        Some(secs)
                    }
                    _ => None,
                };
                let tok = match offset {
                    Some(secs) => {
                        let off = Offset::from_seconds(secs)
                            .map_err(|_| CalqError::new("invalid UTC offset"))?;
                        let ts = off
                            .to_timestamp(dt)
                            .map_err(|e| CalqError::new(e.to_string()))?;
                        Tok::Instant(ts)
                    }
                    None => Tok::DateTime(dt),
                };
                push(&mut out, tok, &mut space);
            } else {
                push(&mut out, Tok::Date(date), &mut space);
            }
            i = j;
            continue;
        }

        // Time of day.
        if ch.is_ascii_digit() {
            if let Some((h, m, s, len)) = time_at(&c, i) {
                push(&mut out, Tok::Time(make_time(h, m, s)?), &mut space);
                i += len;
                continue;
            }
        }

        // Number.
        if ch.is_ascii_digit()
            || (ch == '.'
                && c.get(i + 1).is_some_and(|x| x.is_ascii_digit())
                && c.get(i.wrapping_sub(1)) != Some(&'.'))
        {
            let start = i;
            while i < c.len() && (c[i].is_ascii_digit() || c[i] == '_') {
                i += 1;
            }
            if c.get(i) == Some(&'.') && c.get(i + 1).is_some_and(|x| x.is_ascii_digit()) {
                i += 1;
                while i < c.len() && (c[i].is_ascii_digit() || c[i] == '_') {
                    i += 1;
                }
            }
            // A comma inside a number: always at top level; inside a call only in the
            // thousands shape `1,500` (no space, exactly three digits), since
            // `max(3,7)` and `round(2.345,2)` use commas as separators.
            let after = c[(i + 1).min(c.len())..]
                .iter()
                .take_while(|x| x.is_ascii_digit())
                .count();
            if c.get(i) == Some(&',') && after > 0 && (depth == 0 || after == 3) {
                let mut k = i;
                while k < c.len() && (c[k].is_ascii_digit() || c[k] == ',' || c[k] == '.') {
                    k += 1;
                }
                // A trailing separator belongs to what follows: `max(1,500, 2)`.
                while k > i && matches!(c[k - 1], ',' | '.') {
                    k -= 1;
                }
                // Take in groups written before it with spaces: `1 500,50`.
                let mut s0 = start;
                loop {
                    let mut j = s0;
                    while j > 0 && matches!(c[j - 1], ' ' | '\u{a0}' | '\u{202f}') {
                        j -= 1;
                    }
                    let mut g = j;
                    while g > 0 && c[g - 1].is_ascii_digit() {
                        g -= 1;
                    }
                    if g < j && j < s0 && j - g <= 3 && (g == 0 || !c[g - 1].is_alphanumeric()) {
                        s0 = g;
                    } else {
                        break;
                    }
                }
                let raw: String = c[s0..k].iter().collect();
                return Err(number_format_error(&raw));
            }
            // Scientific notation, written without spaces: 1e6, 2.5E-3 (still exact).
            let mut sci = false;
            if matches!(c.get(i), Some('e') | Some('E')) {
                let k = if matches!(c.get(i + 1), Some('+') | Some('-')) {
                    i + 2
                } else {
                    i + 1
                };
                if c.get(k).is_some_and(|x| x.is_ascii_digit()) {
                    i = k;
                    while i < c.len() && c[i].is_ascii_digit() {
                        i += 1;
                    }
                    sci = true;
                }
            }
            let raw: String = c[start..i].iter().collect();
            let clean = raw.replace('_', "");
            let parsed = if sci {
                Decimal::from_scientific(&clean).map(|d| d.normalize())
            } else {
                Decimal::from_str_exact(&clean)
            };
            match parsed {
                Ok(d) => push(&mut out, Tok::Num(d, clean), &mut space),
                Err(_) => match clean.parse::<f64>() {
                    Ok(f) if f.is_finite() => push(&mut out, Tok::Big(f, clean), &mut space),
                    _ => {
                        return Err(CalqError::new(format!("number '{raw}' is out of range"))
                            .hint("calq numbers stop at about 1e308"));
                    }
                },
            }
            continue;
        }

        // Identifier or keyword.
        if ch.is_alphabetic() || ch == '_' || ch == '°' {
            let start = i;
            i += 1;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            // Primes mark derivatives: y', y''.
            while i < c.len() && c[i] == '\'' {
                i += 1;
            }
            let word: String = c[start..i].iter().collect();
            let tok = match word.as_str() {
                "in" => Tok::Kw(Kw::In),
                "to" => Tok::Kw(Kw::To),
                "of" => Tok::Kw(Kw::Of),
                "on" => Tok::Kw(Kw::On),
                "via" => Tok::Kw(Kw::Via),
                "per" => Tok::Kw(Kw::Per),
                "let" => Tok::Kw(Kw::Let),
                "by" => Tok::Kw(Kw::By),
                _ => Tok::Ident(word),
            };
            push(&mut out, tok, &mut space);
            continue;
        }

        let two: String = c[i..(i + 2).min(c.len())].iter().collect();
        let (tok, len) = match (two.as_str(), ch) {
            ("->", _) => (Tok::Arrow, 2),
            ("..", _) => (Tok::DotDot, 2),
            (_, '→') => (Tok::Arrow, 1),
            (_, '+') => (Tok::Plus, 1),
            (_, '-') | (_, '−') => (Tok::Minus, 1),
            (_, '*') | (_, '×') | (_, '·') => (Tok::Star, 1),
            (_, '/') | (_, '÷') => (Tok::Slash, 1),
            (_, '^') => (Tok::Caret, 1),
            (_, '%') => (Tok::Percent, 1),
            (_, '!') => (Tok::Bang, 1),
            (_, '(') => {
                depth += 1;
                (Tok::LParen, 1)
            }
            (_, ')') => {
                depth -= 1;
                (Tok::RParen, 1)
            }
            (_, ',') => (Tok::Comma, 1),
            (_, '=') => (Tok::Eq, 1),
            (_, '@') => (Tok::At, 1),
            _ => {
                if let Some(hint) = currency_symbol_hint(&c, i) {
                    return Err(
                        CalqError::new(format!("currency symbols are not used ('{ch}')"))
                            .hint(hint),
                    );
                }
                return Err(CalqError::new(format!("unexpected character '{ch}'"))
                    .hint("operators are + - * / ^ % -> .. @; call explain for the syntax"));
            }
        };
        push(&mut out, tok, &mut space);
        i += len;
    }
    Ok(out)
}

/// Split a batch into statements on `;` and newlines.
pub fn split_statements(src: &str) -> Vec<&str> {
    src.split([';', '\n'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect()
}
