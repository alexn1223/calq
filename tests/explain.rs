mod common;
use calq::explain;
use calq::money::{FixedRates, Source};
use common::*;
use jiff::civil::date;
use rust_decimal::Decimal;
use std::str::FromStr;

/// Real published rates, so the reference shows true numbers.
fn real_rates() -> FixedRates {
    let d = |s: &str| Decimal::from_str(s).unwrap();
    FixedRates::empty()
        .with(Source::Nbu, "USD", date(2026, 3, 1), d("43.2081"))
        .with(Source::Ecb, "USD", date(2026, 2, 27), d("1.1805"))
        .with(Source::Ecb, "PLN", date(2026, 2, 27), d("4.2243"))
}

/// Every `  query → result` line must evaluate, and the result shown must appear
/// in the answer's text or value.
fn check_examples(doc: &str) -> usize {
    let mut n = 0;
    for line in doc
        .lines()
        .filter(|l| l.starts_with("  ") && l.contains('→'))
    {
        let (q, shown) = line.split_once('→').unwrap();
        let (q, shown) = (q.trim(), shown.trim());
        let answers = run_with(q, &real_rates());
        assert!(!answers.is_empty(), "no answer for {q:?}");
        for a in &answers {
            assert_eq!(a["ok"], true, "example {q:?} failed: {a}");
        }
        let last = answers.last().unwrap();
        let text = last["text"].as_str().unwrap_or("");
        let value = last["value"].as_str().unwrap_or("");
        assert!(
            text.contains(shown) || value.contains(shown),
            "example {q:?} shows {shown:?} but gives text {text:?} value {value:?}"
        );
        n += 1;
    }
    n
}

#[test]
fn cheat_sheet_is_short_and_every_example_works() {
    let doc = explain::text(None).unwrap();
    assert!(doc.lines().count() <= 40, "{} lines", doc.lines().count());
    assert!(check_examples(&doc) >= 10);
}

#[test]
fn every_topic_example_works() {
    for t in explain::TOPICS {
        let doc = explain::text(Some(t)).unwrap();
        assert!(check_examples(&doc) >= 3, "topic {t} has too few examples");
    }
}

#[test]
fn unknown_topic_suggests_close_one() {
    let e = explain::text(Some("tim")).unwrap_err();
    assert!(e.suggestions.contains(&"time".to_string()), "{e:?}");
}

#[test]
fn unknown_function_suggests_close_one() {
    let a = err("workday(UA, 2026-01-01..2026-01-05)");
    assert!(joined(&a, "suggestions").contains("workdays"), "{a}");
}

#[test]
fn zone_answers_name_the_tzdb() {
    let a = ok("18:30 Kyiv -> UTC on 2026-03-29");
    assert!(joined(&a, "sources").contains("tzdb 20"), "{a}");
}

#[test]
fn sources_report_has_data_versions() {
    let dir = std::env::temp_dir().join(format!("calq-src-{}", std::process::id()));
    let rates = calq::rates::HttpRates::new(dir.join("rates.json"), true);
    let s = explain::sources_json(&rates);
    assert!(
        s["tzdb"]["version"].as_str().unwrap().starts_with("20"),
        "{s}"
    );
    assert_eq!(s["holidays"]["snapshot"], "2026-12-15");
    assert_eq!(s["holidays"]["martial_law"][0]["from"], "2022-02-24");
    assert_eq!(s["rates"]["cached_entries"], 0);
}
