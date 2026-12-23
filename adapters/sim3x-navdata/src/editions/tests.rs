use super::{cycle_of, date, of_cycle, of_day, unix_noon};

#[test]
fn a_cycle_knows_its_dates() {
    let edition = of_cycle("Procedures", "2611");
    assert_eq!(edition.coverage, "Procedures");
    assert_eq!(edition.cycle, "2611");
    assert_eq!(edition.effective, "29-OCT-2026");
    assert_eq!(edition.expires, "26-NOV-2026");
    let ends = unix_noon([2026, 11, 26]).unwrap() as f64;
    assert!(!edition.expired(ends - 86_400.0) && edition.expired(ends + 86_400.0));
}

#[test]
fn every_cycle_of_forty_years_is_found_by_its_code() {
    use flightbag_core::AiracCycle;
    use flightdeck_map::airac::airac_code_at_unix;
    for index in 0..520 {
        let cycle = AiracCycle::from_index(index);
        let code = airac_code_at_unix(cycle.effective_unix_seconds().0);
        assert_eq!(
            cycle_of(&code).map(AiracCycle::index),
            Some(index),
            "{code}"
        );
    }
}

#[test]
fn a_code_that_is_no_cycle_has_no_dates() {
    for code in ["", "26", "2699", "abcd", "二六"] {
        assert_eq!(cycle_of(code), None, "{code}");
        assert_eq!(of_cycle("Waypoints", code).effective, "");
    }
}

#[test]
fn a_day_is_found_in_any_month() {
    for day in [[1970, 1, 1], [2024, 2, 29], [2026, 11, 26], [2059, 12, 31]] {
        let noon = unix_noon(day).expect("a real day");
        assert_eq!(noon % 86_400, 43_200);
        let written = date(noon);
        assert!(written.starts_with(&format!("{:02}-", day[2])), "{written}");
        assert!(written.ends_with(&day[0].to_string()), "{written}");
    }
    assert_eq!(unix_noon([2026, 2, 30]), None);
}

#[test]
fn a_dated_file_is_effective_on_its_day() {
    let edition = of_day("Obstacles", "05/21/26");
    assert_eq!(edition.effective, "21-MAY-2026");
    assert_eq!((edition.cycle.as_str(), edition.expires.as_str()), ("", ""));
    assert!(
        !edition.expired(f64::MAX),
        "what has no end does not expire"
    );
    assert_eq!(of_day("Obstacles", "a heading").effective, "");
}
