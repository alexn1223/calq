mod common;
use common::*;

fn text(q: &str) -> String {
    ok(q)["text"].as_str().unwrap().to_string()
}

// ---------- simple interest ----------

#[test]
fn simple_interest_days_act_365() {
    // 5000 × 0.04 × 180 / 365 = 98.630…
    let a = ok("interest(5000 EUR, 4%, 180 days)");
    assert_eq!(a["text"], "98.63 EUR");
    assert_eq!(a["type"], "money");
    assert!(joined(&a, "trace").contains("180/365"), "{a}");
}

#[test]
fn simple_interest_months() {
    assert_eq!(text("interest(10000 USD, 12%, 6 months)"), "600.00 USD");
}

#[test]
fn simple_interest_years_plain_number() {
    assert_eq!(value("interest(1000, 10%, 2 years)"), "200");
}

#[test]
fn simple_interest_basis_360() {
    assert_eq!(text("interest(36000 USD, 10%, 90 days, 360)"), "900.00 USD");
}

#[test]
fn simple_interest_date_range_is_actual_actual() {
    // 2027-12-01..2028-12-01: 31 days of 2027 / 365 + 335 days of 2028 / 366
    let a = ok("interest(10000 USD, 7%, 2027-12-01..2028-12-01)");
    assert_eq!(a["text"], "700.16 USD");
    assert!(joined(&a, "trace").contains("335/366"), "{a}");
}

#[test]
fn simple_interest_date_difference() {
    assert_eq!(
        text("interest(5000 EUR, 4%, 2027-03-01 - 2026-12-01)"),
        "49.32 EUR"
    );
}

#[test]
fn rate_without_percent_is_refused() {
    let e = err("interest(5000 EUR, 4.5, 180 days)");
    assert!(e["hint"].as_str().unwrap().contains("4.5%"), "{e}");
}

#[test]
fn rate_as_fraction_is_accepted() {
    assert_eq!(value("interest(1000, 0.1, 1 year)"), "100");
}

#[test]
fn term_without_unit_is_refused() {
    let e = err("interest(5000 EUR, 4%, 180)");
    assert!(e["hint"].as_str().unwrap().contains("days"), "{e}");
}

// ---------- compound interest ----------

#[test]
fn compound_monthly() {
    // 10000 × (1.01^12 − 1) = 1268.2503…
    let a = ok("compound(10000 USD, 12%, 12 months, 12)");
    assert_eq!(a["text"], "1,268.25 USD");
    assert!(joined(&a, "trace").contains("11,268.25"), "{a}");
}

#[test]
fn compound_quarterly_years() {
    // 1000 × (1.02^8 − 1) = 171.6593…
    assert_eq!(text("compound(1000 USD, 8%, 2 years, 4)"), "171.66 USD");
}

#[test]
fn compound_daily_days() {
    // 10000 × ((1 + 0.1/365)^365 − 1) = 1051.5578…
    assert_eq!(
        text("compound(10000 USD, 10%, 365 days, 365)"),
        "1,051.56 USD"
    );
}

#[test]
fn compound_needs_whole_periods() {
    let e = err("compound(10000 USD, 12%, 100 days, 12)");
    assert!(e["error"].as_str().unwrap().contains("whole"), "{e}");
}

#[test]
fn compound_once_a_year_equals_simple_for_one_year() {
    assert_eq!(
        text("compound(5000 USD, 10%, 1 year, 1)"),
        text("interest(5000 USD, 10%, 1 year)")
    );
}

// ---------- tax ----------

#[test]
fn after_tax_adds_rates_on_one_base() {
    // 15% + 5% on the same interest: × 0.80, not × 0.85 × 0.95
    let a = ok("after_tax(1000 EUR, 15%, 5%)");
    assert_eq!(a["text"], "800.00 EUR");
    assert!(joined(&a, "trace").contains("20%"), "{a}");
}

#[test]
fn after_tax_of_interest() {
    assert_eq!(
        text("after_tax(interest(5000 EUR, 4%, 180 days), 15%, 5%)"),
        "78.90 EUR"
    );
}

// ---------- loans ----------

#[test]
fn flat_payment_months_as_number() {
    // 3000 / 12 + 3000 × 2.5% = 250 + 75
    assert_eq!(text("flat_payment(3000 EUR, 2.5%, 12)"), "325.00 EUR");
}

#[test]
fn flat_payment_months_as_span() {
    // 1200 / 3 + 1200 × 1.5% = 400 + 18
    assert_eq!(text("flat_payment(1200 EUR, 1.5%, 3 months)"), "418.00 EUR");
}

#[test]
fn flat_overpayment_is_exact() {
    // 1000 × 1% × 3 = 30.00, not the rounded 343.33 × 3 − 1000 = 29.99
    assert_eq!(
        text("flat_payment(1000 EUR, 1%, 3) * 3 - 1000 EUR"),
        "30.00 EUR"
    );
}

#[test]
fn flat_payment_zero_commission_is_split() {
    assert_eq!(text("flat_payment(12000 USD, 0%, 6)"), "2,000.00 USD");
}

#[test]
fn annuity_payment() {
    // 100000 × 0.01 / (1 − 1.01^−12) = 8884.8788…
    let a = ok("annuity(100000 USD, 12%, 12)");
    assert_eq!(a["text"], "8,884.88 USD");
}

#[test]
fn annuity_zero_rate() {
    assert_eq!(text("annuity(12000 USD, 0%, 12 months)"), "1,000.00 USD");
}

#[test]
fn annuity_overpayment() {
    assert_eq!(
        text("annuity(100000 USD, 12%, 12) * 12 - 100000 USD"),
        "6,618.55 USD"
    );
}

#[test]
fn diff_payment_first_and_last() {
    assert_eq!(
        text("diff_payment(120000 USD, 12%, 12, 1)"),
        "11,200.00 USD"
    );
    assert_eq!(
        text("diff_payment(120000 USD, 12%, 12, 12)"),
        "10,100.00 USD"
    );
}

#[test]
fn diff_payment_k_out_of_range() {
    let e = err("diff_payment(120000 USD, 12%, 12, 13)");
    assert!(e["error"].as_str().unwrap().contains("1 to 12"), "{e}");
}

#[test]
fn months_must_be_whole() {
    let e = err("annuity(1000 USD, 10%, 2.5)");
    assert!(e["error"].as_str().unwrap().contains("whole"), "{e}");
}

#[test]
fn assumptions_are_stated() {
    let a = ok("annuity(100000 USD, 12%, 12)");
    assert!(joined(&a, "assumptions").contains("12"), "{a}");
    let a = ok("flat_payment(3000 EUR, 2.5%, 12)");
    assert!(joined(&a, "assumptions").contains("monthly"), "{a}");
}
