use super::*;

const EARTH_M: f64 = great_circle::EARTH_MEAN_RADIUS_M;
const NOW: f64 = 1_798_000_000.0;
/// One degree of latitude on the sphere, in nautical miles.
const DEGREE_NM: f64 = EARTH_M * core::f64::consts::PI / 180.0 / 1_852.0;

/// Points a degree of latitude apart on one meridian.
fn point(id: &str, latitude_deg: f64, tot_utc_s: Option<i64>) -> TotRoutePoint {
    TotRoutePoint {
        id: id.to_owned(),
        ident: id.to_uppercase(),
        latitude_deg,
        longitude_deg: -74.0,
        tot_utc_s,
    }
}

fn at(latitude_deg: f64, ground_speed_kt: f64) -> Option<TotOwnship> {
    Some(TotOwnship {
        latitude_deg,
        longitude_deg: -74.0,
        ground_speed_kt: Some(ground_speed_kt),
    })
}

fn input(route: Vec<TotRoutePoint>, ownship: Option<TotOwnship>) -> TotInput {
    TotInput {
        route,
        active_index: 1,
        ownship,
        now_utc_s: NOW,
        crossing: None,
        body_radius_meters: EARTH_M,
        display_utc_offset_s: 0,
    }
}

fn guidance(input: &TotInput) -> TotGuidance {
    solve_tot(input).guidance.expect("the route has a target")
}

/// Guidance with one degree to go at `gs_kt` and a time that makes the prediction `late_s` late.
fn with_error(gs_kt: f64, late_s: f64) -> TotGuidance {
    let flying_s = DEGREE_NM * 3_600.0 / gs_kt;
    // The time on target is whole seconds, so the clock takes up the fraction.
    let tot = (NOW + flying_s).round();
    let mut input = input(
        vec![point("a", 39.0, None), point("b", 41.0, Some(tot as i64))],
        at(40.0, gs_kt),
    );
    input.now_utc_s = tot + late_s - flying_s;
    guidance(&input)
}

#[test]
fn distance_adds_up_along_the_route_from_the_aircraft() {
    let route = vec![
        point("a", 39.0, None),
        point("b", 41.0, None),
        point("c", 42.0, None),
        point("d", 43.0, Some(NOW as i64 + 7_200)),
    ];
    let flying = guidance(&input(route.clone(), at(40.5, 150.0)));
    assert_eq!(flying.ident, "D");
    let remaining = flying.remaining_nm.expect("a position");
    assert!((remaining - 2.5 * DEGREE_NM).abs() < 1e-6, "{remaining}");
    let required = flying.required_gs_kt.expect("time left");
    assert!((required - remaining / 2.0).abs() < 1e-9);
    assert!((flying.delta_gs_kt.expect("prediction") - (required - 150.0)).abs() < 1e-9);

    // A direct leg to the target counts the straight line only.
    let mut direct = input(route, at(40.5, 150.0));
    direct.active_index = 3;
    let remaining = guidance(&direct).remaining_nm.expect("a position");
    assert!((remaining - 2.5 * DEGREE_NM).abs() < 1e-6, "{remaining}");
    direct.ownship = Some(TotOwnship {
        longitude_deg: -73.0,
        ..direct.ownship.expect("set above")
    });
    let straight = Sphere::EARTH.distance_nm(LatLon::new(40.5, -73.0), LatLon::new(43.0, -74.0));
    let remaining = guidance(&direct).remaining_nm.expect("a position");
    assert!((remaining - straight).abs() < 1e-9);
}

#[test]
fn nearest_target_ahead_is_chosen() {
    let mut input = input(
        vec![
            point("a", 39.0, Some(NOW as i64 + 60)),
            point("b", 41.0, Some(NOW as i64 + 1_800)),
            point("c", 42.0, Some(NOW as i64 + 3_600)),
        ],
        at(40.0, 120.0),
    );
    assert_eq!(guidance(&input).ident, "B");
    input.active_index = 2;
    assert_eq!(guidance(&input).ident, "C");
    for point in &mut input.route {
        point.tot_utc_s = None;
    }
    assert_eq!(solve_tot(&input), TotSolution::default());
}

#[test]
fn ten_seconds_late_is_on_time_and_ten_seconds_early_is_not() {
    assert_eq!(predicted_phase(10.0), TotPhase::OnSpeed);
    assert_eq!(predicted_phase(10.0_f64.next_up()), TotPhase::SpeedUp);
    assert_eq!(predicted_phase(-10.0), TotPhase::SlowDown);
    assert_eq!(predicted_phase((-10.0_f64).next_up()), TotPhase::OnSpeed);
}

#[test]
fn prediction_selects_the_phase() {
    for (late_s, phase) in [
        (10.001, TotPhase::SpeedUp),
        (9.999, TotPhase::OnSpeed),
        (0.0, TotPhase::OnSpeed),
        (-9.999, TotPhase::OnSpeed),
        (-10.001, TotPhase::SlowDown),
    ] {
        let guidance = with_error(120.0, late_s);
        assert_eq!(guidance.phase, phase, "{late_s}");
        let error = guidance.eta_error_s.expect("prediction");
        assert!((error - late_s).abs() < 1e-6, "{error}");
        let delta = guidance.delta_gs_kt.expect("prediction");
        assert!(delta * late_s >= 0.0, "{delta} for {late_s}");
    }
}

#[test]
fn guidance_reads_as_a_pilot_says_it() {
    let late = with_error(120.0, 45.0);
    assert_eq!(late.words.speed_title, "Speed up");
    assert!(late.words.speed_value.starts_with('+') && late.words.speed_value.ends_with(" kt"));
    assert_eq!(
        (
            late.words.time_title.as_str(),
            late.words.time_value.as_str()
        ),
        ("Late", "0:45")
    );
    let early = with_error(120.0, -75.0);
    assert_eq!(early.words.speed_title, "Slow down");
    assert!(early.words.speed_value.starts_with('−'));
    assert_eq!(
        (
            early.words.time_title.as_str(),
            early.words.time_value.as_str()
        ),
        ("Early", "1:15")
    );
    let on_time = with_error(120.0, 4.0);
    assert_eq!(on_time.words.speed_title, "On speed");
    assert_eq!(on_time.words.time_value, "0:04");
    assert!(on_time.words.target.starts_with("B at "));
    assert!(on_time.words.target.ends_with('Z'));
}

#[test]
fn crossing_stays_up_for_five_seconds_and_hands_over() {
    let tot = NOW as i64 - 3;
    let mut input = input(
        vec![
            point("a", 39.0, None),
            point("b", 41.0, Some(tot)),
            point("c", 42.0, Some(NOW as i64 + 1_800)),
        ],
        at(41.0, 120.0),
    );
    input.active_index = 2;
    input.crossing = Some(TotCrossing {
        waypoint_id: "b".to_owned(),
        ident: "B".to_owned(),
        tot_utc_s: tot,
        crossed_utc_s: NOW,
    });
    for after in [0.0, 4.9] {
        input.now_utc_s = NOW + after;
        let crossed = guidance(&input);
        assert_eq!(crossed.phase, TotPhase::FixCrossed);
        assert_eq!(crossed.eta_error_s, Some(3.0));
        assert_eq!(crossed.words.speed_value, "B");
        assert_eq!(crossed.words.time_title, "Late");
        assert_eq!(crossed.words.time_value, "0:03");
    }
    input.now_utc_s = NOW + 5.0;
    assert_eq!(guidance(&input).ident, "C");
}

#[test]
fn last_target_ends_the_guidance_though_it_stays_active() {
    let tot = NOW as i64;
    let mut input = input(
        vec![point("a", 39.0, None), point("b", 41.0, Some(tot))],
        at(41.0, 120.0),
    );
    input.crossing = Some(TotCrossing {
        waypoint_id: "b".to_owned(),
        ident: "B".to_owned(),
        tot_utc_s: tot,
        crossed_utc_s: NOW,
    });
    input.now_utc_s = NOW + 6.0;
    assert_eq!(solve_tot(&input).guidance, None);
    // The route may be rebuilt with new ids meanwhile.
    input.route[1].id = "rebuilt".to_owned();
    assert_eq!(solve_tot(&input).guidance, None);
    // The pilot goes round and sets a new time on the same point.
    input.route[1].tot_utc_s = Some(tot + 600);
    assert_eq!(guidance(&input).tot_utc_s, tot + 600);
}

#[test]
fn without_a_prediction_the_plan_is_shown() {
    let route = || {
        vec![
            point("a", 39.0, None),
            point("b", 41.0, Some(NOW as i64 + 3_600)),
        ]
    };
    let nowhere = TotOwnship {
        latitude_deg: f64::NAN,
        longitude_deg: -74.0,
        ground_speed_kt: Some(120.0),
    };
    let no_speed = TotOwnship {
        latitude_deg: 40.0,
        longitude_deg: -74.0,
        ground_speed_kt: None,
    };
    for (ownship, degrees) in [
        (None, 2.0),
        (Some(nowhere), 2.0),
        (Some(no_speed), 1.0),
        (at(40.0, f64::NAN), 1.0),
        (at(40.0, 19.9), 1.0),
        (at(40.0, 0.0), 1.0),
    ] {
        let planned = guidance(&input(route(), ownship));
        assert_eq!(planned.phase, TotPhase::Planning, "{ownship:?}");
        let required = planned.required_gs_kt.expect("a distance and a time");
        assert!((required - degrees * DEGREE_NM).abs() < 1e-6, "{required}");
        assert_eq!(planned.delta_gs_kt, None);
        assert_eq!(planned.eta_error_s, None);
        assert_eq!(planned.words.speed_title, "Required GS");
        assert_eq!(planned.words.time_value, "1:00:00");
    }
    assert_ne!(
        guidance(&input(route(), at(40.0, 20.0))).phase,
        TotPhase::Planning
    );
}

#[test]
fn a_time_that_passed_is_missed_whatever_else_is_known() {
    for ownship in [at(40.0, 120.0), at(40.0, 5.0), None] {
        let mut input = input(
            vec![
                point("a", 39.0, None),
                point("b", 41.0, Some(NOW as i64 - 65)),
                point("c", 42.0, Some(NOW as i64 + 3_600)),
            ],
            ownship,
        );
        let missed = guidance(&input);
        assert_eq!(missed.phase, TotPhase::Missed);
        assert_eq!(missed.ident, "B");
        assert_eq!(missed.remaining_s, -65.0);
        assert_eq!(missed.required_gs_kt, None);
        assert_eq!(missed.words.time_title, "Overdue");
        assert_eq!(missed.words.time_value, "1:05");
        assert!(missed.wants_attention);
        input.now_utc_s = NOW + 86_400.0;
        assert!(!guidance(&input).wants_attention);
    }
}

#[test]
fn a_speed_out_of_reach_is_marked_and_capped() {
    for seconds in [0, 1, 200] {
        for ownship in [at(40.0, 120.0), None] {
            let target = guidance(&input(
                vec![
                    point("a", 39.0, None),
                    point("b", 41.0, Some(NOW as i64 + seconds)),
                ],
                ownship,
            ));
            assert!(target.is_unable);
            assert_eq!(target.required_gs_kt, Some(MAX_REQUIRED_GS_KT));
            assert_eq!(target.delta_gs_kt, None);
            assert_eq!(target.words.speed_title, "Unable");
            assert_eq!(target.words.speed_value, "over 999 kt");
        }
    }
    assert!(!with_error(120.0, 0.0).is_unable);
}

#[test]
fn every_number_is_finite_so_it_survives_json() {
    for ownship in [at(41.0, 1e-300), at(41.0, 1e300), at(41.0, 0.0), None] {
        for seconds in [-1, 0, 1] {
            let solution = solve_tot(&input(
                vec![
                    point("a", 39.0, None),
                    point("b", 41.0, Some(NOW as i64 + seconds)),
                ],
                ownship,
            ));
            let json = serde_json::to_string(&solution).expect("serializes");
            let back: TotSolution = serde_json::from_str(&json).expect("reads back");
            assert_eq!(back, solution);
        }
    }
    let mut broken = input(vec![point("a", 39.0, Some(0))], None);
    broken.now_utc_s = f64::NAN;
    assert_eq!(solve_tot(&broken).guidance, None);
}

#[test]
fn every_time_in_the_route_has_its_own_deviation() {
    let hour = 3_600.0;
    let at_120 = |degrees: f64| (NOW + degrees * DEGREE_NM / 120.0 * hour) as i64;
    let mut input = input(
        vec![
            point("a", 39.0, Some(NOW as i64 - 600)),
            point("b", 41.0, Some(at_120(1.0) - 90)),
            point("c", 42.0, Some(at_120(2.0) + 60)),
        ],
        at(40.0, 120.0),
    );
    input.display_utc_offset_s = -18_000;
    let points = solve_tot(&input).points;
    let deviations: Vec<Option<&str>> = points.iter().map(|p| p.deviation.as_deref()).collect();
    assert_eq!(deviations, [None, Some("1:30 late"), Some("1:00 early")]);
    assert!(points.iter().all(|p| !p.clock.ends_with('Z')));
}

#[test]
fn entries_mean_the_next_such_time() {
    // 2026-12-23 23:50:00Z.
    let now = 1_798_069_800;
    assert_eq!(format_clock(now, 0), "23:50:00Z");
    assert_eq!(parse_tot_entry("23:55:30", 0, now), Ok(now + 330));
    assert_eq!(parse_tot_entry("00:10:00", 0, now), Ok(now + 1_200));
    assert_eq!(parse_tot_entry("0010", 0, now), Ok(now + 1_200));
    assert_eq!(parse_tot_entry("001005Z", 0, now), Ok(now + 1_205));
    assert_eq!(parse_tot_entry("0:10", 0, now), Ok(now + 1_200));
    assert_eq!(parse_tot_entry("23:50:00", 0, now), Ok(now));
    assert_eq!(parse_tot_entry("23:49:59", 0, now), Ok(now + 86_399));
    // The same moment on a clock five hours behind.
    assert_eq!(parse_tot_entry("19:10:00", -18_000, now), Ok(now + 1_200));
    assert_eq!(format_clock(now + 1_200, -18_000), "19:10:00");
    // And on one that is already in the next day.
    assert_eq!(parse_tot_entry("09:00:00", 32_400, now), Ok(now + 600));
    // A `Z` names the clock itself.
    for entry in ["00:10:00Z", "0010z", " 00:10 Z "] {
        for offset_s in [0, -18_000, 32_400] {
            assert_eq!(
                parse_tot_entry(entry, offset_s, now),
                Ok(now + 1_200),
                "{entry}"
            );
        }
    }
}

#[test]
fn entries_that_are_not_a_time_say_why() {
    for entry in [
        "", "12", "12:", "12:3x", "1:2:3:4", "12345", "٠١٠٢", "+1:20", "123:00", "11:3", "11:35:2",
        "11:3:25", "Z", "11:35ZZ",
    ] {
        assert_eq!(
            parse_tot_entry(entry, 0, 0),
            Err(TotEntryError::Format),
            "{entry}"
        );
    }
    for entry in ["24:00:00", "12:60:00", "12:00:60", "2400"] {
        assert_eq!(
            parse_tot_entry(entry, 0, 0),
            Err(TotEntryError::Range),
            "{entry}"
        );
    }
}
