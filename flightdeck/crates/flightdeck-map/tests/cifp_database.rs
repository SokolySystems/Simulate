//! Unit tests for `flightdeck_map::cifp` (`FBCIFP01` parsing, airways, procedures, VTF, and splicing).

use std::path::Path;

use flightdeck_map::cifp::{
    AssembleProcedureRequest, CifpAltitudeConstraint, CifpDatabase, SpliceProcedureRequest,
    splice_procedure_waypoints, tokenize_route_tokens,
};
use flightdeck_map::flight_plan::{
    FlightPlanWaypoint, WaypointAltitudeConstraint, WaypointKind, WaypointTurnDirection,
    WaypointTurnType,
};
use serde_json::Value;

fn pad8(s: &str) -> [u8; 8] {
    let mut out = [0_u8; 8];
    for (d, b) in out.iter_mut().zip(s.as_bytes().iter().copied()) {
        *d = b;
    }
    out
}

fn push_awy_fix(
    out: &mut Vec<u8>,
    ident: &str,
    kind: u8,
    brk: bool,
    lat: f64,
    lon: f64,
    min_alt: u16,
) {
    out.extend_from_slice(&pad8(ident));
    out.extend_from_slice(b"K6");
    out.push(kind);
    out.push(u8::from(brk));
    out.extend_from_slice(&((lat * 1_000_000.0).round() as i32).to_le_bytes());
    out.extend_from_slice(&((lon * 1_000_000.0).round() as i32).to_le_bytes());
    out.extend_from_slice(&(min_alt / 100).to_le_bytes());
    out.extend_from_slice(&180_u16.to_le_bytes());
}

#[allow(clippy::too_many_arguments)]
fn push_leg(
    out: &mut Vec<u8>,
    ident: &str,
    pt: &[u8; 2],
    alt_code: u8,
    flags: u8,
    lat: f64,
    lon: f64,
    alt1: u32,
) {
    out.extend_from_slice(&pad8(ident));
    out.extend_from_slice(pt);
    out.push(3);
    out.push(alt_code);
    out.push(flags);
    out.push(0);
    out.extend_from_slice(&210_u16.to_le_bytes());
    out.extend_from_slice(&((lat * 1_000_000.0).round() as i32).to_le_bytes());
    out.extend_from_slice(&((lon * 1_000_000.0).round() as i32).to_le_bytes());
    out.extend_from_slice(&alt1.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());
}

fn push_synthetic_airway_v3(out: &mut Vec<u8>) {
    out.extend_from_slice(&pad8("V3"));
    out.push(b'V');
    out.push(0);
    out.extend_from_slice(&4_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());

    push_awy_fix(out, "SBJ", 1, false, 40.5830, -74.7418, 2500);
    push_awy_fix(out, "PTW", 1, false, 40.2222, -75.5602, 3000);
    push_awy_fix(out, "MXE", 1, true, 39.9181, -75.6708, 2200);
    push_awy_fix(out, "EMI", 1, false, 39.4950, -76.9786, 2500);
}

fn push_synthetic_iap(out: &mut Vec<u8>) {
    out.extend_from_slice(&pad8("KEWR"));
    out.extend_from_slice(&pad8("I22L"));
    out.push(2);
    out.push(b'I');
    out.extend_from_slice(&2_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());

    out.extend_from_slice(&pad8("VINGS"));
    out.push(2);
    out.push(b'A');
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&0_u32.to_le_bytes());

    out.extend_from_slice(&pad8(""));
    out.push(1);
    out.push(b'I');
    out.extend_from_slice(&3_u16.to_le_bytes());
    out.extend_from_slice(&1_u32.to_le_bytes());

    push_leg(
        out,
        "VINGS",
        b"IF",
        2,
        (1 << 0) | (1 << 2),
        40.82,
        -74.08,
        3000,
    );
    push_leg(
        out,
        "DANDY",
        b"CF",
        1,
        (1 << 0) | (1 << 3),
        40.76,
        -74.12,
        2200,
    );
    push_leg(
        out,
        "RW22L",
        b"CF",
        1,
        (1 << 0) | (1 << 4),
        40.70,
        -74.16,
        65,
    );
    push_leg(
        out,
        "PATRN",
        b"DF",
        2,
        (1 << 0) | (1 << 1),
        40.55,
        -74.22,
        2000,
    );
}

fn build_synthetic_fbcifp01() -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"FBCIFP01");
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(b"2612");
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&4_u32.to_le_bytes());
    out.extend_from_slice(&1_u32.to_le_bytes());
    out.extend_from_slice(&2_u32.to_le_bytes());
    out.extend_from_slice(&4_u32.to_le_bytes());
    out.extend_from_slice(&[0_u8; 12]);
    push_synthetic_airway_v3(&mut out);
    push_synthetic_iap(&mut out);
    out
}

#[test]
fn parses_airways_and_geojson() {
    assert!(CifpDatabase::from_bytes(b"BAD".to_vec()).is_none());
    let maybe_db = CifpDatabase::from_bytes(build_synthetic_fbcifp01());
    assert!(maybe_db.is_some());
    let Some(db) = maybe_db else {
        return;
    };
    assert!(db.is_loaded());
    assert_eq!(db.metadata().airac_code, "2612");

    let fwd = db
        .expand_airway("V3", "SBJ", "MXE", false)
        .unwrap_or_default();
    assert_eq!(
        fwd.iter().map(|w| w.ident.as_str()).collect::<Vec<_>>(),
        vec!["PTW", "MXE"]
    );
    let rev = db
        .expand_airway("V3", "MXE", "SBJ", true)
        .unwrap_or_default();
    assert_eq!(
        rev.iter().map(|w| w.ident.as_str()).collect::<Vec<_>>(),
        vec!["MXE", "PTW", "SBJ"]
    );
    assert!(db.expand_airway("V3", "SBJ", "EMI", false).is_none());

    let geo: Value =
        serde_json::from_str(&db.airways_geojson(39.0, -77.5, 41.0, -74.0, true, false))
            .unwrap_or(Value::Null);
    assert_eq!(
        geo.get("features").and_then(Value::as_array).map(Vec::len),
        Some(1)
    );
    assert_eq!(
        CifpAltitudeConstraint::At { feet: 18_000 }.concise_label(),
        "@FL180"
    );
}

#[test]
fn assembles_procedures_and_vtf() {
    let maybe_db = CifpDatabase::from_bytes(build_synthetic_fbcifp01());
    assert!(maybe_db.is_some());
    let Some(db) = maybe_db else {
        return;
    };
    let procs = db.procedures_for_airport("EWR", Some(2));
    assert_eq!(procs.len(), 1);
    assert_eq!(
        procs.first().map(|p| p.human_title.as_str()),
        Some("ILS RWY 22L")
    );
    assert_eq!(
        procs
            .first()
            .and_then(|p| p.associated_runway_designator.as_deref()),
        Some("22L")
    );

    let maybe_assembled = db.assemble_procedure(&AssembleProcedureRequest {
        airport_ident: "KEWR".to_owned(),
        kind: 2,
        procedure_ident: "I22L".to_owned(),
        runway_transition_ident: None,
        enroute_or_feeder_transition_ident: Some("VINGS".to_owned()),
        is_vectors_to_final: false,
        partial_start_fix_ident: None,
        partial_exit_fix_ident: None,
        include_missed_approach: true,
    });
    assert!(maybe_assembled.is_some());
    let Some(assembled) = maybe_assembled else {
        return;
    };
    assert_eq!(assembled.waypoints.len(), 4);
    assert_eq!(
        assembled.waypoints.get(2).map(|w| w.turn_type),
        Some(WaypointTurnType::FlyOver)
    );
    assert!(
        assembled
            .waypoints
            .get(3)
            .is_some_and(|w| w.is_missed_approach)
    );

    let vtf = db.assemble_procedure(&AssembleProcedureRequest {
        airport_ident: "KEWR".to_owned(),
        kind: 2,
        procedure_ident: "I22L".to_owned(),
        runway_transition_ident: None,
        enroute_or_feeder_transition_ident: Some("VINGS".to_owned()),
        is_vectors_to_final: true,
        partial_start_fix_ident: None,
        partial_exit_fix_ident: None,
        include_missed_approach: false,
    });
    assert_eq!(
        vtf.as_ref().and_then(|v| v.vtf_faf_ident.as_deref()),
        Some("DANDY")
    );
}

#[test]
fn tokenizes_routes_and_splices_approaches() {
    let maybe_db = CifpDatabase::from_bytes(build_synthetic_fbcifp01());
    assert!(maybe_db.is_some());
    let Some(db) = maybe_db else {
        return;
    };
    let maybe_assembled = db.assemble_procedure(&AssembleProcedureRequest {
        airport_ident: "KEWR".to_owned(),
        kind: 2,
        procedure_ident: "I22L".to_owned(),
        runway_transition_ident: None,
        enroute_or_feeder_transition_ident: Some("VINGS".to_owned()),
        is_vectors_to_final: false,
        partial_start_fix_ident: None,
        partial_exit_fix_ident: None,
        include_missed_approach: true,
    });
    assert!(maybe_assembled.is_some());
    let Some(assembled) = maybe_assembled else {
        return;
    };
    assert_eq!(
        tokenize_route_tokens(&["SBJ.V3.MXE".to_owned(), "40.58/-74.70".to_owned()]),
        vec!["SBJ", "V3", "MXE", "40.58/-74.70"]
    );
    let spliced = splice_procedure_waypoints(&SpliceProcedureRequest {
        current_waypoints: vec![FlightPlanWaypoint {
            id: "apt-1".to_owned(),
            point_key: "apt:KEWR".to_owned(),
            ident: "KEWR".to_owned(),
            kind: WaypointKind::Airport,
            name: "Newark".to_owned(),
            region: String::new(),
            latitude_deg: 40.6925,
            longitude_deg: -74.1687,
            altitude_datum_m: 5.5,
            runways: vec!["04R".to_owned(), "22L".to_owned()],
            airway_or_procedure_tag: String::new(),
            altitude_constraint_tag: String::new(),
            altitude_constraint: WaypointAltitudeConstraint::None,
            turn_type: WaypointTurnType::FlyBy,
            turn_direction: WaypointTurnDirection::Auto,
            procedure_role_tag: String::new(),
            is_missed_approach: false,
        }],
        kind: 2,
        airport_ident: "KEWR".to_owned(),
        short_badge: "ILS 22L".to_owned(),
        associated_runway_designator: Some("22L".to_owned()),
        raw_legs: assembled.waypoints,
        airport_waypoint: None,
    });
    assert_eq!(spliced.explicit_runway.as_deref(), Some("22L"));
    assert_eq!(
        spliced.waypoints.last().map(|w| w.ident.as_str()),
        Some("PATRN")
    );
}

#[test]
fn reads_real_local_cifp_binary_when_present() {
    let real_path =
        Path::new("/Users/fangluo/FSgame/target/ipad-bundle-resources/cifp_procedures.bin");
    if !real_path.is_file() {
        return;
    }
    let maybe_db = CifpDatabase::from_file(real_path);
    assert!(maybe_db.is_some());
    let Some(db) = maybe_db else {
        return;
    };
    assert!(db.is_loaded());
    assert!(db.lookup_airway("V3").is_some());
    assert!(!db.procedures_for_airport("KEWR", None).is_empty());
}
