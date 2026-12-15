//! Exchange rates. The engine sees rates only through `RateSource`, so it stays free of I/O.

use crate::error::{CalqError, Result};
use jiff::civil::Date;
use rust_decimal::Decimal;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// National Bank of Ukraine: UAH per 1 unit of currency, published for every calendar day.
    Nbu,
    /// European Central Bank: units of currency per 1 EUR, working days only.
    Ecb,
}

impl Source {
    pub fn name(&self) -> &'static str {
        match self {
            Source::Nbu => "NBU",
            Source::Ecb => "ECB",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RatePoint {
    pub source: Source,
    /// NBU: UAH per 1 `currency`. ECB: `currency` per 1 EUR.
    pub per_unit: Decimal,
    pub currency: String,
    pub requested: Option<Date>,
    pub published: Date,
    /// Taken from the cache when a fresh value was asked for but could not be fetched.
    pub stale: bool,
}

pub trait RateSource {
    /// `date: None` means the latest available rate.
    fn rate(&self, src: Source, currency: &str, date: Option<Date>) -> Result<RatePoint>;
}

/// Rates from a map, for tests and for offline use. ECB lookups fall back to the
/// last earlier date within 7 days, like the real ECB series.
#[derive(Debug, Default, Clone)]
pub struct FixedRates {
    map: HashMap<(Source, String), Vec<(Date, Decimal)>>,
    latest: Option<Date>,
}

impl FixedRates {
    pub fn empty() -> Self {
        FixedRates::default()
    }

    pub fn with(mut self, src: Source, currency: &str, date: Date, per_unit: Decimal) -> Self {
        let list = self.map.entry((src, currency.to_string())).or_default();
        list.push((date, per_unit));
        list.sort();
        if self.latest.is_none_or(|l| date > l) {
            self.latest = Some(date);
        }
        self
    }
}

impl RateSource for FixedRates {
    fn rate(&self, src: Source, currency: &str, date: Option<Date>) -> Result<RatePoint> {
        let missing = || {
            CalqError::new(format!(
                "no {} rate for {currency}{}",
                src.name(),
                date.map(|d| format!(" on {d}")).unwrap_or_default()
            ))
            .hint(format!(
                "latest available date: {}",
                self.latest
                    .map(|d| d.to_string())
                    .unwrap_or_else(|| "none".into())
            ))
        };
        let list = self
            .map
            .get(&(src, currency.to_string()))
            .ok_or_else(missing)?;
        let pick = match date {
            None => list.last().copied(),
            Some(d) => {
                let window = if src == Source::Ecb { 7 } else { 0 };
                list.iter()
                    .rev()
                    .find(|(pd, _)| {
                        *pd <= d
                            && d.since(*pd)
                                .map(|s| s.get_days() <= window)
                                .unwrap_or(false)
                    })
                    .copied()
            }
        };
        let (published, per_unit) = pick.ok_or_else(missing)?;
        Ok(RatePoint {
            source: src,
            per_unit,
            currency: currency.to_string(),
            requested: date,
            published,
            stale: false,
        })
    }
}

// ---------------------------------------------------------------------------
// Conversion

use crate::answer::Notes;
use crate::ast::UnitExpr;
use crate::error::did_you_mean;
use crate::num;
use crate::units;
use crate::value::{Dims, Quantity};

/// Currencies the ECB publishes reference rates for (per 1 EUR), plus EUR itself.
pub const ECB_CURRENCIES: &[&str] = &[
    "AUD", "BRL", "CAD", "CHF", "CNY", "CZK", "DKK", "EUR", "GBP", "HKD", "HUF", "IDR", "ILS",
    "INR", "ISK", "JPY", "KRW", "MXN", "MYR", "NOK", "NZD", "PHP", "PLN", "RON", "SEK", "SGD",
    "THB", "TRY", "USD", "ZAR",
];

impl Source {
    fn pivot(&self) -> &'static str {
        match self {
            Source::Nbu => "UAH",
            Source::Ecb => "EUR",
        }
    }
    fn long_name(&self) -> &'static str {
        match self {
            Source::Nbu => "NBU official rate (bank.gov.ua)",
            Source::Ecb => "ECB reference rate (data-api.ecb.europa.eu)",
        }
    }
}

pub fn parse_source(raw: &str) -> Result<Source> {
    match raw.to_ascii_lowercase().as_str() {
        "nbu" => Ok(Source::Nbu),
        "ecb" => Ok(Source::Ecb),
        _ => Err(CalqError::new(format!("unknown rate source '{raw}'"))
            .hint("sources: nbu (National Bank of Ukraine), ecb (European Central Bank)")
            .suggest(did_you_mean(raw, &["nbu", "ecb"]))),
    }
}

/// Spec routing: UAH pairs use NBU; other pairs use ECB when it publishes both
/// currencies, otherwise they cross through UAH with NBU. `via` forces the source.
fn route(from: &str, to: &str, via: Option<Source>) -> Result<Source> {
    let ecb = |c: &str| ECB_CURRENCIES.contains(&c);
    match via {
        Some(Source::Ecb) => {
            for c in [from, to] {
                if !ecb(c) {
                    let hint = if c == "UAH" {
                        "UAH rates come from the NBU: drop 'via ecb'".to_string()
                    } else {
                        format!(
                            "try 'via nbu'; ECB currencies: {}",
                            ECB_CURRENCIES.join(" ")
                        )
                    };
                    return Err(
                        CalqError::new(format!("the ECB does not publish a rate for {c}"))
                            .hint(hint),
                    );
                }
            }
            Ok(Source::Ecb)
        }
        Some(s) => Ok(s),
        None if from == "UAH" || to == "UAH" => Ok(Source::Nbu),
        None if ecb(from) && ecb(to) => Ok(Source::Ecb),
        None => Ok(Source::Nbu),
    }
}

/// The single currency in `d` with its exponent. Two or more currencies is an error.
fn single_currency(d: &Dims) -> Result<Option<(String, i8)>> {
    match d.cur.len() {
        0 => Ok(None),
        1 => Ok(d.cur.iter().next().map(|(k, v)| (k.clone(), *v))),
        _ => Err(CalqError::new(format!(
            "a quantity with several currencies ({}) cannot be converted",
            d.cur.keys().cloned().collect::<Vec<_>>().join(", ")
        ))
        .hint("convert each amount first: (5 EUR -> USD) + 100 USD")),
    }
}

fn without_currency(d: &Dims) -> Dims {
    Dims {
        base: d.base,
        cur: Default::default(),
    }
}

fn replace_currency(u: &UnitExpr, old: &str, new: &str) -> UnitExpr {
    UnitExpr(
        u.0.iter()
            .map(|(n, e)| (if n == old { new.to_string() } else { n.clone() }, *e))
            .collect(),
    )
}

/// Convert `q` to `target`, using exchange rates when the currency changes.
/// `date: None` means the latest available rate.
pub fn convert_quantity(
    q: &Quantity,
    target: &UnitExpr,
    date: Option<Date>,
    via: Option<Source>,
    rates: &dyn RateSource,
    notes: &mut Notes,
) -> Result<Quantity> {
    let (_, td) = units::factor_of(target)?;
    let from = single_currency(&q.dims)?;
    let to = single_currency(&td)?;
    match (from, to) {
        (Some((f, fe)), Some((t, te)))
            if f != t && fe == te && without_currency(&q.dims) == without_currency(&td) =>
        {
            if fe.abs() != 1 {
                return Err(CalqError::new(format!(
                    "cannot convert a currency raised to the power {fe}"
                )));
            }
            // First fix the non-money units (kg -> g), keeping the source currency.
            let mid = replace_currency(target, &t, &f);
            let base = units::convert_to(q, &mid, notes)?;
            let value = exchange(base.value, &mid, &f, &t, fe, date, via, rates, notes)?;
            Ok(Quantity {
                value,
                dims: td,
                display: Some(target.clone()),
            })
        }
        (from, _) => {
            if (date.is_some() || via.is_some()) && from.is_none() {
                return Err(CalqError::new(
                    "'@ date' and 'via' set an exchange rate, but this is not money",
                )
                .hint("use them on currency conversions: 100 USD -> UAH @ 2026-03-01"));
            }
            units::convert_to(q, target, notes)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn exchange(
    v: Decimal,
    unit: &UnitExpr,
    from: &str,
    to: &str,
    exp: i8,
    date: Option<Date>,
    via: Option<Source>,
    rates: &dyn RateSource,
    notes: &mut Notes,
) -> Result<Decimal> {
    let src = route(from, to, via)?;
    let pivot = src.pivot();
    // Each leg: (currency in, currency out, currency whose rate is used, into pivot?)
    let mut legs = Vec::new();
    if from != pivot {
        legs.push((from, pivot, from, true));
    }
    if to != pivot {
        legs.push((pivot, to, to, false));
    }
    let mut v = v;
    for (cur_in, cur_out, rate_of, into_pivot) in legs {
        let p = rates.rate(src, rate_of, date)?;
        note_rate(&p, date, notes);
        // NBU quotes UAH per unit, ECB quotes units per EUR: going into the pivot,
        // NBU multiplies and ECB divides; coming out it is the other way round.
        let multiply = ((src == Source::Nbu) == into_pivot) != (exp < 0);
        let out = if multiply {
            num::mul(v, p.per_unit)?
        } else {
            // A rate has 4-6 significant digits, so a 28-digit rounding note is noise here.
            num::div_exact(v, p.per_unit, &mut Notes::default())?
        };
        notes.trace(format!(
            "{} {} {} {} = {} {} ({} {})",
            num::fmt_short(v, 6),
            units::unit_string(&replace_currency(unit, from, cur_in)),
            if multiply { "×" } else { "÷" },
            num::fmt(p.per_unit),
            num::fmt_short(out, 6),
            units::unit_string(&replace_currency(unit, from, cur_out)),
            src.name(),
            p.published
        ));
        v = out;
    }
    Ok(v)
}

fn note_rate(p: &RatePoint, date: Option<Date>, notes: &mut Notes) {
    let src = p.source.name();
    match date {
        None => notes.assume(format!(
            "{src} rate date {} (latest available); add '@ YYYY-MM-DD' for another day",
            p.published
        )),
        Some(d) if d != p.published && !p.stale => notes.assume(format!(
            "{src} has no {} rate for {d} (a weekend or holiday, or not published yet); used {}, the last one before it",
            p.currency, p.published
        )),
        _ => {}
    }
    if p.stale {
        notes.warn(format!(
            "could not fetch a fresh {src} rate for {}: using the cached one from {}",
            p.currency, p.published
        ));
    }
    notes.source(format!(
        "{}: {} {}",
        p.source.long_name(),
        p.currency,
        p.published
    ));
}
