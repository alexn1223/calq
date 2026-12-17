//! Regressions from the final review (C = critical, I = important).
mod common;
use common::*;

fn starts(q: &str, prefix: &str) {
    let v = value(q);
    assert!(v.starts_with(prefix), "{q:?} gave {v:?}, want {prefix}…");
}

// C1: units of one dimension written differently must cancel.
#[test]
fn c1_price_per_litre_times_gallons() {
    assert_eq!(ok("55 UAH/l * 5 gal")["text"], "1,040.99 UAH");
    assert_eq!(ok("4 USD/gal * 10 l")["text"], "10.57 USD");
}

#[test]
fn c1_ratios_of_same_dimension_are_plain_numbers() {
    starts("20 l / 1 gal", "5.2834");
    starts("100 kmh / 60 mph", "1.0356");
    starts("1 acre / 1 ha", "0.4046856");
    starts("1 mph * 1 h / 1 km", "1.609344");
}

// C2: a rate fetched before its date was complete is not permanent.
#[test]
fn c2_cache_permanence() {
    use calq::rates::is_permanent;
    use jiff::civil::date;
    let ts = |s: &str| s.parse::<jiff::Timestamp>().unwrap().as_second();
    let (d, today) = (date(2026, 12, 14), date(2026, 12, 15));
    // fetched in the morning of the date, got the previous working day: refetch later
    assert!(!is_permanent(
        date(2026, 12, 11),
        ts("2026-12-14T08:00:00Z"),
        Some(d),
        today
    ));
    // the exact date was published: keep forever
    assert!(is_permanent(d, ts("2026-12-14T17:00:00Z"), Some(d), today));
    // fetched after the date ended (a weekend asked on Monday): keep forever
    assert!(is_permanent(
        date(2026, 12, 11),
        ts("2026-12-15T01:00:00Z"),
        Some(d),
        today
    ));
    // today and "latest" are never permanent
    assert!(!is_permanent(
        today,
        ts("2026-12-15T17:00:00Z"),
        Some(today),
        today
    ));
    assert!(!is_permanent(
        today,
        ts("2026-12-15T17:00:00Z"),
        None,
        today
    ));
}

// I1: arithmetic on zoned times must not resolve DST or month ends silently.
#[test]
fn i1_zoned_month_clamp_warns() {
    let a = ok("2026-01-31 10:00 Kyiv + 1 month");
    assert!(
        a["value"].as_str().unwrap().starts_with("2026-02-28T10:00"),
        "{a}"
    );
    assert!(joined(&a, "warnings").contains("clamped"), "{a}");
}

#[test]
fn i1_zoned_result_in_gap_or_fold_is_an_error() {
    let a = err("2026-03-28 03:30 Kyiv + 1 day");
    assert!(
        a["error"].as_str().unwrap().contains("does not exist"),
        "{a}"
    );
    let b = err("2026-10-24 03:30 Kyiv + 1 day");
    assert!(b["error"].as_str().unwrap().contains("twice"), "{b}");
}

#[test]
fn i1_calendar_day_across_dst_is_explained() {
    let a = ok("2026-03-28 12:00 Kyiv + 1 day");
    assert!(
        a["value"]
            .as_str()
            .unwrap()
            .starts_with("2026-03-29T12:00:00+03:00"),
        "{a}"
    );
    assert!(joined(&a, "trace").contains("23 h"), "{a}");
}

// I2: locale numbers anywhere, with the right suggestion.
#[test]
fn i2_locale_numbers_inside_calls() {
    let a = err("max(1,500, 2,700)");
    assert_eq!(a["suggestions"][0], "1500", "{a}");
    err("max(1,500)");
    assert_eq!(value("max(3,7,5)"), "7");
    assert_eq!(value("round(2.345,2)"), "2.35");
    assert_eq!(value("max(100, 200)"), "200");
}

#[test]
fn i2_locale_suggestions_keep_the_whole_number() {
    let a = err("1 500,50 + 1");
    assert!(joined(&a, "suggestions").contains("1500.50"), "{a}");
    let b = err("1.500,50 + 1");
    assert!(joined(&b, "suggestions").contains("1500.50"), "{b}");
}

// I3: 'on DATE' that affects nothing is an error, not ignored.
#[test]
fn i3_on_with_money_points_to_at() {
    let a = err("100 USD -> UAH on 2026-03-01");
    assert!(a["hint"].as_str().unwrap().contains("@ 2026-03-01"), "{a}");
    err("now on 2026-01-01");
    err("2026-03-01 10:00 Kyiv on 2026-05-05");
    ok("18:30 Kyiv -> UTC on 2026-03-29");
}

// I5: precision loss must not be silent.
#[test]
fn i5_underflow_becomes_approximate() {
    // Not silent: the result is marked approximate instead of rounding to 0.
    for q in ["0.1^30", "0.000000000000001 * 0.000000000000001"] {
        let a = ok(q);
        assert_eq!(a["value"], "1e-30", "{a}");
        assert!(a["text"].as_str().unwrap().starts_with('≈'), "{a}");
    }
}

#[test]
fn i5_rounding_at_28_places_warns() {
    let a = ok("0.001 / 3");
    assert!(joined(&a, "warnings").contains("rounded"), "{a}");
}

// I6: inputs that used to crash.
#[test]
fn i6_huge_flat_sum_is_an_error() {
    let q = vec!["1.5"; 5000].join("+");
    let a = err(&q);
    assert!(a["error"].as_str().unwrap().contains("too long"), "{a}");
}

#[test]
fn i6_deep_nesting_is_an_error() {
    let q = format!("{}1{}", "(".repeat(3000), ")".repeat(3000));
    err(&q);
}

#[test]
fn i6_out_of_range_years_and_exponents() {
    // used to abort the process; now answered with the limit stated
    let a = ok("is_workday(UA_CAL, 0000-01-01 - 9996 years)");
    assert!(joined(&a, "assumptions").contains("not modelled"), "{a}");
    err("(1 m)^127 * (1 m)^127");
}

// I8: negative quantities, temperatures included.
#[test]
fn i8_negative_temperatures() {
    assert!(
        ok("-5 degC -> degF")["text"]
            .as_str()
            .unwrap()
            .starts_with("23")
    );
    assert!(
        ok("-40 degF -> degC")["text"]
            .as_str()
            .unwrap()
            .starts_with("-40")
    );
    assert_eq!(value("-3 + 1"), "-2");
}

// Minors from the final review.
#[test]
fn m3_unit_defaults_are_stated() {
    let a = ok("10 gal -> l");
    assert!(joined(&a, "assumptions").contains("US gallon"), "{a}");
    let b = ok("500 kB -> B");
    assert!(joined(&b, "assumptions").contains("1000 bytes"), "{b}");
}

#[test]
fn m4_percent_plus_percent_adds() {
    assert_eq!(value("20% + 5%"), "0.25");
    assert_eq!(value("1500 + 20%"), "1800");
}

#[test]
fn m2_old_holiday_lists_are_flagged() {
    let a = ok("holidays(UA_CAL, 2020)");
    assert!(joined(&a, "assumptions").contains("earlier changes"), "{a}");
}

#[test]
fn m8_now_assumption_does_not_claim_a_zone_after_conversion() {
    let a = ok("now -> Tokyo");
    assert!(!joined(&a, "assumptions").contains("shown in"), "{a}");
}
