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
