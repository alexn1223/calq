//! Time zone names: city aliases, IANA names, and refusing ambiguous abbreviations.

use crate::error::{CalqError, Result, did_you_mean};
use jiff::ZonedDateTime;
use jiff::civil::DateTime;
use jiff::tz::{AmbiguousOffset, Offset, TimeZone};

pub struct Zone {
    pub tz: TimeZone,
    pub name: String,
}

/// Lower-case alias → IANA name.
pub static ALIASES: &[(&str, &str)] = &[
    ("kyiv", "Europe/Kyiv"),
    ("kiev", "Europe/Kyiv"),
    ("київ", "Europe/Kyiv"),
    ("киев", "Europe/Kyiv"),
    ("ukraine", "Europe/Kyiv"),
    ("lviv", "Europe/Kyiv"),
    ("odesa", "Europe/Kyiv"),
    ("kharkiv", "Europe/Kyiv"),
    ("dnipro", "Europe/Kyiv"),
    ("utc", "UTC"),
    ("gmt", "UTC"),
    ("london", "Europe/London"),
    ("uk", "Europe/London"),
    ("dublin", "Europe/Dublin"),
    ("lisbon", "Europe/Lisbon"),
    ("berlin", "Europe/Berlin"),
    ("paris", "Europe/Paris"),
    ("warsaw", "Europe/Warsaw"),
    ("madrid", "Europe/Madrid"),
    ("rome", "Europe/Rome"),
    ("amsterdam", "Europe/Amsterdam"),
    ("brussels", "Europe/Brussels"),
    ("vienna", "Europe/Vienna"),
    ("prague", "Europe/Prague"),
    ("zurich", "Europe/Zurich"),
    ("stockholm", "Europe/Stockholm"),
    ("oslo", "Europe/Oslo"),
    ("copenhagen", "Europe/Copenhagen"),
    ("helsinki", "Europe/Helsinki"),
    ("tallinn", "Europe/Tallinn"),
    ("riga", "Europe/Riga"),
    ("vilnius", "Europe/Vilnius"),
    ("bucharest", "Europe/Bucharest"),
    ("chisinau", "Europe/Chisinau"),
    ("budapest", "Europe/Budapest"),
    ("sofia", "Europe/Sofia"),
    ("athens", "Europe/Athens"),
    ("istanbul", "Europe/Istanbul"),
    ("minsk", "Europe/Minsk"),
    ("moscow", "Europe/Moscow"),
    ("tbilisi", "Asia/Tbilisi"),
    ("yerevan", "Asia/Yerevan"),
    ("baku", "Asia/Baku"),
    ("almaty", "Asia/Almaty"),
    ("tashkent", "Asia/Tashkent"),
    ("dubai", "Asia/Dubai"),
    ("doha", "Asia/Qatar"),
    ("riyadh", "Asia/Riyadh"),
    ("tel_aviv", "Asia/Jerusalem"),
    ("jerusalem", "Asia/Jerusalem"),
    ("cairo", "Africa/Cairo"),
    ("lagos", "Africa/Lagos"),
    ("nairobi", "Africa/Nairobi"),
    ("johannesburg", "Africa/Johannesburg"),
    ("karachi", "Asia/Karachi"),
    ("delhi", "Asia/Kolkata"),
    ("mumbai", "Asia/Kolkata"),
    ("india", "Asia/Kolkata"),
    ("dhaka", "Asia/Dhaka"),
    ("bangkok", "Asia/Bangkok"),
    ("jakarta", "Asia/Jakarta"),
    ("singapore", "Asia/Singapore"),
    ("hong_kong", "Asia/Hong_Kong"),
    ("shanghai", "Asia/Shanghai"),
    ("beijing", "Asia/Shanghai"),
    ("taipei", "Asia/Taipei"),
    ("manila", "Asia/Manila"),
    ("seoul", "Asia/Seoul"),
    ("tokyo", "Asia/Tokyo"),
    ("sydney", "Australia/Sydney"),
    ("melbourne", "Australia/Melbourne"),
    ("auckland", "Pacific/Auckland"),
    ("honolulu", "Pacific/Honolulu"),
    ("nyc", "America/New_York"),
    ("new_york", "America/New_York"),
    ("toronto", "America/Toronto"),
    ("chicago", "America/Chicago"),
    ("denver", "America/Denver"),
    ("phoenix", "America/Phoenix"),
    ("la", "America/Los_Angeles"),
    ("los_angeles", "America/Los_Angeles"),
    ("sf", "America/Los_Angeles"),
    ("san_francisco", "America/Los_Angeles"),
    ("vancouver", "America/Vancouver"),
    ("mexico_city", "America/Mexico_City"),
    ("bogota", "America/Bogota"),
    ("lima", "America/Lima"),
    ("sao_paulo", "America/Sao_Paulo"),
    ("buenos_aires", "America/Argentina/Buenos_Aires"),
    ("kuala_lumpur", "Asia/Kuala_Lumpur"),
    ("new_delhi", "Asia/Kolkata"),
    ("cape_town", "Africa/Johannesburg"),
    ("ho_chi_minh", "Asia/Ho_Chi_Minh"),
    ("abu_dhabi", "Asia/Dubai"),
    ("las_vegas", "America/Los_Angeles"),
    ("salt_lake_city", "America/Denver"),
    ("rio_de_janeiro", "America/Sao_Paulo"),
    ("st_petersburg", "Europe/Moscow"),
    ("tel_aviv_yafo", "Asia/Jerusalem"),
];

/// True when `words` joined by `_` is a known city alias (`new york` -> `new_york`).
pub fn is_alias(words: &[&str]) -> bool {
    let key = words.join("_").to_lowercase();
    ALIASES.iter().any(|(a, _)| *a == key)
}

/// Abbreviations that name several zones or flip with daylight saving time.
static ABBREVIATIONS: &[(&str, &[&str], &str)] = &[
    (
        "EST",
        &["America/New_York", "America/Toronto"],
        "EST is UTC-5 and becomes EDT (UTC-4) in summer; use a city such as NYC",
    ),
    (
        "EDT",
        &["America/New_York", "America/Toronto"],
        "use a city such as NYC",
    ),
    (
        "CST",
        &["America/Chicago", "Asia/Shanghai", "America/Havana"],
        "CST means different zones; use a city",
    ),
    ("CDT", &["America/Chicago"], "use a city such as Chicago"),
    (
        "MST",
        &["America/Denver", "America/Phoenix"],
        "use a city such as Denver or Phoenix",
    ),
    ("MDT", &["America/Denver"], "use a city such as Denver"),
    (
        "PST",
        &["America/Los_Angeles"],
        "PST is UTC-8, PDT is UTC-7; use a city",
    ),
    (
        "PDT",
        &["America/Los_Angeles"],
        "PST is UTC-8, PDT is UTC-7; use a city",
    ),
    (
        "IST",
        &["Asia/Kolkata", "Europe/Dublin", "Asia/Jerusalem"],
        "IST means India, Ireland or Israel; use a city",
    ),
    (
        "BST",
        &["Europe/London", "Asia/Dhaka"],
        "BST means British Summer Time or Bangladesh; use a city",
    ),
    (
        "CET",
        &["Europe/Berlin", "Europe/Paris", "Europe/Warsaw"],
        "CET becomes CEST in summer; use a city",
    ),
    (
        "CEST",
        &["Europe/Berlin", "Europe/Paris", "Europe/Warsaw"],
        "use a city",
    ),
    (
        "EET",
        &["Europe/Kyiv", "Europe/Bucharest", "Europe/Athens"],
        "EET becomes EEST in summer; use a city such as Kyiv",
    ),
    (
        "EEST",
        &["Europe/Kyiv", "Europe/Bucharest", "Europe/Athens"],
        "use a city such as Kyiv",
    ),
    ("WET", &["Europe/Lisbon"], "use a city such as Lisbon"),
    ("MSK", &["Europe/Moscow"], "use Moscow"),
    (
        "AEST",
        &["Australia/Sydney", "Australia/Brisbane"],
        "use a city",
    ),
    ("HST", &["Pacific/Honolulu"], "use Honolulu"),
];

fn title(alias: &str) -> String {
    alias
        .split('_')
        .map(|w| {
            let mut c = w.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join("_")
}

pub fn resolve(name: &str) -> Result<Zone> {
    let key = name.to_lowercase().replace(' ', "_");
    if let Some((_, iana)) = ALIASES.iter().find(|(a, _)| *a == key) {
        let tz = TimeZone::get(iana).map_err(|e| CalqError::new(e.to_string()))?;
        return Ok(Zone {
            tz,
            name: iana.to_string(),
        });
    }
    let upper = name.to_uppercase();
    if let Some((abbr, zones, hint)) = ABBREVIATIONS.iter().find(|(a, _, _)| *a == upper) {
        return Err(CalqError::new(format!(
            "'{abbr}' is ambiguous or changes with daylight saving time"
        ))
        .hint(*hint)
        .suggest(zones.iter().copied()));
    }
    if let Ok(tz) = TimeZone::get(name) {
        let canonical = tz.iana_name().unwrap_or(name).to_string();
        return Ok(Zone {
            tz,
            name: canonical,
        });
    }
    let titled: Vec<String> = ALIASES.iter().map(|(a, _)| title(a)).collect();
    let mut candidates: Vec<&str> = titled.iter().map(String::as_str).collect();
    let iana: Vec<String> = jiff::tz::db()
        .available()
        .map(|n| n.as_str().to_string())
        .collect();
    candidates.extend(iana.iter().map(String::as_str));
    Err(CalqError::new(format!("unknown time zone '{name}'"))
        .hint("use a city (Kyiv, London, NYC) or an IANA name (Europe/Kyiv)")
        .suggest(did_you_mean(name, &candidates)))
}

pub fn fmt_offset(off: Offset) -> String {
    let s = off.seconds();
    let sign = if s < 0 { '-' } else { '+' };
    let a = s.abs();
    format!("{sign}{:02}:{:02}", a / 3600, (a % 3600) / 60)
}

/// A civil date-time in a zone; a time that does not exist or happens twice is an error
/// that lists both possible instants.
pub fn localize(dt: DateTime, zone: &Zone) -> Result<ZonedDateTime> {
    let amb = zone.tz.to_ambiguous_zoned_datetime(dt);
    let shown = dt.strftime("%Y-%m-%d %H:%M").to_string();
    let candidates = || -> Vec<String> {
        let e = zone
            .tz
            .to_ambiguous_zoned_datetime(dt)
            .earlier()
            .map(|z| z.to_string());
        let l = zone
            .tz
            .to_ambiguous_zoned_datetime(dt)
            .later()
            .map(|z| z.to_string());
        [e, l].into_iter().filter_map(|x| x.ok()).collect()
    };
    match amb.offset() {
        AmbiguousOffset::Unambiguous { .. } => {
            amb.compatible().map_err(|e| CalqError::new(e.to_string()))
        }
        AmbiguousOffset::Gap { before, after } => Err(CalqError::new(format!(
            "{shown} does not exist in {} (clocks jump forward from UTC{} to UTC{})",
            zone.name,
            fmt_offset(before),
            fmt_offset(after)
        ))
        .hint("pick one of the instants below, or write the time with an explicit offset")
        .suggest(candidates())),
        AmbiguousOffset::Fold { before, after } => Err(CalqError::new(format!(
            "{shown} happens twice in {} (clocks go back from UTC{} to UTC{})",
            zone.name,
            fmt_offset(before),
            fmt_offset(after)
        ))
        .hint("pick one of the instants below, or write the time with an explicit offset")
        .suggest(candidates())),
    }
}

/// The IANA name of a zoned value's zone.
pub fn zone_name(z: &ZonedDateTime) -> String {
    z.time_zone().iana_name().unwrap_or("UTC").to_string()
}

/// `2026-03-29 18:30 Europe/Kyiv (UTC+03:00)`
pub fn describe(z: &ZonedDateTime) -> String {
    format!(
        "{} {} (UTC{})",
        z.strftime("%Y-%m-%d %H:%M"),
        zone_name(z),
        fmt_offset(z.offset())
    )
}
