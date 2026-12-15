mod common;
use common::*;

#[test]
fn kyiv_to_utc_on_dst_switch_day() {
    let a = ok("18:30 Kyiv -> UTC on 2026-03-29");
    assert_eq!(a["value"], "2026-03-29T15:30:00+00:00[UTC]");
    assert_eq!(a["type"], "instant");
    assert!(joined(&a, "trace").contains("+03:00"), "{a}");
}

#[test]
fn kyiv_to_utc_day_before_switch() {
    assert_eq!(
        value("2026-03-28 18:30 Kyiv -> UTC"),
        "2026-03-28T16:30:00+00:00[UTC]"
    );
}

#[test]
fn time_in_spring_gap_does_not_exist() {
    let a = err("2026-03-29 03:30 Kyiv");
    assert!(
        a["error"].as_str().unwrap().contains("does not exist"),
        "{a}"
    );
    assert_eq!(a["suggestions"].as_array().unwrap().len(), 2, "{a}");
}

#[test]
fn time_in_autumn_fold_happens_twice() {
    let a = err("2026-10-25 03:30 Kyiv");
    assert!(a["error"].as_str().unwrap().contains("twice"), "{a}");
    assert_eq!(a["suggestions"].as_array().unwrap().len(), 2, "{a}");
}

#[test]
fn now_in_kyiv() {
    assert_eq!(
        value("now in Kyiv"),
        "2026-12-15T14:00:00+02:00[Europe/Kyiv]"
    );
}

#[test]
fn today_records_the_zone_it_assumed() {
    let a = ok("today");
    assert_eq!(a["value"], "2026-12-15");
    assert!(joined(&a, "assumptions").contains("Europe/Kyiv"), "{a}");
}

#[test]
fn new_york_after_us_switch_to_kyiv() {
    assert_eq!(
        value("09:00 NYC -> Kyiv on 2026-11-02"),
        "2026-11-02T16:00:00+02:00[Europe/Kyiv]"
    );
}

#[test]
fn ambiguous_abbreviation_lists_zones() {
    let a = err("12:00 EST -> UTC on 2026-01-10");
    assert!(
        joined(&a, "suggestions").contains("America/New_York"),
        "{a}"
    );
}

#[test]
fn time_without_zone_asks_for_one() {
    let a = err("18:30 -> UTC");
    assert!(
        a["error"].as_str().unwrap().contains("which time zone"),
        "{a}"
    );
    assert!(a["hint"].as_str().unwrap().contains("Kyiv"), "{a}");
}

#[test]
fn instant_difference_in_minutes() {
    assert_eq!(
        value("2026-12-15T10:00Z - 2026-12-15T07:30Z -> min"),
        "150 min"
    );
}

#[test]
fn iana_names_work() {
    assert_eq!(
        value("2026-07-01 12:00 Europe/London -> America/New_York"),
        "2026-07-01T07:00:00-04:00[America/New_York]"
    );
}

#[test]
fn adding_hours_to_an_instant() {
    assert_eq!(
        value("2026-03-28 22:00 Kyiv + 6 h"),
        "2026-03-29T05:00:00+03:00[Europe/Kyiv]"
    );
}

#[test]
fn unknown_zone_suggests() {
    let a = err("10:00 Kyyv -> UTC");
    assert!(joined(&a, "suggestions").contains("Kyiv"), "{a}");
}

#[test]
fn multi_word_city_names() {
    let a = ok("18:30 Kyiv -> New York on 2026-03-29");
    assert!(
        a["value"]
            .as_str()
            .unwrap()
            .starts_with("2026-03-29T11:30:00-04:00"),
        "{a}"
    );
    let b = ok("09:00 Los Angeles -> Hong Kong on 2026-07-01");
    assert!(
        b["value"]
            .as_str()
            .unwrap()
            .starts_with("2026-07-02T00:00:00+08:00"),
        "{b}"
    );
    let c = ok("2026-07-01 09:00 new york -> kuala lumpur");
    assert!(
        c["value"]
            .as_str()
            .unwrap()
            .starts_with("2026-07-01T21:00:00+08:00"),
        "{c}"
    );
}

#[test]
fn zoned_difference_uses_hours_when_whole() {
    assert_eq!(
        value("2026-03-30 09:00 Kyiv - 2026-03-29 09:00 London"),
        "22 h"
    );
    assert_eq!(
        value("2026-03-29 10:30 Kyiv - 2026-03-29 09:00 Kyiv"),
        "90 min"
    );
}
