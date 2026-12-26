//! Route edits that cross a point on a bearing or at a time (`flightdeck_map::flight_plan`).

use flightdeck_map::cross_bearing::{BearingReference, CrossBearingRequest, cross_bearing_leg};
use flightdeck_map::flight_plan::{
    CrossPointEdit, FlightPlanAction, FlightPlanGeoJsonInput, FlightPlanReduceResult,
    FlightPlanState, FlightPlanUndoSnapshot, FlightPlanWaypoint, UnreadRouteText,
    WaypointAltitudeConstraint, WaypointKind, WaypointTurnDirection, WaypointTurnType,
    build_flight_plan_geojson, format_icao_route, reduce,
};
use great_circle::Sphere;

const EARTH_M: f64 = great_circle::EARTH_MEAN_RADIUS_M;

fn waypoint(ident: &str, lat: f64, lon: f64, kind: WaypointKind) -> FlightPlanWaypoint {
    FlightPlanWaypoint {
        id: format!("id-{ident}"),
        point_key: String::new(),
        ident: ident.to_owned(),
        kind,
        name: ident.to_owned(),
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

fn sbj() -> FlightPlanWaypoint {
    waypoint("SBJ", 40.583, -74.742, WaypointKind::Vor)
}

fn kabe() -> FlightPlanWaypoint {
    waypoint("KABE", 40.6521, -75.4408, WaypointKind::Airport)
}

fn state(waypoints: Vec<FlightPlanWaypoint>, active_waypoint_index: usize) -> FlightPlanState {
    FlightPlanState {
        waypoints,
        active_waypoint_index,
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
    }
}

fn cross(target: FlightPlanWaypoint, bearing_deg: f64, leg_length_nm: f64) -> CrossPointEdit {
    CrossPointEdit {
        target,
        inbound_id: format!("inbound-{bearing_deg}-{leg_length_nm}"),
        bearing_deg,
        reference: BearingReference::True,
        leg_length_nm,
        is_earth: true,
        direct_to: false,
        ownship_position: None,
    }
}

fn direct(edit: CrossPointEdit, own: FlightPlanWaypoint) -> CrossPointEdit {
    CrossPointEdit {
        direct_to: true,
        ownship_position: Some(own),
        ..edit
    }
}

fn reduce_crossing(state: FlightPlanState, edit: CrossPointEdit) -> FlightPlanReduceResult {
    reduce(state, FlightPlanAction::CrossPointAtBearing(edit))
}

fn idents(state: &FlightPlanState) -> Vec<&str> {
    state.waypoints.iter().map(|w| w.ident.as_str()).collect()
}

fn active_ident(state: &FlightPlanState) -> &str {
    let active = state.waypoints.get(state.active_waypoint_index);
    active.map_or("no active point", |w| &w.ident)
}

#[test]
fn a_point_on_the_route_gets_its_inbound_point_directly_before_it() {
    let before = state(vec![kewr(), sbj(), kabe()], 1);
    // The point picked on the map has its own id; place and name say it is the one on the route.
    let picked = FlightPlanWaypoint {
        id: "picked-on-map".to_owned(),
        ..sbj()
    };
    let result = reduce_crossing(before, cross(picked, 270.0, 5.0));
    assert!(result.mutated);
    assert_eq!(
        idents(&result.state),
        ["KEWR", "SBJ-IN270T-5", "SBJ", "KABE"]
    );
    assert_eq!(active_ident(&result.state), "SBJ-IN270T-5");
    let (inbound, target) = (&result.state.waypoints[1], &result.state.waypoints[2]);
    assert_eq!(inbound.kind, WaypointKind::Coordinate);
    assert_eq!(inbound.name, "5 NM inbound leg to cross SBJ on 270°T");
    let back = Sphere::EARTH.leg(target.position(), inbound.position());
    assert!((back.initial_bearing_deg - 90.0).abs() < 1e-6);
    assert!((back.distance_nm() - 5.0).abs() < 1e-6);
}

#[test]
fn a_point_off_the_route_is_added_with_its_inbound_point() {
    let result = reduce_crossing(state(vec![kewr(), kabe()], 1), cross(sbj(), 270.0, 2.0));
    assert_eq!(
        idents(&result.state),
        ["KEWR", "SBJ-IN270T-2", "SBJ", "KABE"]
    );
    // The pair lies on the leg being flown, so it comes before KABE.
    assert_eq!(active_ident(&result.state), "SBJ-IN270T-2");

    let later = waypoint("KIPT", 41.2418, -76.9211, WaypointKind::Airport);
    let short = waypoint("LANNA", 40.6, -75.03, WaypointKind::Fix);
    let ahead = state(vec![kewr(), sbj(), kabe(), later], 1);
    let on_a_later_leg = reduce_crossing(ahead, cross(short, 270.0, 2.0));
    assert_eq!(on_a_later_leg.state.waypoints[3].ident, "LANNA");
    assert_eq!(active_ident(&on_a_later_leg.state), "SBJ");

    let empty = reduce_crossing(state(Vec::new(), 0), cross(sbj(), 270.0, 2.0));
    assert_eq!(idents(&empty.state), ["SBJ-IN270T-2", "SBJ"]);
    assert_eq!(active_ident(&empty.state), "SBJ");
}

#[test]
fn a_direct_leg_goes_to_the_inbound_point() {
    let own = waypoint("PPOS", 40.8, -74.2, WaypointKind::Coordinate);
    let on_route = reduce_crossing(
        state(vec![kewr(), sbj(), kabe()], 2),
        direct(cross(sbj(), 270.0, 5.0), own.clone()),
    );
    assert_eq!(active_ident(&on_route.state), "SBJ-IN270T-5");
    assert_eq!(on_route.state.direct_to_origin, Some(own.clone()));

    let off_route = reduce_crossing(
        state(vec![kewr(), kabe()], 1),
        direct(cross(sbj(), 270.0, 5.0), own.clone()),
    );
    assert_eq!(
        idents(&off_route.state),
        ["KEWR", "SBJ-IN270T-5", "SBJ", "KABE"]
    );
    assert_eq!(active_ident(&off_route.state), "SBJ-IN270T-5");

    let empty = reduce_crossing(state(Vec::new(), 0), direct(cross(sbj(), 270.0, 5.0), own));
    assert_eq!(idents(&empty.state), ["PPOS", "SBJ-IN270T-5", "SBJ"]);
    assert_eq!(active_ident(&empty.state), "SBJ-IN270T-5");
}

#[test]
fn crossing_the_same_point_again_changes_the_crossing() {
    let first = reduce_crossing(
        state(vec![kewr(), sbj(), kabe()], 1),
        cross(sbj(), 270.0, 5.0),
    );
    let second = reduce_crossing(first.state, cross(sbj(), 180.0, 1.0));
    assert_eq!(
        idents(&second.state),
        ["KEWR", "SBJ-IN180T-1", "SBJ", "KABE"]
    );
    assert_eq!(active_ident(&second.state), "SBJ-IN180T-1");
}

#[test]
fn a_route_that_returns_uses_the_visit_that_was_picked_or_the_one_ahead() {
    let later = FlightPlanWaypoint {
        id: "sbj-again".to_owned(),
        ..sbj()
    };
    let route = vec![kewr(), sbj(), kabe(), later.clone(), kewr()];
    let by_id = reduce_crossing(state(route.clone(), 1), cross(later, 90.0, 1.0));
    assert_eq!(by_id.state.waypoints[3].ident, "SBJ-IN090T-1");
    let picked = FlightPlanWaypoint {
        id: "picked-on-map".to_owned(),
        ..sbj()
    };
    let ahead = reduce_crossing(state(route, 2), cross(picked, 90.0, 1.0));
    assert_eq!(ahead.state.waypoints[3].ident, "SBJ-IN090T-1");
}

#[test]
fn a_round_trip_is_crossed_where_it_arrives() {
    let home = FlightPlanWaypoint {
        id: "home-again".to_owned(),
        ..kewr()
    };
    let picked = FlightPlanWaypoint {
        id: "picked-on-map".to_owned(),
        ..kewr()
    };
    let route = vec![kewr(), sbj(), home];
    for active in [0, 1, 2] {
        let result = reduce_crossing(
            state(route.clone(), active),
            cross(picked.clone(), 90.0, 5.0),
        );
        assert_eq!(
            idents(&result.state),
            ["KEWR", "SBJ", "KEWR-IN090T-5", "KEWR"],
            "{active}"
        );
    }
    // Picked by name, the departure stays the departure.
    assert!(!reduce_crossing(state(route, 0), cross(kewr(), 90.0, 5.0)).mutated);
}

#[test]
fn crossings_that_cannot_be_flown_change_nothing() {
    let route = state(vec![kewr(), sbj(), kabe()], 1);
    for edit in [
        cross(sbj(), 400.0, 5.0),
        cross(sbj(), 270.0, 0.0),
        // The route starts here, so no leg arrives.
        cross(kewr(), 270.0, 5.0),
    ] {
        let result = reduce_crossing(route.clone(), edit);
        assert!(!result.mutated);
        assert_eq!(result.state, route);
    }
}

#[test]
fn one_snapshot_takes_the_whole_edit_back() {
    let before = state(vec![kewr(), kabe()], 1);
    let snapshot = FlightPlanUndoSnapshot {
        waypoints: before.waypoints.clone(),
        active_waypoint_index: before.active_waypoint_index,
        destination_runway: None,
        active_departure_procedure: None,
        active_arrival_procedure: None,
        active_approach_procedure: None,
        unread: UnreadRouteText::default(),
    };
    let after = reduce_crossing(before.clone(), cross(sbj(), 270.0, 5.0));
    let undone = reduce(
        after.state,
        FlightPlanAction::RestoreSnapshot {
            snapshot: Box::new(snapshot),
        },
    );
    assert_eq!(undone.state.waypoints, before.waypoints);
}

/// Field 15 has whole minutes, so a short leg can round onto the crossed point.
#[test]
fn filed_text_keeps_the_inbound_point_apart_from_its_neighbours() {
    let near = waypoint("40.50N/74.50W", 40.5001, -74.5001, WaypointKind::Coordinate);
    for bearing in (0..360).step_by(15) {
        let result = reduce_crossing(
            state(vec![kewr(), near.clone(), kabe()], 1),
            cross(near.clone(), f64::from(bearing), 0.5),
        );
        let text = format_icao_route(
            &result.state.waypoints,
            None,
            None,
            &UnreadRouteText::default(),
        )
        .route_raw;
        let tokens: Vec<&str> = text.split(' ').filter(|t| *t != "DCT").collect();
        assert_eq!(tokens.len(), 2, "{text}");
        assert_ne!(tokens[0], tokens[1], "{bearing}");
        assert_eq!(tokens[1], "4030N07430W");
    }
}

#[test]
fn time_on_target_is_set_cleared_and_dropped_when_the_route_turns_round() {
    let set = |tot_utc_s| FlightPlanAction::SetTimeOnTarget {
        id: "id-SBJ".to_owned(),
        tot_utc_s,
    };
    let route = state(vec![kewr(), sbj(), kabe()], 1);
    let timed = reduce(route.clone(), set(Some(1_798_000_000)));
    assert!(timed.mutated);
    assert_eq!(timed.state.waypoints[1].tot_utc_s, Some(1_798_000_000));
    assert!(!reduce(timed.state.clone(), set(Some(1_798_000_000))).mutated);
    assert_eq!(
        reduce(timed.state.clone(), set(None)).state.waypoints,
        route.waypoints
    );
    let reversed = reduce(timed.state, FlightPlanAction::ReverseRoute);
    assert!(
        reversed
            .state
            .waypoints
            .iter()
            .all(|w| w.tot_utc_s.is_none())
    );
}

#[test]
fn a_timed_point_is_labelled_on_the_map() {
    let mut timed = sbj();
    timed.tot_utc_s = Some(1_798_000_000);
    let input: FlightPlanGeoJsonInput = serde_json::from_value(serde_json::json!({
        "waypoints": [kewr(), timed, kabe()], "activeWaypointIndex": 1, "bodyRadiusMeters": EARTH_M,
    }))
    .expect("parses");
    let map: serde_json::Value =
        serde_json::from_str(&build_flight_plan_geojson(&input)).expect("is JSON");
    let labels: Vec<_> = map["features"]
        .as_array()
        .expect("has features")
        .iter()
        .filter(|f| f["properties"]["kind"] == "waypoint_time")
        .map(|f| f["properties"]["label"].clone())
        .collect();
    assert_eq!(labels, ["TOT 04:26:40Z"]);
}

#[test]
fn a_crossing_being_set_up_is_drawn_to_the_point() {
    let leg = cross_bearing_leg(&CrossBearingRequest {
        ident: "SBJ".to_owned(),
        latitude_deg: sbj().latitude_deg,
        longitude_deg: sbj().longitude_deg,
        bearing_deg: 270.0,
        reference: BearingReference::True,
        leg_length_nm: 10.0,
        is_earth: true,
        body_radius_meters: EARTH_M,
    })
    .expect("can be flown");
    let input: FlightPlanGeoJsonInput = serde_json::from_value(serde_json::json!({
        "waypoints": [kewr(), kabe()], "activeWaypointIndex": 1, "bodyRadiusMeters": EARTH_M,
        "crossingPreview": leg,
    }))
    .expect("parses");
    let map: serde_json::Value =
        serde_json::from_str(&build_flight_plan_geojson(&input)).expect("is JSON");
    let line = map["features"]
        .as_array()
        .expect("has features")
        .iter()
        .find(|f| f["properties"]["kind"] == "preview_leg")
        .expect("draws the leg")["geometry"]["coordinates"]
        .clone();
    let line: Vec<[f64; 2]> = serde_json::from_value(line).expect("is a line");
    let (first, last) = (line.first().expect("starts"), line.last().expect("ends"));
    assert!(first[0] > -74.6, "starts east of the point: {first:?}");
    assert!((last[0] - sbj().longitude_deg).abs() < 1e-9, "{last:?}");
    assert!((last[1] - sbj().latitude_deg).abs() < 1e-9, "{last:?}");
}

#[test]
fn actions_read_the_wire_names_clients_send() {
    let action: FlightPlanAction =
        serde_json::from_str(r#"{"kind":"setTimeOnTarget","id":"id-SBJ","totUtcS":1798000000}"#)
            .expect("parses");
    assert_eq!(
        action,
        FlightPlanAction::SetTimeOnTarget {
            id: "id-SBJ".to_owned(),
            tot_utc_s: Some(1_798_000_000)
        }
    );
    let json = serde_json::to_value(FlightPlanAction::CrossPointAtBearing(cross(
        sbj(),
        270.0,
        5.0,
    )))
    .expect("serializes");
    assert_eq!(json["kind"], "crossPointAtBearing");
    assert_eq!(json["reference"], "true");
    assert_eq!(json["legLengthNm"], 5.0);
}
