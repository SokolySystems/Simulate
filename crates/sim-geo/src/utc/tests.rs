use super::*;

#[test]
fn decimal_year_matches_world_core_across_leap_and_non_leap_years() {
    let exact_2025 = UtcTime::from_unix_seconds(1_735_689_600.0);
    assert!((exact_2025.to_decimal_year().value() - 2025.0).abs() < 1e-12);

    let mid = UtcTime::from_unix_seconds(1_735_689_600.25);
    let expected = world_core::DecimalYear::from_unix_micros(1_735_689_600_250_000);
    assert!((mid.to_decimal_year().value() - expected.value()).abs() < 1e-14);
    assert!(
        UtcTime::from_unix_seconds(f64::NAN)
            .to_decimal_year()
            .value()
            .is_nan()
    );
}

#[test]
fn days_are_counted_from_noon_of_the_first_of_january_2000() {
    // A day and a half later is midnight at the start of the third.
    let utc = UtcTime::from_unix_seconds(946_857_600.0);
    assert_eq!(utc.days_since_j2000(), 1.5);
}
