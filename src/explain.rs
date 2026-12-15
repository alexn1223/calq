//! The language reference an agent reads (`explain`) and the data report (`sources`).
//!
//! Every line that starts with two spaces and contains `→` is an example; the test
//! suite evaluates each one, so the reference cannot drift from the engine.

use crate::calendar::{DATA_SNAPSHOT, MARTIAL_LAW};
use crate::error::{CalqError, Result, did_you_mean};
use crate::rates::HttpRates;
use serde_json::json;

pub const TOPICS: &[&str] = &["time", "dates", "workdays", "money", "units", "syntax"];

const CHEAT_SHEET: &str = "\
calq: exact real-world answers for agents. One query per line (or separate with ;).
Each answer has value, text, type, trace (steps), assumptions, warnings, sources.

Time zones (cities, IANA names, UTC; a time without a zone is an error):
  18:30 Kyiv -> New York on 2026-03-29        → 11:30 America/New_York
  2026-03-29T01:30Z -> London                 → 02:30 Europe/London
  2026-03-30 09:00 Kyiv - 2026-03-29 09:00 London → 22 h
Dates (calendar-aware; a clamped month end comes with a warning):
  2026-01-31 + 1 month                        → 2026-02-28
  2026-12-25 - 2026-10-08                     → 78 days
  weekday(2026-12-25)                         → Friday
Working days (UA = law in force: under martial law only weekends are off;
UA_CAL = peacetime holiday calendar; other country codes = weekends only):
  workdays(UA, 2026-12-20..2027-01-10)        → 15
  workdays(UA_CAL, 2026-12-20..2027-01-10)    → 13
  add_workdays(UA, 2026-12-24, 5)             → 2026-12-31
Money (official rates: NBU for UAH pairs, ECB otherwise; @ date, via nbu|ecb):
  100 USD -> UAH @ 2026-03-01                 → 4,320.81 UAH
  100 EUR -> PLN @ 2026-03-01 via ecb         → 422.43 PLN
  12.50 UAH/kg -> USD/kg @ 2026-03-01         → 0.29 USD/kg
Units (exact decimals, data rates, temperatures):
  150 km / 2 h -> mph                         → 46.6 mph
  1.5 GB / 20 Mbps -> min                     → 10 min
  72 degF -> degC                             → 22.22 °C
Numbers:
  1500 + 20%                                  → 1800
  let rate = 43.2081; 100 * rate              → 4320.81
Rules: no thousands separators (1234.5, not 1,234.5); write the zone after a time and
'on YYYY-MM-DD' for the day. Errors come with a hint and suggestions.
More: explain time | dates | workdays | money | units | syntax";

const TIME: &str = "\
Time zones
Zones: city names (Kyiv, London, New York, Hong Kong), IANA names (Europe/Kyiv), UTC,
or an instant with an offset (2026-03-29T01:30Z, 2026-03-29T04:30+03:00).
Abbreviations such as EST, CST or IST are refused as ambiguous: use a city.
A time needs a zone. 'on YYYY-MM-DD' sets the day; without it the day is today in that
zone, stated as an assumption. The tz database is built in (see 'sources').
  18:30 Kyiv -> New York on 2026-03-29        → 11:30 America/New_York
  09:00 London -> Tokyo on 2026-07-01         → 17:00 Asia/Tokyo
  2026-03-29T01:30Z -> Kyiv                   → 04:30 Europe/Kyiv
  2026-03-29 18:30 Kyiv + 2 h                 → 20:30 Europe/Kyiv
  2026-03-30 09:00 Kyiv - 2026-03-29 09:00 London → 22 h
  now -> Tokyo                                → Asia/Tokyo
Daylight saving: a local time that does not exist (clocks jump forward) or happens twice
(clocks go back) is an error that lists the possible instants to choose from.";

const DATES: &str = "\
Dates
Dates are YYYY-MM-DD. Adding months or years keeps the day when it exists and clamps
to the month end otherwise, with a warning. Subtracting dates gives an interval.
  2026-01-31 + 1 month                        → 2026-02-28
  2024-02-29 + 1 year                         → 2025-02-28
  2026-12-15 + 10 days                        → 2026-12-25
  2026-12-25 - 2026-10-08                     → 78 days
  2026-06-01 - 2026-03-15 in weeks            → 11 weeks 1 day
  2026-03-31 - 2026-01-31 in months           → 2 months
  weekday(2026-12-25)                         → Friday
  days_in_month(2028-02-01)                   → 29
  2026-12-15 + 90 days                        → 2027-03-15
'today' and 'now' use the system time zone, stated as an assumption.";

const WORKDAYS: &str = "\
Working days
Regions: UA (the law in force), UA_CAL (peacetime holiday calendar), or any ISO country
code (weekends only; its public holidays are not modelled, stated as an assumption).
UA: since 2022-02-24 martial law suspends public holidays and weekend transfers
(Law 2136-IX art. 6), so only Saturdays and Sundays are off. Dates after the data
snapshot carry a warning that martial law is assumed to continue.
UA_CAL: Labour Code art. 73 holidays, with Orthodox Easter and Trinity, and the rule
that a holiday on a weekend moves to the next working day.
Ranges a..b include both ends.
  workdays(UA, 2026-12-20..2027-01-10)        → 15
  workdays(UA_CAL, 2026-12-20..2027-01-10)    → 13
  add_workdays(UA, 2026-12-24, 5)             → 2026-12-31
  is_workday(UA, 2026-12-25)                  → true
  is_workday(UA_CAL, 2026-12-25)              → false
  holidays(UA_CAL, 2027)                      → 2027-05-02
  workdays(PL, 2026-12-01..2026-12-31)        → 23";

const MONEY: &str = "\
Money
Amounts are a number and an ISO code: 100 USD, 12.50 UAH/kg (lower case is accepted).
Rates are official and dated: the NBU (bank.gov.ua) for pairs with UAH, ECB reference
rates (data-api.ecb.europa.eu) for other pairs it publishes, otherwise a cross through UAH.
'@ YYYY-MM-DD' picks the rate date; without it the latest rate is used, stated as an
assumption. 'via nbu' or 'via ecb' forces the source. The ECB publishes on working days
only, so a weekend uses the last earlier rate, stated as an assumption.
The trace shows each leg with its rate and date. Rates are cached on disk; with --offline
or no network the cache is used and an older rate comes with a warning.
  100 USD -> UAH @ 2026-03-01                 → 4,320.81 UAH
  100 EUR -> PLN @ 2026-03-01 via ecb         → 422.43 PLN
  100 USD -> EUR @ 2026-03-01                 → 84.71 EUR
  12.50 UAH/kg -> USD/kg @ 2026-03-01         → 0.29 USD/kg
  5 kg * 12.50 UAH/kg                         → 62.50 UAH
Different currencies are not added directly: write (5 EUR -> USD) + 100 USD.";

const UNITS: &str = "\
Units
Exact decimal arithmetic. A unit follows its number: 5 kg, 9.8 m/s^2, 12.50 UAH/kg.
length m km cm mm um mi yd ft inch nmi | mass kg g mg t lb oz | volume l ml gal
area ha acre m^2 | time s ms min h day week | speed kmh mph kn
data B kB MB GB TB KiB MiB GiB TiB bit kbit Mbit Gbit Mbps | temperature K degC degF
Temperatures are converted but not added. Months and years have no fixed length:
use them on dates.
  150 km / 2 h                                → 75 km/h
  150 km / 2 h -> mph                         → 46.6 mph
  9.8 m/s^2 * 2 s                             → 19.6 m/s
  1.5 GB / 20 Mbps -> min                     → 10 min
  1 GiB -> MB                                 → 1073.74 MB
  72 degF -> degC                             → 22.22 °C
  2h 30min -> min                             → 150 min
  2 ha -> m^2                                 → 20000 m^2";

const SYNTAX: &str = "\
Syntax
One statement per line or separated by ';'. Each gets its own answer, and a failing
line does not stop the others. 'let name = expr' keeps a value for the next lines.
Operators: + - * / ^ and parentheses; 1500 + 20%, 20% of 1500; a..b for date ranges.
Conversion: expr -> target (or 'in', 'to'). Money takes '@ date' and 'via nbu|ecb';
times take 'on date'. Quantities written side by side add up: 2h 30min.
Numbers use a dot for decimals and no thousands separators.
Functions: weekday days_in_month round abs min max workdays add_workdays is_workday holidays
Errors: {ok:false, error, hint, suggestions}; suggestions hold close names to retry with.
  2 + 2 * 3                                   → 8
  20% of 1500                                 → 300
  let price = 1200; price * 3                 → 3600
  round(2.345, 2)                             → 2.35
  max(3, 7, 5)                                → 7
  10 / 3                                      → 3.333";

/// The cheat sheet (no topic) or one topic's reference.
pub fn text(topic: Option<&str>) -> Result<String> {
    let doc = match topic.map(|t| t.trim().to_lowercase()) {
        None => CHEAT_SHEET,
        Some(t) => match t.as_str() {
            "" | "all" => CHEAT_SHEET,
            "time" | "zones" | "tz" => TIME,
            "dates" | "date" => DATES,
            "workdays" | "holidays" => WORKDAYS,
            "money" | "currency" | "rates" => MONEY,
            "units" | "unit" => UNITS,
            "syntax" => SYNTAX,
            other => {
                return Err(CalqError::new(format!("unknown topic '{other}'"))
                    .hint(format!("topics: {}", TOPICS.join(", ")))
                    .suggest(did_you_mean(other, TOPICS)));
            }
        },
    };
    Ok(doc.to_string())
}

/// Data versions, the holiday rules in force and what the rate cache holds.
pub fn sources_json(rates: &HttpRates) -> serde_json::Value {
    let (entries, newest) = rates.cache_stats();
    let martial: Vec<_> = MARTIAL_LAW
        .iter()
        .map(|(from, to)| json!({"from": from.to_string(), "to": to.map(|d| d.to_string())}))
        .collect();
    json!({
        "calq": env!("CARGO_PKG_VERSION"),
        "tzdb": {"version": jiff_tzdb::VERSION, "embedded": true},
        "holidays": {
            "snapshot": DATA_SNAPSHOT.to_string(),
            "martial_law": martial,
            "UA": "Law 2136-IX art. 6 part 6: during martial law article 73 holidays and weekend transfers are suspended",
            "UA_CAL": "Labour Code of Ukraine art. 73 and art. 67, peacetime rules",
            "other": "any ISO 3166 code: weekends only"
        },
        "rates": {
            "sources": [
                {"name": "NBU", "url": "https://bank.gov.ua/NBUStatService/v1/statdirectory/exchange", "used_for": "pairs with UAH, crosses"},
                {"name": "ECB", "url": "https://data-api.ecb.europa.eu/service/data/EXR", "used_for": "other pairs it publishes"}
            ],
            "cache_path": rates.cache_path().display().to_string(),
            "cached_entries": entries,
            "newest": newest.iter().map(|(k, d)| (k.to_string(), json!(d.to_string()))).collect::<serde_json::Map<_, _>>(),
            "offline": rates.offline(),
            "cache_error": rates.cache_error()
        }
    })
}
