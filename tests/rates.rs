use calq::money::{RateSource, Source};
use calq::rates::HttpRates;
use jiff::civil::date;
use rust_decimal::Decimal;
use std::path::PathBuf;
use std::str::FromStr;

fn temp_cache(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("calq-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("rates.json")
}

#[test]
fn offline_with_empty_cache_is_a_clear_error() {
    let r = HttpRates::new(temp_cache("empty"), true);
    let e = r
        .rate(Source::Nbu, "USD", Some(date(2026, 3, 1)))
        .unwrap_err();
    assert!(e.message.contains("NBU"), "{e:?}");
    assert!(e.hint.unwrap_or_default().contains("offline"));
}

#[test]
fn offline_uses_exact_cached_date_as_fresh() {
    let path = temp_cache("exact");
    std::fs::write(
        &path,
        r#"{"nbu:USD:2026-03-01":{"rate":"41.5","published":"2026-03-01","fetched":0}}"#,
    )
    .unwrap();
    let r = HttpRates::new(path, true);
    let p = r.rate(Source::Nbu, "USD", Some(date(2026, 3, 1))).unwrap();
    assert_eq!(p.per_unit, Decimal::from_str("41.5").unwrap());
    assert!(!p.stale);
}

#[test]
fn offline_falls_back_to_nearest_earlier_date_as_stale() {
    let path = temp_cache("stale");
    std::fs::write(
        &path,
        r#"{"nbu:USD:2026-02-20":{"rate":"41.2","published":"2026-02-20","fetched":0},
            "nbu:USD:2026-02-27":{"rate":"41.4","published":"2026-02-27","fetched":0},
            "nbu:USD:2026-03-05":{"rate":"41.9","published":"2026-03-05","fetched":0}}"#,
    )
    .unwrap();
    let r = HttpRates::new(path, true);
    let p = r.rate(Source::Nbu, "USD", Some(date(2026, 3, 1))).unwrap();
    assert_eq!(p.published, date(2026, 2, 27));
    assert!(p.stale);
}

#[test]
fn future_date_is_refused_without_network() {
    let r = HttpRates::new(temp_cache("future"), false);
    let e = r
        .rate(Source::Nbu, "USD", Some(date(2099, 1, 1)))
        .unwrap_err();
    assert!(
        e.message.contains("NBU") && e.message.contains("future"),
        "{e:?}"
    );
    assert!(e.hint.unwrap_or_default().contains("latest"));
}

#[test]
fn ecb_csv_takes_last_row_on_or_before_date() {
    let csv = "KEY,FREQ,CURRENCY,TIME_PERIOD,OBS_VALUE,TITLE\n\
               EXR.D.PLN.EUR.SP00.A,D,PLN,2026-02-26,4.2201,\"Polish zloty, daily\"\n\
               EXR.D.PLN.EUR.SP00.A,D,PLN,2026-02-27,4.2243,\"Polish zloty, daily\"\n";
    let (d, v) = calq::rates::parse_ecb_csv(csv, Some(date(2026, 3, 1))).unwrap();
    assert_eq!(d, date(2026, 2, 27));
    assert_eq!(v, Decimal::from_str("4.2243").unwrap());
}

#[test]
fn nbu_json_is_parsed_exactly() {
    let body =
        r#"[{"r030":840,"txt":"Долар США","rate":45.2543,"cc":"USD","exchangedate":"13.12.2026"}]"#;
    let (d, v) = calq::rates::parse_nbu_json(body).unwrap().unwrap();
    assert_eq!(d, date(2026, 12, 13));
    assert_eq!(v, Decimal::from_str("45.2543").unwrap());
    assert!(calq::rates::parse_nbu_json("[]").unwrap().is_none());
}

#[test]
#[ignore = "network"]
fn live_nbu_usd() {
    let r = HttpRates::new(temp_cache("live-nbu"), false);
    let p = r.rate(Source::Nbu, "USD", Some(date(2026, 3, 1))).unwrap();
    assert!(
        p.per_unit > Decimal::from(30) && p.per_unit < Decimal::from(60),
        "{p:?}"
    );
    assert_eq!(p.published, date(2026, 3, 1));
}

#[test]
#[ignore = "network"]
fn live_ecb_pln() {
    let r = HttpRates::new(temp_cache("live-ecb"), false);
    let p = r.rate(Source::Ecb, "PLN", Some(date(2026, 3, 1))).unwrap();
    assert_eq!(p.published, date(2026, 2, 27));
    assert_eq!(p.per_unit, Decimal::from_str("4.2243").unwrap());
}

#[test]
#[ignore = "network"]
fn live_latest_nbu() {
    let r = HttpRates::new(temp_cache("live-latest"), false);
    let p = r.rate(Source::Nbu, "EUR", None).unwrap();
    assert!(p.per_unit > Decimal::from(30), "{p:?}");
}

#[test]
fn offline_latest_from_cache_is_stale() {
    let path = temp_cache("latest-stale");
    std::fs::write(
        &path,
        r#"{"nbu:USD:latest":{"rate":"41.5","published":"2026-12-01","fetched":0}}"#,
    )
    .unwrap();
    let r = HttpRates::new(path, true);
    let p = r.rate(Source::Nbu, "USD", None).unwrap();
    assert!(p.stale, "{p:?}");
}

#[test]
fn two_processes_sharing_a_cache_keep_each_others_entries() {
    let path = temp_cache("shared");
    let a = HttpRates::new(path.clone(), true);
    let b = HttpRates::new(path.clone(), true);
    // b loads the (empty) cache first, then a writes, then b writes
    let _ = b.cache_stats();
    a.store_entry(
        "nbu:USD:2026-03-01",
        date(2026, 3, 1),
        Decimal::from_str("41.5").unwrap(),
    );
    b.store_entry(
        "nbu:EUR:2026-03-01",
        date(2026, 3, 1),
        Decimal::from_str("48").unwrap(),
    );
    let c = HttpRates::new(path, true);
    assert_eq!(c.cache_stats().0, 2);
}

#[test]
fn unreadable_cache_is_reported() {
    let path = temp_cache("corrupt");
    std::fs::write(&path, "{not json").unwrap();
    let r = HttpRates::new(path, true);
    let s = calq::explain::sources_json(&r);
    assert!(s["rates"]["cache_error"].is_string(), "{s}");
}
