use super::*;
use flightdeck_map::cross_bearing::BearingReference;
use flightdeck_map::flight_plan::{
    CrossPointEdit, FlightPlanAction, FlightPlanState, UnreadRouteText, format_icao_route, reduce,
};
use great_circle::{EARTH_MEAN_RADIUS_M, Sphere};

const EARTH_M: f64 = EARTH_MEAN_RADIUS_M;

fn waypoint(ident: &str, lat: f64, lon: f64, kind: WaypointKind) -> FlightPlanWaypoint {
    FlightPlanWaypoint {
        id: format!("{ident}-{lat}"),
        point_key: String::new(),
        ident: ident.to_owned(),
        kind,
        name: format!("{ident} name"),
        region: String::new(),
        latitude_deg: lat,
        longitude_deg: lon,
        altitude_datum_m: 0.0,
        runways: Vec::new(),
        airway_or_procedure_tag: String::new(),
        altitude_constraint_tag: String::new(),
        altitude_constraint: WaypointAltitudeConstraint::None,
        turn_type: WaypointTurnType::FlyBy,
        turn_direction: WaypointTurnDirection::Auto,
        procedure_role_tag: String::new(),
        is_missed_approach: false,
        icao_definition: None,
        speed_level_change: None,
        route_modifier: None,
        tot_utc_s: None,
        joins_procedure: false,
        airway_leg: None,
    }
}

fn kewr() -> FlightPlanWaypoint {
    waypoint("KEWR", 40.6925, -74.1687, WaypointKind::Airport)
}

/// `DDMM[NS]DDDMM[EW]` as a route compiler reads it: whole minutes, named by the text.
fn from_text(text: &str) -> FlightPlanWaypoint {
    let number = |range: core::ops::Range<usize>| text[range].parse::<f64>().expect("digits");
    let lat = number(0..2) + number(2..4) / 60.0;
    let lon = number(5..8) + number(8..10) / 60.0;
    FlightPlanWaypoint {
        icao_definition: Some(text.to_owned()),
        ..waypoint(
            text,
            if &text[4..5] == "S" { -lat } else { lat },
            if &text[10..11] == "W" { -lon } else { lon },
            WaypointKind::Coordinate,
        )
    }
}

/// The route as it comes back from its text alone.
fn compiled(route: &[FlightPlanWaypoint]) -> Vec<FlightPlanWaypoint> {
    let formatted = format_icao_route(route, None, None, &UnreadRouteText::default());
    formatted
        .departure
        .into_iter()
        .chain(formatted.route_raw.split(' ').map(str::to_owned))
        .chain(formatted.destination)
        .filter(|token| token != "DCT")
        .map(|token| {
            if token.starts_with(|c: char| c.is_ascii_digit()) {
                return from_text(&token);
            }
            let known = route
                .iter()
                .find(|w| w.ident == token)
                .expect("known point");
            waypoint(&token, known.latitude_deg, known.longitude_deg, known.kind)
        })
        .collect()
}

#[test]
fn a_short_inbound_leg_survives_the_route_text() {
    let picked = waypoint("40.50N/74.50W", 40.5001, -74.5001, WaypointKind::Coordinate);
    let route = reduce(
        FlightPlanState {
            waypoints: vec![
                kewr(),
                picked.clone(),
                waypoint("KABE", 40.6521, -75.4408, WaypointKind::Airport),
            ],
            active_waypoint_index: 1,
            destination_runway: None,
            active_departure_procedure: None,
            active_arrival_procedure: None,
            active_approach_procedure: None,
            direct_to_origin: None,
            direct_to_intercept_deg: None,
            sequencing_suspended: false,
            active_hold: None,
            parallel_offset_nm: 0.0,
            unread: UnreadRouteText::default(),
            route_revision: 0,
            body_radius_meters: EARTH_M,
        },
        FlightPlanAction::CrossPointAtBearing(CrossPointEdit {
            target: picked,
            inbound_id: "inbound".to_owned(),
            bearing_deg: 233.0,
            reference: BearingReference::True,
            leg_length_nm: 1.0,
            is_earth: true,
            direct_to: false,
            ownship_position: None,
        }),
    )
    .state
    .waypoints;
    let saved = extract_waypoint_overrides(&route);
    let json = serde_json::to_string(&saved).expect("serializes");
    let read: Vec<WaypointNavOverride> = serde_json::from_str(&json).expect("reads back");
    let restored = apply_waypoint_overrides(&read, compiled(&route));

    assert_eq!(restored.len(), 4);
    for (before, after) in route.iter().zip(&restored) {
        assert_eq!(after.ident, before.ident);
        assert_eq!(after.name, before.name);
        let moved_m = Sphere::EARTH.distance_m(before.position(), after.position());
        assert!(moved_m < 0.02, "{moved_m}");
    }
    assert_eq!(restored[1].ident, "PT-IN233T-1");
}

#[test]
fn a_time_on_target_stays_with_the_visit_it_was_set_on() {
    let mut route = vec![
        kewr(),
        waypoint("SBJ", 40.583, -74.742, WaypointKind::Vor),
        kewr(),
    ];
    route[2].tot_utc_s = Some(1_798_000_000);
    let saved = extract_waypoint_overrides(&route);
    assert_eq!(saved.len(), 1);
    assert_eq!((saved[0].ident.as_str(), saved[0].occurrence), ("KEWR", 1));
    let times: Vec<Option<i64>> = apply_waypoint_overrides(&saved, compiled(&route))
        .iter()
        .map(|w| w.tot_utc_s)
        .collect();
    assert_eq!(times, [None, None, Some(1_798_000_000)]);
}

#[test]
fn constraints_and_turns_come_back() {
    let mut fix = waypoint("SBJ", 40.583, -74.742, WaypointKind::Vor);
    fix.turn_type = WaypointTurnType::FlyOver;
    fix.turn_direction = WaypointTurnDirection::Left;
    let base = vec![kewr(), fix, kewr()];
    for constraint in [
        WaypointAltitudeConstraint::At { feet: 2_000 },
        WaypointAltitudeConstraint::AtOrAbove { feet: 3_000 },
        WaypointAltitudeConstraint::AtOrBelow { feet: 18_000 },
        WaypointAltitudeConstraint::Between {
            lower_feet: 2_000,
            upper_feet: 4_000,
        },
    ] {
        let mut route = base.clone();
        route[1].altitude_constraint = constraint;
        let saved = extract_waypoint_overrides(&route);
        let restored = apply_waypoint_overrides(&saved, compiled(&route));
        assert_eq!(restored[1].altitude_constraint, constraint);
        assert_eq!(restored[1].turn_type, WaypointTurnType::FlyOver);
        assert_eq!(restored[1].turn_direction, WaypointTurnDirection::Left);
    }
}

#[test]
fn a_plain_route_needs_no_overrides_and_a_lost_point_is_left_out() {
    let mut route = vec![kewr(), waypoint("SBJ", 40.583, -74.742, WaypointKind::Vor)];
    assert!(extract_waypoint_overrides(&route).is_empty());
    route[1].tot_utc_s = Some(1);
    let saved = extract_waypoint_overrides(&route);
    let shorter = vec![kewr()];
    assert_eq!(apply_waypoint_overrides(&saved, shorter.clone()), shorter);
}

#[test]
fn a_point_named_by_fix_and_bearing_is_placed_by_its_text() {
    let route = [FlightPlanWaypoint {
        icao_definition: Some("SBJ180020".to_owned()),
        ..waypoint("SBJ180020", 40.2, -74.7, WaypointKind::Coordinate)
    }];
    assert!(extract_waypoint_overrides(&route).is_empty());
}
