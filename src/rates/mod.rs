//! Live exchange rates from the NBU and the ECB, with a JSON cache on disk.
//!
//! Cache keys look like `nbu:USD:2026-03-01` or `ecb:PLN:latest`. Rates for past
//! dates never change, so they are kept forever; anything for today or "latest"
//! expires after an hour. When the network fails (or `--offline`), the nearest
//! earlier cached date is used and marked stale.

use crate::error::{CalqError, Result};
use crate::money::{RatePoint, RateSource, Source};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::Duration;

const FRESH_SECS: i64 = 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Entry {
    rate: String,
    published: String,
    /// Unix seconds when it was fetched.
    fetched: i64,
}

pub struct HttpRates {
    cache_path: PathBuf,
    offline: bool,
    cache: RefCell<Option<BTreeMap<String, Entry>>>,
    /// Why the cache file could not be read, if it exists but is unreadable.
    cache_error: RefCell<Option<String>>,
}

/// `$XDG_CACHE_HOME/calq/rates.json`, else `~/.cache/calq/rates.json`.
pub fn default_cache_path() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("calq").join("rates.json")
}

fn key_prefix(src: Source, currency: &str) -> String {
    format!("{}:{currency}:", src.name().to_ascii_lowercase())
}

fn now_secs() -> i64 {
    jiff::Timestamp::now().as_second()
}

fn today_utc() -> Date {
    jiff::Timestamp::now()
        .to_zoned_datetime(TimeZone::UTC)
        .date()
}

fn today_kyiv() -> Date {
    let kyiv = TimeZone::get("Europe/Kyiv").unwrap_or(TimeZone::UTC);
    jiff::Timestamp::now().to_zoned_datetime(kyiv).date()
}

/// A cached rate never changes again when it was published for the exact date asked,
/// or when it was fetched after that date had ended (UTC). Anything else, including
/// today and "latest", may still change and expires after an hour.
pub fn is_permanent(published: Date, fetched: i64, date: Option<Date>, today: Date) -> bool {
    let Some(d) = date else { return false };
    if d >= today {
        return false;
    }
    let day_over = d
        .tomorrow()
        .ok()
        .and_then(|t| t.to_zoned_datetime(TimeZone::UTC).ok())
        .map(|z| z.timestamp().as_second());
    published == d || day_over.is_some_and(|end| fetched >= end)
}

fn on(date: Option<Date>) -> String {
    date.map(|d| format!(" on {d}")).unwrap_or_default()
}

impl HttpRates {
    pub fn new(cache_path: PathBuf, offline: bool) -> Self {
        HttpRates {
            cache_path,
            offline,
            cache: RefCell::new(None),
            cache_error: RefCell::new(None),
        }
    }

    pub fn cache_path(&self) -> &Path {
        &self.cache_path
    }

    pub fn offline(&self) -> bool {
        self.offline
    }

    /// Number of cached rates and the newest publication date per source ("NBU", "ECB").
    pub fn cache_stats(&self) -> (usize, BTreeMap<&'static str, Date>) {
        self.with_cache(|c| {
            let mut newest: BTreeMap<&'static str, Date> = BTreeMap::new();
            for (k, e) in c.iter() {
                let src = if k.starts_with("nbu:") { "NBU" } else { "ECB" };
                if let Ok(d) = e.published.parse::<Date>() {
                    let slot = newest.entry(src).or_insert(d);
                    if d > *slot {
                        *slot = d;
                    }
                }
            }
            (c.len(), newest)
        })
    }

    /// Read the cache file; a missing file is an empty cache, an unreadable one is
    /// reported through `cache_error` and treated as empty.
    fn load(&self) -> BTreeMap<String, Entry> {
        match std::fs::read_to_string(&self.cache_path) {
            Err(_) => BTreeMap::new(),
            Ok(s) => serde_json::from_str(&s).unwrap_or_else(|e| {
                *self.cache_error.borrow_mut() = Some(format!("unreadable, ignored: {e}"));
                BTreeMap::new()
            }),
        }
    }

    pub fn cache_error(&self) -> Option<String> {
        self.with_cache(|_| ());
        self.cache_error.borrow().clone()
    }

    fn with_cache<T>(&self, f: impl FnOnce(&mut BTreeMap<String, Entry>) -> T) -> T {
        let mut slot = self.cache.borrow_mut();
        let cache = slot.get_or_insert_with(|| self.load());
        f(cache)
    }
    fn store(&self, key: String, published: Date, rate: Decimal) {
        let entry = Entry {
            rate: rate.to_string(),
            published: published.to_string(),
            fetched: now_secs(),
        };
        // Merge with what is on disk now: another calq process may have written since
        // we loaded, and its entries must survive our write.
        let mut merged = self.load();
        merged.insert(key, entry);
        let json = serde_json::to_string(&merged).ok();
        *self.cache.borrow_mut() = Some(merged);
        // A cache that cannot be written only costs a refetch next time.
        if let (Some(json), Some(dir)) = (json, self.cache_path.parent()) {
            let _ = std::fs::create_dir_all(dir);
            let tmp = self
                .cache_path
                .with_extension(format!("json.{}.tmp", std::process::id()));
            if std::fs::write(&tmp, json).is_ok()
                && std::fs::rename(&tmp, &self.cache_path).is_err()
            {
                let _ = std::fs::remove_file(&tmp);
            }
        }
    }

    /// Put a rate into the cache as if it had been fetched (tests and tools).
    #[doc(hidden)]
    pub fn store_entry(&self, key: &str, published: Date, rate: Decimal) {
        self.store(key.to_string(), published, rate);
    }
    fn point(
        src: Source,
        currency: &str,
        date: Option<Date>,
        e: &Entry,
        stale: bool,
    ) -> Option<RatePoint> {
        Some(RatePoint {
            source: src,
            per_unit: Decimal::from_str(&e.rate).ok()?,
            currency: currency.to_string(),
            requested: date,
            published: e.published.parse().ok()?,
            stale,
        })
    }

    /// The nearest cached rate on or before `date` (any date for "latest").
    fn fallback(&self, src: Source, currency: &str, date: Option<Date>) -> Option<RatePoint> {
        let prefix = key_prefix(src, currency);
        self.with_cache(|c| {
            c.iter()
                .filter(|(k, _)| k.starts_with(&prefix))
                .filter_map(|(_, e)| Self::point(src, currency, date, e, true))
                .filter(|p| date.is_none_or(|d| p.published <= d))
                .max_by_key(|p| p.published)
        })
    }

    fn fetch(&self, src: Source, currency: &str, date: Option<Date>) -> FetchResult {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(5)))
            .user_agent(concat!("calq/", env!("CARGO_PKG_VERSION")))
            .build()
            .into();
        let url = match (src, date) {
            (Source::Nbu, Some(d)) => format!(
                "https://bank.gov.ua/NBUStatService/v1/statdirectory/exchange?valcode={currency}&date={}&json",
                d.strftime("%Y%m%d")
            ),
            // Without a date the NBU may already return tomorrow's rate; "latest" means
            // the rate in effect today in Kyiv.
            (Source::Nbu, None) => format!(
                "https://bank.gov.ua/NBUStatService/v1/statdirectory/exchange?valcode={currency}&date={}&json",
                today_kyiv().strftime("%Y%m%d")
            ),
            (Source::Ecb, Some(d)) => format!(
                "https://data-api.ecb.europa.eu/service/data/EXR/D.{currency}.EUR.SP00.A?startPeriod={}&endPeriod={d}&format=csvdata",
                d.checked_sub(jiff::Span::new().days(7)).unwrap_or(d)
            ),
            (Source::Ecb, None) => format!(
                "https://data-api.ecb.europa.eu/service/data/EXR/D.{currency}.EUR.SP00.A?lastNObservations=1&format=csvdata"
            ),
        };
        let body = match agent.get(&url).call() {
            Ok(mut resp) => match resp.body_mut().read_to_string() {
                Ok(b) => b,
                Err(e) => return FetchResult::NetError(e.to_string()),
            },
            // The ECB answers 404 when a series has no data in the window.
            Err(ureq::Error::StatusCode(404)) => return FetchResult::NoData,
            Err(e) => return FetchResult::NetError(e.to_string()),
        };
        let parsed = match src {
            Source::Nbu => parse_nbu_json(&body),
            Source::Ecb => Ok(parse_ecb_csv(&body, date)),
        };
        match parsed {
            Ok(Some((d, v))) => FetchResult::Found(d, v),
            Ok(None) => FetchResult::NoData,
            Err(e) => FetchResult::NetError(e.message),
        }
    }
}

enum FetchResult {
    Found(Date, Decimal),
    NoData,
    NetError(String),
}

impl RateSource for HttpRates {
    fn rate(&self, src: Source, currency: &str, date: Option<Date>) -> Result<RatePoint> {
        let today = today_utc();
        // The NBU sets tomorrow's rate in the afternoon (Kyiv); nothing exists past that.
        let local_today = match src {
            Source::Nbu => today_kyiv(),
            Source::Ecb => today,
        };
        if let Some(d) = date {
            if d > local_today.tomorrow().unwrap_or(local_today) {
                return Err(CalqError::new(format!(
                    "no {} rate for {currency} on {d}: that date is in the future",
                    src.name()
                ))
                .hint(format!(
                    "latest available date: {local_today} (drop '@ date' to use the latest rate)"
                )));
            }
        }
        let key = format!(
            "{}{}",
            key_prefix(src, currency),
            date.map(|d| d.to_string())
                .unwrap_or_else(|| "latest".into())
        );
        let cached = self.with_cache(|c| c.get(&key).cloned());
        if let Some(e) = &cached {
            if let Some(p) = Self::point(src, currency, date, e, false) {
                if is_permanent(p.published, e.fetched, date, today)
                    || now_secs() - e.fetched < FRESH_SECS
                {
                    return Ok(p);
                }
                if self.offline {
                    // Served only because we cannot refresh it: say so.
                    return Ok(RatePoint { stale: true, ..p });
                }
            }
        }
        let net_error = if self.offline {
            "offline mode".to_string()
        } else {
            match self.fetch(src, currency, date) {
                FetchResult::Found(published, rate) => {
                    self.store(key, published, rate);
                    return Ok(RatePoint {
                        source: src,
                        per_unit: rate,
                        currency: currency.to_string(),
                        requested: date,
                        published,
                        stale: false,
                    });
                }
                FetchResult::NoData => {
                    return Err(CalqError::new(format!(
                        "no {} rate for {currency}{}",
                        src.name(),
                        on(date)
                    ))
                    .hint(match src {
                        Source::Nbu => "the NBU publishes about 40 currencies; check the code, or drop '@ date' for the latest rate".to_string(),
                        Source::Ecb => format!(
                            "the ECB publishes {}; try 'via nbu'",
                            crate::money::ECB_CURRENCIES.join(" ")
                        ),
                    }));
                }
                FetchResult::NetError(e) => e,
            }
        };
        if let Some(p) = self.fallback(src, currency, date) {
            return Ok(p);
        }
        let hint = if self.offline {
            "offline and nothing cached for it: run once without --offline to fill the cache"
                .to_string()
        } else {
            format!("could not fetch it ({net_error}) and nothing is cached; try again later")
        };
        Err(CalqError::new(format!("no {} rate for {currency}{}", src.name(), on(date))).hint(hint))
    }
}

/// NBU JSON: `[{"rate":45.2543,"cc":"USD","exchangedate":"13.12.2026"}]`; `[]` means no rate.
pub fn parse_nbu_json(body: &str) -> Result<Option<(Date, Decimal)>> {
    let bad = |what: &str| CalqError::new(format!("unexpected NBU response: {what}"));
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| bad(&e.to_string()))?;
    let Some(row) = v.as_array().and_then(|a| a.first()) else {
        return Ok(None);
    };
    let rate = row
        .get("rate")
        .and_then(|r| r.as_number())
        .ok_or_else(|| bad("no rate"))?;
    let rate = Decimal::from_str(&rate.to_string())
        .or_else(|_| Decimal::from_scientific(&rate.to_string()))
        .map_err(|_| bad("rate is not a number"))?;
    let date = row
        .get("exchangedate")
        .and_then(|d| d.as_str())
        .and_then(|s| Date::strptime("%d.%m.%Y", s).ok())
        .ok_or_else(|| bad("no exchangedate"))?;
    Ok(Some((date, rate)))
}

/// Split one CSV line, honouring double quotes.
fn csv_fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            ',' if !quoted => out.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// ECB csvdata: the last row whose TIME_PERIOD is on or before `date` (any row for `None`).
pub fn parse_ecb_csv(body: &str, date: Option<Date>) -> Option<(Date, Decimal)> {
    let mut lines = body.lines();
    let header = csv_fields(lines.next()?);
    let ti = header.iter().position(|h| h == "TIME_PERIOD")?;
    let vi = header.iter().position(|h| h == "OBS_VALUE")?;
    lines
        .filter(|l| !l.trim().is_empty())
        .filter_map(|l| {
            let f = csv_fields(l);
            let d: Date = f.get(ti)?.parse().ok()?;
            let v = Decimal::from_str(f.get(vi)?).ok()?;
            Some((d, v))
        })
        .filter(|(d, _)| date.is_none_or(|lim| *d <= lim))
        .max_by_key(|(d, _)| *d)
}
