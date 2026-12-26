use super::*;

const EARTH_M: f64 = great_circle::EARTH_MEAN_RADIUS_M;
const NM_DEG: f64 = 1_852.0 / EARTH_M * 180.0 / core::f64::consts::PI;

/// A point `north_nm`, `east_nm` from the active point, which is on the equator.
fn offset(north_nm: f64, east_nm: f64) -> LatLon {
    LatLon::new(north_nm * NM_DEG, east_nm * NM_DEG)
}

/// Northbound over the active point with a right turn to the east after it.
fn input(ownship: LatLon, ground_speed_kt: f64) -> SequencingInput<'static> {
    SequencingInput {
        ownship,
        ground_speed_kt,
        leg_start: Some(offset(-20.0, 0.0)),
        active: offset(0.0, 0.0),
        next: Some(offset(0.0, 20.0)),
        is_fly_over: false,
        has_time_on_target: false,
        role_tag: "",
        active_is_missed_approach: false,
        next_is_missed_approach: false,
        is_suspended: false,
        body_radius_meters: EARTH_M,
    }
}

fn action(input: &SequencingInput<'_>) -> SequencingAction {
    decide_sequencing(input).action
}

#[test]
fn fly_by_points_pass_when_the_turn_has_to_start() {
    // A right angle turn: the aircraft is abeam the outbound course at any distance, so the lead
    // decides. It is 1 NM at 180 kt and never under 0.35 or over 2.5.
    for (south_nm, gs_kt, expected) in [
        (0.99, 180.0, SequencingAction::Advance),
        (1.01, 180.0, SequencingAction::Hold),
        (0.34, 30.0, SequencingAction::Advance),
        (0.36, 30.0, SequencingAction::Hold),
        (2.49, 900.0, SequencingAction::Advance),
        (2.51, 900.0, SequencingAction::Hold),
    ] {
        assert_eq!(
            action(&input(offset(-south_nm, 0.0), gs_kt)),
            expected,
            "{south_nm} {gs_kt}"
        );
    }
    // Straight ahead there is no turn to lead.
    let mut straight = input(offset(-0.9, 0.0), 180.0);
    straight.next = Some(offset(20.0, 0.0));
    assert_eq!(action(&straight), SequencingAction::Hold);
    straight.ownship = offset(-0.3, 0.0);
    assert_eq!(action(&straight), SequencingAction::Advance);
}

#[test]
fn fly_over_points_have_no_lead() {
    for (south_nm, expected) in [
        (0.24, SequencingAction::Advance),
        (0.26, SequencingAction::Hold),
    ] {
        let over = SequencingInput {
            is_fly_over: true,
            ..input(offset(-south_nm, 0.0), 180.0)
        };
        assert_eq!(action(&over), expected);
    }
}

#[test]
fn missed_approach_legs_wait_for_the_pilot() {
    let at_point = offset(0.0, 0.0);
    for boundary in [
        SequencingInput {
            role_tag: "MAPt",
            ..input(at_point, 90.0)
        },
        SequencingInput {
            next_is_missed_approach: true,
            ..input(at_point, 90.0)
        },
    ] {
        assert_eq!(action(&boundary), SequencingAction::Suspend);
    }
    let within = SequencingInput {
        active_is_missed_approach: true,
        next_is_missed_approach: true,
        ..input(at_point, 90.0)
    };
    assert_eq!(action(&within), SequencingAction::Advance);
}

#[test]
fn nothing_passes_on_the_ground_when_suspended_or_at_the_last_point() {
    let at_point = offset(0.0, 0.0);
    for gs_kt in [19.9, 0.0, f64::NAN] {
        assert_eq!(action(&input(at_point, gs_kt)), SequencingAction::Hold);
    }
    let suspended = SequencingInput {
        is_suspended: true,
        ..input(at_point, 90.0)
    };
    assert_eq!(action(&suspended), SequencingAction::Hold);
    let last = SequencingInput {
        next: None,
        ..input(at_point, 90.0)
    };
    assert_eq!(action(&last), SequencingAction::Hold);
}

#[test]
fn a_timed_point_is_crossed_abeam_and_dated_to_that_moment() {
    let timed = |ownship| SequencingInput {
        has_time_on_target: true,
        ..input(ownship, 180.0)
    };
    // Where a fly-by point would already have passed.
    let before = decide_sequencing(&timed(offset(-0.3, 0.0)));
    assert_eq!(before.action, SequencingAction::Hold);
    assert_eq!(before.crossed_ago_s, None);

    // 0.1 NM beyond abeam and half a mile to the side: two seconds at 180 kt.
    let after = decide_sequencing(&timed(offset(0.1, 0.5)));
    assert_eq!(after.action, SequencingAction::Advance);
    let ago = after.crossed_ago_s.expect("crossed");
    assert!((ago - 2.0).abs() < 0.01, "{ago}");

    // Passing far to the side is not crossing it.
    assert_eq!(
        decide_sequencing(&timed(offset(0.1, 1.5))).crossed_ago_s,
        None
    );
}

#[test]
fn a_timed_point_is_crossed_even_when_the_leg_does_not_change() {
    let beyond = offset(0.05, 0.0);
    let last = SequencingInput {
        has_time_on_target: true,
        next: None,
        ..input(beyond, 120.0)
    };
    let decision = decide_sequencing(&last);
    assert_eq!(decision.action, SequencingAction::Hold);
    assert!(decision.crossed_ago_s.is_some());

    let no_start = SequencingInput {
        leg_start: None,
        ..last
    };
    assert_eq!(decide_sequencing(&no_start).crossed_ago_s, Some(0.0));
}
