//! The language reference an agent reads (`explain`) and the data report (`sources`).
//!
//! Every line that starts with two spaces and contains `→` is an example; the test
//! suite evaluates each one, so the reference cannot drift from the engine.

use crate::calendar::{DATA_SNAPSHOT, MARTIAL_LAW};
use crate::error::{CalqError, Result, did_you_mean};
use crate::rates::HttpRates;
use serde_json::json;

pub const TOPICS: &[&str] = &[
    "time", "dates", "workdays", "money", "finance", "units", "math", "calculus", "syntax",
];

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
Deposits and loans (rates with %, terms with a unit; conventions stated):
  interest(5000 EUR, 4%, 180 days)            → 98.63 EUR
  annuity(100000 USD, 12%, 12)                → 8,884.88 USD
Units (exact decimals, data rates, temperatures):
  150 km / 2 h -> mph                         → 46.6 mph
  1.5 GB / 20 Mbps -> min                     → 10 min
  72 degF -> degC                             → 22.22 °C
Math (exact when possible; otherwise ≈ with the estimated error stated):
  sqrt(2) * sin(30 deg)                       → 0.707106781186
  integral(e^(-x), x, 0, inf)                 → 1
  ode(y' = -2*y, y(0) = 1, y(3))              → 0.002478752
Numbers:
  1500 + 20%                                  → 1800
  let rate = 43.2081; 100 * rate              → 4320.81
Rules: no thousands separators (1234.5, not 1,234.5); write the zone after a time and
'on YYYY-MM-DD' for the day. Errors come with a hint and suggestions.
More: explain time | dates | workdays | money | finance | units | math | calculus | syntax";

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

const FINANCE: &str = "\
Deposits and loans
Rates take %: 4.5% (a plain 4.5 is refused as ambiguous; 0.045 is accepted).
No country's taxes or bank's rates are built in: pass them, or keep them with let.
Amounts keep their currency. Terms: N days, N months, N years, or a date range a..b.
Each answer states its convention as an assumption; nothing is rounded until shown.
interest(amount, rate, term[, basis]): simple interest, no capitalisation.
Days count as days/365 (basis 360, 365 or 366 as a 4th argument), months as
months/12, a..b as actual/actual: days in each calendar year over 365 or 366, last day out.
compound(amount, rate, term, n): interest added n times a year; returns the interest.
after_tax(amount, tax1, tax2, ...): taxes on the same base add up (15% + 5% = 20%).
annuity(amount, annual_rate, months): equal monthly payment.
diff_payment(amount, annual_rate, months, k): k-th payment, principal in equal parts.
flat_payment(amount, monthly_commission, months): amount/months + amount × commission.
Overpayment: payment × months − amount (exact, before rounding).
  interest(5000 EUR, 4%, 180 days)            → 98.63 EUR
  interest(10000 USD, 7%, 2027-12-01..2028-12-01) → 700.16 USD
  interest(36000 USD, 10%, 90 days, 360)      → 900.00 USD
  compound(10000 USD, 12%, 12 months, 12)     → 1,268.25 USD
  let tax = 20%; after_tax(interest(5000 EUR, 4%, 180 days), tax) → 78.90 EUR
  after_tax(interest(5000 EUR, 4%, 180 days), 15%, 5%) → 78.90 EUR
  annuity(100000 USD, 12%, 12)                → 8,884.88 USD
  annuity(100000 USD, 12%, 12) * 12 - 100000 USD → 6,618.55 USD
  diff_payment(120000 USD, 12%, 12, 1)        → 11,200.00 USD
  flat_payment(3000 EUR, 2.5%, 12)            → 325.00 EUR
  flat_payment(1000 EUR, 1%, 3) * 3 - 1000 EUR → 30.00 EUR";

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

const MATH: &str = "\
Math functions
Exact when the result is exact (sqrt(16) = 4, 10! = 3628800); otherwise approximate:
a 64-bit float whose text starts with ≈ and whose assumptions state the estimated
error. Only the digits the error supports are shown, so sin(pi) is 0 (±9e-16).
Numbers beyond the exact range (1e30, 6.626e-34) become approximate, with a note.
  sqrt(2)                                     → 1.41421356237
  sqrt(16 m^2)                                → 4 m
  cbrt(-8)                                    → -2
  root(81, 4)                                 → 3
  2^0.5                                       → 1.41421356237
  ln(e)                                       → 1
  log10(1000)                                 → 3
  log(8, 2)                                   → 3
  exp(1)                                      → 2.718281828459
  sin(30 deg)                                 → 0.5
  sin(pi)                                     → 0
  atan2(1, 1) -> deg                          → 45 deg
  1 rad -> deg                                → 57.29577951
  5!                                          → 120
  binom(50, 25)                               → 126410606437752
  mod(-7, 3)                                  → 2
  10^30                                       → 1e30
Functions: sqrt cbrt root exp ln log10 log2 log(x, base) sin cos tan asin acos atan
atan2 sinh cosh tanh asinh acosh atanh floor ceil sign mod factorial (n!) binom perm.
Constants: pi, e. Angles: deg (°) and rad; a plain number in sin/cos/tan is radians.
log(x) alone is refused (ln or log10?). sqrt(-1) and ln(-1) are errors: no complex
numbers.";

const CALCULUS: &str = "\
Calculus (numeric, plain numbers only; each result states its estimated error)
diff(expr, x, at[, order]) is a derivative at a point (order 1 to 4).
integral(expr, x, a, b) is a definite integral; bounds may be inf or -inf.
solve(lhs = rhs, x[, lo..hi]) finds the roots where the curve crosses zero, scanning
20001 points of the range (default -1000..1000); roots closer than a scan step can be missed.
  diff(x^3, x, 2)                             → 12
  diff(sin(x), x, 0, 2)                       → 0
  integral(sin(x), x, 0, pi)                  → 2
  integral(e^(-x^2), x, -inf, inf)            → 1.7724538509
  solve(x^3 = 2 + x, x)                       → 1.52137970680
  solve(x^2 = 2, x)                           → -1.4142135623731, 1.4142135623731
Differential equations (initial value problems): one equation per unknown for its
highest derivative, initial values at one point, and the target value or a table.
The variable is the free name in the equations (t or x).
  ode(y' = -2*y, y(0) = 1, y(3))              → 0.002478752
  ode(y'' = -y, y(0) = 0, y'(0) = 1, y(pi/2)) → 1
  ode(x' = y, y' = -x, x(0) = 1, y(0) = 0, x(pi)) → -1
  ode(y' = t, y(0) = 0, y(0..2 by 1))         → y(0) = 0, y(1) = 0.5, y(2) = 2
check substitutes a proposed solution into the equation at 41 points. Free constants
(C, C1, A, k) are tried at several values, or fitted to initial values if given.
  check(y = C*e^(-2*x), y' = -2*y)            → true
  check(y = C*e^(2*x), y' = -2*y)             → false
  check(y = C1*sin(x) + C2*cos(x), y'' = -y, y(0) = 2, y'(0) = 3) → true
No symbolic algebra: derive the formula yourself, then check it here. Write 2*x, not
2x (2t would read as 2 tonnes). A solution that blows up, or a stiff problem, is an
error that says so.";

const SYNTAX: &str = "\
Syntax
One statement per line or separated by ';'. Each gets its own answer, and a failing
line does not stop the others. 'let name = expr' keeps a value for the next lines.
Operators: + - * / ^ and parentheses; 1500 + 20%, 20% of 1500; a..b for date ranges.
Conversion: expr -> target (or 'in', 'to'). Money takes '@ date' and 'via nbu|ecb';
times take 'on date'. Quantities written side by side add up: 2h 30min.
Numbers use a dot for decimals and no thousands separators.
Functions: weekday days_in_month round abs min max workdays add_workdays is_workday holidays
interest compound after_tax annuity diff_payment flat_payment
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
            "finance" | "deposit" | "deposits" | "loan" | "loans" | "interest" => FINANCE,
            "units" | "unit" => UNITS,
            "math" | "functions" | "trig" | "log" => MATH,
            "calculus" | "ode" | "odes" | "integral" | "derivative" | "solve" | "check" => CALCULUS,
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
