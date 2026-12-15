//! Working days and holidays.
//!
//! `UA` follows the law in force: while martial law lasts, part 6 of article 6 of
//! Law 2136-IX suspends article 73 of the Labour Code (public holidays) and the
//! weekend-transfer rule, so only weekends are days off. `UA_CAL` applies the
//! article 73 calendar as in peacetime. Any other country code means weekends only.

use crate::answer::Notes;
use crate::ast::Expr;
use crate::error::{CalqError, Result, did_you_mean};
use crate::eval::Evaluator;
use crate::functions::{arity, expect_date};
use crate::num;
use crate::value::{Quantity, Value};
use jiff::ToSpan;
use jiff::civil::{Date, Weekday, date};

/// Periods of martial law: (start, end). `None` = still in force at the data snapshot.
pub const MARTIAL_LAW: &[(Date, Option<Date>)] = &[(date(2022, 2, 24), None)];
/// The date the holiday and martial-law data was last checked.
pub const DATA_SNAPSHOT: Date = date(2026, 12, 15);
const MARTIAL_SOURCE: &str = "Law 2136-IX art. 6 part 6: article 73 holidays are working days during martial law (in force since 2022-02-24)";

#[derive(Debug, Clone, PartialEq)]
pub enum Region {
    Ua,
    UaCal,
    WeekendsOnly(String),
}

static ISO_COUNTRIES: &str = "AD AE AF AG AI AL AM AO AQ AR AS AT AU AW AX AZ BA BB BD BE BF BG BH BI BJ BL BM BN BO BQ BR BS BT BV BW BY BZ CA CC CD CF CG CH CI CK CL CM CN CO CR CU CV CW CX CY CZ DE DJ DK DM DO DZ EC EE EG EH ER ES ET FI FJ FK FM FO FR GA GB GD GE GF GG GH GI GL GM GN GP GQ GR GS GT GU GW GY HK HM HN HR HT HU ID IE IL IM IN IO IQ IR IS IT JE JM JO JP KE KG KH KI KM KN KP KR KW KY KZ LA LB LC LI LK LR LS LT LU LV LY MA MC MD ME MF MG MH MK ML MM MN MO MP MQ MR MS MT MU MV MW MX MY MZ NA NC NE NF NG NI NL NO NP NR NU NZ OM PA PE PF PG PH PK PL PM PN PR PS PT PW PY QA RE RO RS RU RW SA SB SC SD SE SG SH SI SJ SK SL SM SN SO SR SS ST SV SX SY SZ TC TD TF TG TH TJ TK TL TM TN TO TR TT TV TW TZ UA UG UM US UY UZ VA VC VE VG VI VN VU WF WS YE YT ZA ZM ZW";

impl Region {
    pub fn parse(name: &str) -> Result<Region> {
        let up = name.to_uppercase();
        match up.as_str() {
            "UA" => return Ok(Region::Ua),
            "UA_CAL" => return Ok(Region::UaCal),
            _ => {}
        }
        if ISO_COUNTRIES.split(' ').any(|c| c == up) {
            return Ok(Region::WeekendsOnly(up));
        }
        let mut candidates: Vec<&str> = ISO_COUNTRIES.split(' ').collect();
        candidates.push("UA_CAL");
        Err(CalqError::new(format!("unknown region '{name}'"))
            .hint("use UA (law in force), UA_CAL (article 73 calendar) or an ISO country code such as DE (weekends only)")
            .suggest(did_you_mean(name, &candidates)))
    }
}

/// Orthodox Easter (Julian computus, Meeus), as a Gregorian date. Valid 1900–2099.
pub fn orthodox_easter(year: i16) -> Date {
    let y = i32::from(year);
    let (a, b, c) = (y.rem_euclid(4), y.rem_euclid(7), y.rem_euclid(19));
    let d = (19 * c + 15) % 30;
    let e = (2 * a + 4 * b - d + 34) % 7;
    let month = (d + e + 114) / 31;
    let day = (d + e + 114) % 31 + 1;
    let julian = date(year, month as i8, day as i8);
    julian.checked_add(13.days()).expect("valid date")
}

/// The article 73 list for a year (Christmas appears once although it is in both groups).
pub fn article73(year: i16) -> Vec<(Date, &'static str)> {
    let easter = orthodox_easter(year);
    let mut v = vec![
        (date(year, 1, 1), "New Year's Day"),
        (date(year, 3, 8), "International Women's Day"),
        (easter, "Easter"),
        (date(year, 5, 1), "Labour Day"),
        (
            date(year, 5, 8),
            "Day of Remembrance and Victory over Nazism",
        ),
        (
            easter.checked_add(49.days()).expect("valid date"),
            "Trinity",
        ),
        (date(year, 6, 28), "Constitution Day"),
        (date(year, 7, 15), "Day of Ukrainian Statehood"),
        (date(year, 8, 24), "Independence Day"),
        (date(year, 10, 1), "Day of Defenders of Ukraine"),
        (date(year, 12, 25), "Christmas"),
    ];
    v.sort();
    v
}

fn is_weekend(d: Date) -> bool {
    matches!(d.weekday(), Weekday::Saturday | Weekday::Sunday)
}

fn martial_law(d: Date) -> bool {
    MARTIAL_LAW
        .iter()
        .any(|(start, end)| d >= *start && end.is_none_or(|e| d <= e))
}

/// Days off in a year under the peacetime calendar: holidays plus the weekday each
/// weekend holiday moves to (article 67).
fn peacetime_days_off(year: i16) -> Vec<(Date, String)> {
    let hol = article73(year);
    let mut off: Vec<(Date, String)> = hol.iter().map(|(d, n)| (*d, (*n).to_string())).collect();
    for (h, name) in &hol {
        if is_weekend(*h) {
            let mut d = *h;
            loop {
                d = d.tomorrow().expect("valid date");
                if !is_weekend(d) && !off.iter().any(|(o, _)| *o == d) {
                    break;
                }
            }
            off.push((d, format!("day off moved from {name} ({h})")));
        }
    }
    off
}

/// Why a date is a day off in a region, or None if it is a working day.
pub fn day_off(region: &Region, d: Date, notes: &mut Notes) -> Option<String> {
    let calendar = match region {
        Region::WeekendsOnly(code) => {
            notes.assume(format!(
                "{code}: weekends only; public holidays are not modelled"
            ));
            false
        }
        Region::Ua => {
            if martial_law(d) {
                notes.source(MARTIAL_SOURCE);
                if d > DATA_SNAPSHOT {
                    notes.warn(format!(
                        "assumes martial law continues after {DATA_SNAPSHOT} (data snapshot)"
                    ));
                }
                false
            } else {
                true
            }
        }
        Region::UaCal => {
            notes.assume("UA_CAL applies the article 73 holiday calendar as in peacetime; under martial law these days are working days (use UA for the law in force)");
            true
        }
    };
    if is_weekend(d) {
        return Some("weekend".into());
    }
    if calendar && !(1900..=2199).contains(&d.year()) {
        notes.assume("public holidays outside 1900–2199 are not modelled; weekends only");
        return None;
    }
    if calendar {
        if d.year() < 2024 {
            notes.assume("the current article 73 list is applied; earlier changes to the list are not modelled");
        }
        notes.source("Labour Code of Ukraine art. 73 (holidays) and art. 67 (weekend transfer)");
        return peacetime_days_off(d.year())
            .into_iter()
            .find(|(o, _)| *o == d)
            .map(|(_, n)| n);
    }
    None
}

fn region_arg(ev: &mut Evaluator, e: &Expr) -> Result<Region> {
    match ev.eval(e)? {
        Value::Name(n) | Value::Text(n) => Region::parse(&n),
        other => Err(CalqError::new(format!(
            "expected a region such as UA, got {}",
            crate::render::kind_of(&other)
        ))),
    }
}

fn int_arg(ev: &mut Evaluator, e: &Expr, what: &str) -> Result<i64> {
    let v = ev.eval(e)?;
    let n = ev.plain_number(&v, what)?;
    num::to_int(n).ok_or_else(|| CalqError::new(format!("{what} must be a whole number")))
}

pub fn call(ev: &mut Evaluator, name: &str, args: &[Expr]) -> Result<Value> {
    match name {
        "workdays" => {
            let [r, range] = args else {
                return Err(arity(name, "workdays(UA, 2026-12-20..2027-01-10)"));
            };
            let region = region_arg(ev, r)?;
            let (from, to) = match ev.eval(range)? {
                Value::Range(a, b) => (a, b),
                _ => {
                    return Err(CalqError::new("workdays needs a date range")
                        .hint("workdays(UA, 2026-12-20..2027-01-10)"));
                }
            };
            if to < from {
                return Err(CalqError::new("the range ends before it starts")
                    .hint("write the earlier date first"));
            }
            if from.until(to).map(|s| s.get_days()).unwrap_or(0) > 36_600 {
                return Err(CalqError::new("the range is too long").hint("use at most 100 years"));
            }
            let mut count = 0i64;
            let mut d = from;
            while d <= to {
                match day_off(&region, d, &mut ev.notes) {
                    None => count += 1,
                    Some(reason) if reason != "weekend" => {
                        ev.notes.trace(format!("{d} is off: {reason}"))
                    }
                    Some(_) => {}
                }
                d = d.tomorrow().map_err(|e| CalqError::new(e.to_string()))?;
            }
            ev.notes.trace(format!(
                "{count} working days from {from} to {to}, both included"
            ));
            Ok(Value::Num(Quantity::number(count.into())))
        }
        "add_workdays" => {
            let [r, dexp, n] = args else {
                return Err(arity(name, "add_workdays(UA, 2026-12-24, 5)"));
            };
            let region = region_arg(ev, r)?;
            let dv = ev.eval(dexp)?;
            let mut d = expect_date(ev, dv, "the start")?;
            let n = int_arg(ev, n, "the number of working days")?;
            if n.abs() > 10_000 {
                return Err(CalqError::new("too many working days").hint("use at most 10000"));
            }
            let mut left = n.abs();
            while left > 0 {
                d = if n > 0 { d.tomorrow() } else { d.yesterday() }
                    .map_err(|e| CalqError::new(e.to_string()))?;
                match day_off(&region, d, &mut ev.notes) {
                    None => left -= 1,
                    Some(reason) if reason != "weekend" => {
                        ev.notes.trace(format!("skipped {d}: {reason}"))
                    }
                    Some(_) => {}
                }
            }
            Ok(Value::Date(d))
        }
        "is_workday" => {
            let [r, dexp] = args else {
                return Err(arity(name, "is_workday(UA, 2026-03-09)"));
            };
            let region = region_arg(ev, r)?;
            let dv = ev.eval(dexp)?;
            let d = expect_date(ev, dv, "the date")?;
            let off = day_off(&region, d, &mut ev.notes);
            if let Some(reason) = &off {
                ev.notes.trace(format!("{d} is off: {reason}"));
            }
            Ok(Value::Bool(off.is_none()))
        }
        "holidays" => {
            let [r, y] = args else {
                return Err(arity(name, "holidays(UA_CAL, 2026)"));
            };
            let region = region_arg(ev, r)?;
            let year = int_arg(ev, y, "the year")?;
            let year = i16::try_from(year)
                .ok()
                .filter(|y| (1900..=2099).contains(y))
                .ok_or_else(|| CalqError::new("year must be 1900-2099"))?;
            if matches!(region, Region::Ua | Region::UaCal) && year < 2024 {
                ev.notes.assume("the current article 73 list is applied; earlier changes to the list are not modelled");
            }
            let applies = match &region {
                Region::UaCal => true,
                Region::Ua => !article73(year).iter().all(|(d, _)| martial_law(*d)),
                Region::WeekendsOnly(code) => {
                    ev.notes.assume(format!(
                        "{code}: weekends only; public holidays are not modelled"
                    ));
                    false
                }
            };
            let mut out = Vec::new();
            for (d, n) in article73(year) {
                let off = applies && (region == Region::UaCal || !martial_law(d));
                if off {
                    ev.notes.trace(format!("{d} {n}"));
                    out.push(Value::Date(d));
                }
            }
            if region == Region::Ua && martial_law(date(year, 12, 31)) {
                ev.notes.source(MARTIAL_SOURCE);
            }
            if out.is_empty() {
                ev.notes
                    .trace("no public holidays are days off for this region in that year");
            }
            Ok(Value::List(out))
        }
        _ => Err(CalqError::new(format!("unknown function '{name}'"))),
    }
}
