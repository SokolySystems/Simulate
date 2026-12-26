//! Unit tests for `flightdeck_map::flight_plan` (F1–F8 invariants, constraints, metrics, GeoJSON).

use flightdeck_map::flight_plan::{
    ActiveHoldPattern, CorridorGeoInput, FlightPlanAction, FlightPlanGeoJsonInput, FlightPlanState,
    FlightPlanWaypoint, LoadedProcedureSelection, UnreadRouteText, VerticalProfileInput,
    VerticalProfileTerrainSample, WaypointAltitudeConstraint, WaypointKind, WaypointTurnDirection,
    WaypointTurnType, along_track_sample_coordinates, approx_magnetic_variation_deg,
    build_flight_plan_geojson, build_vertical_profile_snapshot, normalize_ascii_route_ident,
    normalized_state, parse_altitude_constraint, parse_altitude_constraint_feet, reduce,
    resolve_corridor_fixes,
};
use serde_json::Value;

fn empty_state() -> FlightPlanState {
    FlightPlanState {
        waypoints: Vec::new(),
        active_waypoint_index: 0,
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
        body_radius_meters: 6_371_000.0,
    }
}

fn wp(
    id: &str,
    ident: &str,
    lat: f64,
    lon: f64,
    kind: WaypointKind,
    runways: &[&str],
) -> FlightPlanWaypoint {
    FlightPlanWaypoint {
        id: id.to_owned(),
        point_key: String::new(),
        ident: ident.to_owned(),
        kind,
        name: ident.to_owned(),
        region: String::new(),
        latitude_deg: lat,
        longitude_deg: lon,
        altitude_datum_m: 0.0,
        runways: runways.iter().map(|r| (*r).to_owned()).collect(),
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

#[test]
fn f1_f3_append_duplicate_and_active_leg_invariants() {
    let mut s = empty_state();
    let ewr = wp(
        "1",
        "KEWR",
        40.6925,
        -74.1687,
        WaypointKind::Airport,
        &["04R", "22L"],
    );
    let sbj = wp("2", "SBJ", 40.5830, -74.7418, WaypointKind::Vor, &[]);
    let n51 = wp(
        "3",
        "N51",
        40.6259,
        -74.7364,
        WaypointKind::Airport,
        &["12", "30"],
    );

    let r1 = reduce(
        s,
        FlightPlanAction::AppendWaypoint {
            waypoint: ewr.clone(),
        },
    );
    assert!(r1.mutated);
    assert_eq!(r1.state.active_waypoint_index, 0);
    s = r1.state;

    let dup = reduce(
        s.clone(),
        FlightPlanAction::AppendWaypoint { waypoint: ewr },
    );
    assert!(!dup.mutated);

    let r2 = reduce(s, FlightPlanAction::AppendWaypoint { waypoint: sbj });
    assert!(r2.mutated);
    assert_eq!(r2.state.active_waypoint_index, 1);

    let r3 = reduce(r2.state, FlightPlanAction::AppendWaypoint { waypoint: n51 });
    assert!(r3.mutated);
    assert_eq!(r3.state.active_waypoint_index, 1);
    assert_eq!(r3.state.destination_runway.as_deref(), Some("12"));

    let mut invalid = r3.state.clone();
    invalid.active_waypoint_index = 0;
    invalid.direct_to_origin = None;
    assert_eq!(normalized_state(invalid).active_waypoint_index, 1);
}

#[test]
fn f4_f6_remove_reverse_and_direct_to_ppos() {
    let ewr = wp(
        "1",
        "KEWR",
        40.6925,
        -74.1687,
        WaypointKind::Airport,
        &["04R"],
    );
    let jfk = wp(
        "2",
        "KJFK",
        40.6398,
        -73.7789,
        WaypointKind::Airport,
        &["04L"],
    );
    let mut s = empty_state();
    s = reduce(
        s,
        FlightPlanAction::SetWaypoints {
            waypoints: vec![ewr, jfk.clone()],
            destination_runway: None,
            preferred_active_id: None,
            preferred_active_index: None,
            reset_procedures: true,
            unread: None,
        },
    )
    .state;

    let rev = reduce(s, FlightPlanAction::ReverseRoute).state;
    assert_eq!(
        rev.waypoints.first().map(|w| w.ident.as_str()),
        Some("KJFK")
    );
    assert_eq!(rev.destination_runway.as_deref(), Some("04R"));

    let empty = reduce(empty_state(), FlightPlanAction::ClearAll).state;
    let ppos = wp("p", "PPOS", 40.5, -74.5, WaypointKind::Coordinate, &[]);
    let dto = reduce(
        empty,
        FlightPlanAction::DirectTo {
            target: jfk,
            ownship_position: Some(ppos),
            intercept_course_true_deg: None,
        },
    )
    .state;
    assert_eq!(dto.waypoints.len(), 2);
    assert_eq!(dto.active_waypoint_index, 1);
    assert!(dto.direct_to_origin.is_some());
}

#[test]
fn procedures_and_constraints_round_trip() {
    assert_eq!(
        parse_altitude_constraint("+4000"),
        Some(WaypointAltitudeConstraint::AtOrAbove { feet: 4000 })
    );
    assert_eq!(
        parse_altitude_constraint("3000..5000"),
        Some(WaypointAltitudeConstraint::Between {
            lower_feet: 3000,
            upper_feet: 5000,
        })
    );
    assert_eq!(
        parse_altitude_constraint_feet("6200 FT-10000 FT · FAF"),
        (Some(6200.0), Some(10000.0))
    );
    assert_eq!(
        parse_altitude_constraint_feet("+11000 FT"),
        (Some(11000.0), None)
    );
    assert_eq!(
        normalize_ascii_route_ident(" kewr / 40.6 "),
        Some(" KEWR / 40.6 ".to_owned())
    );

    let mut s = empty_state();
    let ewr = wp(
        "1",
        "KEWR",
        40.6925,
        -74.1687,
        WaypointKind::Airport,
        &["04R"],
    );
    let n51 = wp(
        "2",
        "N51",
        40.6259,
        -74.7364,
        WaypointKind::Airport,
        &["12"],
    );
    s = reduce(
        s,
        FlightPlanAction::ApplyProcedure {
            waypoints: vec![ewr, n51],
            selection: LoadedProcedureSelection {
                kind: 2,
                airport_ident: "N51".to_owned(),
                procedure_ident: "RNAV12".to_owned(),
                human_title: "RNAV (GPS) RWY 12".to_owned(),
                short_badge: "RNAV 12".to_owned(),
                runway_transition_ident: Some("12".to_owned()),
                enroute_or_feeder_transition_ident: None,
                is_vectors_to_final: false,
                partial_start_fix_ident: None,
                partial_exit_fix_ident: None,
                include_missed_approach: true,
                is_partial: false,
                has_vector_legs: false,
                vtf_faf_ident: None,
                vtf_faf_lat_deg: None,
                vtf_faf_lon_deg: None,
                vtf_inbound_course_true_deg: None,
            },
            explicit_destination_runway: Some("12".to_owned()),
        },
    )
    .state;
    assert!(s.active_approach_procedure.is_some());

    let cleared = reduce(s, FlightPlanAction::ClearProcedure { proc_kind: 2 }).state;
    assert!(cleared.active_approach_procedure.is_none());
}

#[test]
fn geojson_and_corridor_build() {
    let mut iaf = wp("1", "BONIE", 40.55, -74.55, WaypointKind::Fix, &[]);
    iaf.procedure_role_tag = "IAF".to_owned();
    iaf.altitude_constraint = WaypointAltitudeConstraint::AtOrAbove { feet: 3000 };
    let mut faf = wp("2", "MABLE", 40.60, -74.65, WaypointKind::Fix, &[]);
    faf.procedure_role_tag = "FAF".to_owned();
    faf.altitude_constraint = WaypointAltitudeConstraint::At { feet: 1800 };
    let apt = wp(
        "3",
        "N51",
        40.6259,
        -74.7364,
        WaypointKind::Airport,
        &["12"],
    );

    let fixes =
        resolve_corridor_fixes(&[iaf.clone(), faf.clone(), apt.clone()], 105.0, 6_371_000.0);
    assert_eq!(fixes.len(), 3);
    assert!(
        fixes
            .get(2)
            .is_some_and(|f| (f.glidepath_ft - 155.0).abs() < 1e-6)
    );

    let mut geo_in = base_geo_input(vec![iaf.clone(), faf.clone(), apt.clone()], 1);
    geo_in.kml_coords = vec![[-74.2, 40.6], [-74.7, 40.62]];
    geo_in.preview_primary = vec![iaf.clone(), apt.clone()];
    geo_in.preview_missed = vec![faf.clone()];
    geo_in.preview_points = vec![iaf.clone(), apt.clone(), faf.clone()];
    geo_in.corridor = Some(CorridorGeoInput {
        airport_elev_ft: 105.0,
        waypoints: vec![iaf, faf, apt],
        precision_glideslope: true,
    });
    let json_str = build_flight_plan_geojson(&geo_in);
    let Ok(parsed) = serde_json::from_str::<Value>(&json_str) else {
        return;
    };
    assert_eq!(
        parsed.get("type").and_then(Value::as_str),
        Some("FeatureCollection")
    );
    assert!(
        parsed
            .get("features")
            .and_then(Value::as_array)
            .is_some_and(|a| a.len() > 10)
    );
}

#[test]
fn along_track_samples_and_vertical_profile_build() {
    let faf = wp("1", "DNW", 43.8, -110.2, WaypointKind::Fix, &[]);
    let rwy = wp(
        "2",
        "KJAC",
        43.607,
        -110.737,
        WaypointKind::Airport,
        &["19"],
    );
    let corridor = vec![faf, rwy];
    let samples = along_track_sample_coordinates(&corridor, 6_371_000.0, 12);
    assert_eq!(samples.len(), 12);
    assert!(samples.last().is_some_and(|s| s.distance_nm > 10.0));
    let maybe_snap = build_vertical_profile_snapshot(&VerticalProfileInput {
        title: "ILS Z RWY 19".to_owned(),
        airport_elev_ft: 6451.0,
        waypoints: corridor,
        active_ident: Some("DNW".to_owned()),
        body_radius_meters: 6_371_000.0,
        ownship_lat_deg: Some(43.7),
        ownship_lon_deg: Some(-110.45),
        ownship_altitude_msl_m: Some(2800.0),
        terrain_samples: vec![VerticalProfileTerrainSample {
            distance_nm: 0.0,
            elevation_ft: 6451.0,
        }],
        precision_glideslope: true,
        is_preview: false,
    });
    assert!(maybe_snap.is_some());
    if let Some(snap) = maybe_snap {
        assert!(snap.total_distance_nm > 10.0);
        assert!(snap.max_chart_ft >= snap.min_chart_ft + 2000.0);
        assert_eq!(snap.fixes.len(), 2);
        assert!(snap.decision_altitude_ft.is_some());
        assert!(snap.ownship_distance_nm.is_some());
    }
}

fn base_geo_input(waypoints: Vec<FlightPlanWaypoint>, active_idx: usize) -> FlightPlanGeoJsonInput {
    FlightPlanGeoJsonInput {
        kml_coords: Vec::new(),
        waypoints,
        active_waypoint_index: active_idx,
        body_radius_meters: 6_371_000.0,
        preview_primary: Vec::new(),
        preview_missed: Vec::new(),
        preview_points: Vec::new(),
        crossing_preview: None,
        standby_waypoints: Vec::new(),
        alternate1_waypoints: Vec::new(),
        alternate2_waypoints: Vec::new(),
        corridor: None,
        direct_to_origin: None,
        direct_to_intercept_deg: None,
        active_hold: None,
        parallel_offset_nm: 0.0,
    }
}

fn set_route(waypoints: Vec<FlightPlanWaypoint>) -> FlightPlanState {
    reduce(
        empty_state(),
        FlightPlanAction::SetWaypoints {
            waypoints,
            destination_runway: None,
            preferred_active_id: None,
            preferred_active_index: None,
            reset_procedures: false,
            unread: None,
        },
    )
    .state
}

fn dto(
    state: FlightPlanState,
    target: FlightPlanWaypoint,
    ppos: FlightPlanWaypoint,
    intercept: Option<f64>,
) -> FlightPlanState {
    reduce(
        state,
        FlightPlanAction::DirectTo {
            target,
            ownship_position: Some(ppos),
            intercept_course_true_deg: intercept,
        },
    )
    .state
}

#[test]
fn direct_to_ppos_on_route_off_route_and_intercept() {
    let ewr = wp("1", "KEWR", 40.6925, -74.1687, WaypointKind::Airport, &[]);
    let sbj = wp("2", "SBJ", 40.5830, -74.7418, WaypointKind::Vor, &[]);
    let jfk = wp("3", "KJFK", 40.6398, -73.7789, WaypointKind::Airport, &[]);
    let ppos = wp("p", "PPOS", 40.50, -74.30, WaypointKind::Coordinate, &[]);
    let base = set_route(vec![ewr, sbj, jfk.clone()]);
    let on_route = dto(base.clone(), jfk, ppos.clone(), Some(375.0));
    assert_eq!(on_route.active_waypoint_index, 2);
    assert_eq!(
        on_route.direct_to_origin.as_ref().map(|w| w.ident.as_str()),
        Some("PPOS")
    );
    assert_eq!(on_route.direct_to_intercept_deg, Some(15.0));

    let teb = wp("4", "KTEB", 40.8501, -74.0608, WaypointKind::Airport, &[]);
    let off = dto(base, teb, ppos, Some(240.0));
    assert_eq!((off.waypoints.len(), off.active_waypoint_index), (4, 1));
    assert_eq!(
        off.direct_to_origin.as_ref().map(|w| w.ident.as_str()),
        Some("PPOS")
    );
    assert_eq!(off.direct_to_intercept_deg, Some(240.0));
}

#[test]
fn tactical_hold_intercept_and_missed_approach() {
    let ewr = wp("1", "KEWR", 40.6925, -74.1687, WaypointKind::Airport, &[]);
    let mut map_pt = wp("2", "MAP01", 40.72, -74.05, WaypointKind::Fix, &[]);
    map_pt.is_missed_approach = true;
    let ppos = wp("p", "PPOS", 40.60, -74.20, WaypointKind::Coordinate, &[]);
    let mut s = set_route(vec![ewr.clone(), map_pt]);
    s = reduce(
        s,
        FlightPlanAction::SetSequencingSuspended { suspended: true },
    )
    .state;
    s = reduce(s, FlightPlanAction::SetParallelOffset { offset_nm: 35.0 }).state;
    assert!((s.parallel_offset_nm - 20.0).abs() < 1e-9);
    let hold = ActiveHoldPattern {
        fix_id: "1".to_owned(),
        fix_ident: "KEWR".to_owned(),
        latitude_deg: ewr.latitude_deg,
        longitude_deg: ewr.longitude_deg,
        inbound_course_true_deg: 90.0,
        leg_length_nm: 4.0,
        right_turns: true,
    };
    s = reduce(s, FlightPlanAction::SetHoldPattern { hold: Some(hold) }).state;
    s = dto(s, ewr, ppos, Some(45.0));
    let mut geo_in = base_geo_input(s.waypoints.clone(), s.active_waypoint_index);
    geo_in.direct_to_origin = s.direct_to_origin.clone();
    geo_in.direct_to_intercept_deg = s.direct_to_intercept_deg;
    geo_in.active_hold = s.active_hold.clone();
    let geo_str = build_flight_plan_geojson(&geo_in);
    assert!(geo_str.contains("\"direct_to_intercept\"") && geo_str.contains("\"hold_pattern\""));

    let m = reduce(s, FlightPlanAction::ActivateMissedApproach).state;
    assert!(
        m.active_waypoint_index == 1
            && !m.sequencing_suspended
            && m.direct_to_origin.is_none()
            && m.direct_to_intercept_deg.is_none()
    );
}

#[test]
fn parallel_offset_xtk_and_magvar_conventions() {
    let ewr = wp("1", "KEWR", 40.6925, -74.1687, WaypointKind::Airport, &[]);
    let jfk = wp("2", "KJFK", 40.6398, -73.7789, WaypointKind::Airport, &[]);
    let mut geo_in = base_geo_input(vec![ewr, jfk], 1);
    geo_in.parallel_offset_nm = -3.5;
    assert!(build_flight_plan_geojson(&geo_in).contains("\"parallel_offset\""));

    let kjfk_var = approx_magnetic_variation_deg(40.64, -73.78);
    let ksea_var = approx_magnetic_variation_deg(47.45, -122.31);
    assert!(kjfk_var < -8.0 && kjfk_var > -18.0);
    assert!(ksea_var > 10.0 && ksea_var < 20.0);
}
