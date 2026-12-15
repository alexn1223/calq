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
