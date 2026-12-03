//! Hardware-capture regression tests for custom panel waypoints, Direct-To auto-sync,
//! Flight Stream 210 NMEA/AHRS/0x30 wire decoding, reconnect resets, and anti-flicker ADS-B tracking.

use std::error::Error;

use sim_flightdeck::connext::plan::{
    decode_fpn_route, decode_fpn_waypoints, encode_fpn_ri_body, encode_fpn_ri_raw_record,
};
use sim_flightdeck::connext::{decode_hex, encode_data_record};
use sim_flightdeck::gdl90::{Gdl90ParticipantReport, encode_participant_frame};
use sim_flightdeck::{FlightDeckSession, PlanetaryReference, RouteWaypoint, TelemetrySourceMode};
use world::surveillance::{AddressNamespace, EmitterCategory};

const TEST_IDENTITY48: [u8; 48] = [
    0x21, 0x53, 0x7c, 0x8b, 0x28, 0xb8, 0xdc, 0x1c, 0x43, 0xd5, 0x4d, 0xbb, 0x7c, 0xa5, 0x98, 0xd5,
    0x75, 0xc4, 0x88, 0x02, 0xe6, 0xab, 0xba, 0xd5, 0x59, 0x89, 0xf3, 0xeb, 0x5a, 0x51, 0x48, 0x57,
    0x13, 0x5c, 0xc9, 0x8e, 0x01, 0x1d, 0x35, 0x5b, 0xb2, 0xf2, 0xd0, 0x3e, 0xdf, 0xa3, 0x38, 0x1d,
];

#[test]
fn panel_custom_user_waypoints_and_direct_to_roundtrip_cleanly() -> Result<(), Box<dyn Error>> {
    let custom_route = b"FPN/RP:F:47N,N40315W074359:F:N40342W074418:F:N403812W0734634(HOME1):F:,N40415W074101:F:USR01,N40450W074200";
    let decoded = decode_fpn_waypoints(custom_route);
    assert_eq!(decoded.len(), 5);
    assert_eq!(decoded.first().map(|w| w.ident.as_str()), Some("47N"));
    assert_eq!(decoded.get(2).map(|w| w.ident.as_str()), Some("HOME1"));
    assert_eq!(decoded.get(4).map(|w| w.ident.as_str()), Some("USR01"));
    assert!((decoded.get(1).ok_or("missing bare coord")?.latitude_deg - 40.57).abs() < 0.01);
    assert!((decoded.get(2).ok_or("missing HOME1")?.longitude_deg - (-73.7723)).abs() < 0.01);

    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.set_source_mode(TelemetrySourceMode::ConnextLive);
    let mut dto_stream = encode_data_record(0x0c, 0x02, 0x50, 0x1000, b"FPN/RP");
    dto_stream.extend_from_slice(&encode_data_record(
        0x0c,
        0x10,
        0x50,
        0x1000,
        b"FPN/RP:OF:USR01,N40350W074445",
    ));
    session.ingest_connext_bytes(&dto_stream, 2_500);
    let status = session.surveillance_and_panel_status_json();
    assert!(
        status
            .contains("\"panel_active_leg\":{\"from\":null,\"to\":\"USR01\",\"to_lat\":40.583333")
    );

    let fpn_ri = encode_fpn_ri_body(&[
        RouteWaypoint {
            ident: "KEWR".to_owned(),
            latitude_deg: 40.6925,
            longitude_deg: -74.1687,
            has_coords: true,
            altitude_constraint: None,
        },
        RouteWaypoint {
            ident: "40.53N/74.60W".to_owned(),
            latitude_deg: 40.5300,
            longitude_deg: -74.6000,
            has_coords: true,
            altitude_constraint: None,
        },
    ])?;
    let fpn_str = std::str::from_utf8(&fpn_ri)?;
    assert_eq!(fpn_str, "FPN/RI:F:KEWR,N40416W074101:F:N40318W074360");
    assert_eq!(decode_fpn_waypoints(&fpn_ri).len(), 2);
    Ok(())
}

#[test]
fn real_fs210_nul_nmea_ahrs_and_opaque_0x30_slot_decode_cleanly() -> Result<(), Box<dyn Error>> {
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.configure_connext_auth(9, &TEST_IDENTITY48, &[0x47; 588]);
    session.set_source_mode(TelemetrySourceMode::ConnextLive);

    let mut stream = encode_data_record(
        0x0c,
        0x00,
        0x20,
        0x0000,
        b"$GPGGA,084652.19,4031.595975,N,07435.743186,W,0,00,00.0,00023.1,M,0033.7,M,,*43\r\n\0",
    );
    stream.extend_from_slice(&encode_data_record(
        0x0c,
        0x02,
        0x20,
        0x0000,
        b"$GPRMC,084652.19,V,4031.595975,N,07435.743186,W,0000.0,000.0,040826,012.2,W,N*1F\r\n\0",
    ));
    stream.extend_from_slice(&encode_data_record(
        0x0c,
        0x00,
        0x21,
        0x0000,
        &decode_hex("03643f10fe73c2022700fdfffdff0000")?,
    ));
    session.ingest_connext_bytes(&stream, 1_000);
    let snap = session.render_frame(1_050)?;
    assert!(!snap.ownship.gnss_valid);
    assert!(
        snap.ownship
            .pitch_deg
            .is_some_and(|p| (p - 3.878).abs() < 0.1)
    );
    assert!(snap.ownship.true_heading_deg.is_some());
    assert!(
        session
            .surveillance_and_panel_status_json()
            .contains("GARMIN (NO FIX)")
    );

    session.reset_connext();
    assert!(
        session
            .surveillance_and_panel_status_json()
            .contains("\"panel_phase\":\"await_greeting\"")
    );
    Ok(())
}

#[test]
fn internet_adsb_seen_pos_and_sticky_ghost_dedup_prevent_flicker() -> Result<(), Box<dyn Error>> {
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.set_source_mode(TelemetrySourceMode::ConnextLive);
    let internet_json = br#"{"ac":[
        {"hex":"a4b5c6","flight":"DAL402  ","lat":40.7812,"lon":-74.0510,"alt_baro":4500,"gs":220.5,"track":215.0,"type":"adsb_icao","nic":8,"nac_p":9,"seen_pos":18.0}
    ]}"#;
    assert_eq!(session.ingest_internet_adsb_json(internet_json, 60_000), 1);
    let snap_active = session.render_frame(70_000)?;
    let active_target = snap_active
        .traffic
        .iter()
        .find(|t| t.callsign == "DAL402")
        .ok_or("missing active DAL402")?;
    assert!(active_target.active);

    let snap_coasting = session.render_frame(95_000)?;
    let coasting_target = snap_coasting
        .traffic
        .iter()
        .find(|t| t.callsign == "DAL402")
        .ok_or("DAL402 dropped while coasting")?;
    assert!(!coasting_target.active);

    let primary = Gdl90ParticipantReport {
        namespace: AddressNamespace::Icao,
        address: 0xA8_FCAA,
        latitude_deg: 40.6650,
        longitude_deg: -74.2100,
        pressure_altitude_ft: Some(2_800),
        track_or_heading_deg: Some(45.0),
        horizontal_speed_kt: Some(180.0),
        vertical_speed_fpm: Some(0.0),
        airborne: true,
        nic: 9,
        nac_p: 9,
        emitter_category: Some(EmitterCategory::LargeAircraft),
        callsign: Some("JBU1990".to_owned()),
        traffic_alert: false,
    };
    let ghost = Gdl90ParticipantReport {
        namespace: AddressNamespace::TisbTrackFile,
        address: 0x33_1020,
        latitude_deg: 40.6660,
        longitude_deg: -74.2088,
        pressure_altitude_ft: Some(2_875),
        track_or_heading_deg: Some(47.0),
        horizontal_speed_kt: Some(176.0),
        vertical_speed_fpm: Some(0.0),
        airborne: true,
        nic: 7,
        nac_p: 7,
        emitter_category: None,
        callsign: None,
        traffic_alert: false,
    };
    session.ingest_gdl90_bytes(&encode_participant_frame(0x14, &primary), 95_010);
    session.ingest_gdl90_bytes(&encode_participant_frame(0x14, &ghost), 95_020);
    let snap2 = session.render_frame(95_100)?;
    assert_eq!(
        snap2
            .traffic
            .iter()
            .filter(|t| t.address_hex == "A8FCAA" || t.address_hex == "331020")
            .count(),
        1
    );

    let drifted_ghost = Gdl90ParticipantReport {
        latitude_deg: 40.6699,
        longitude_deg: -74.2072,
        pressure_altitude_ft: Some(2_950),
        ..ghost
    };
    session.ingest_gdl90_bytes(&encode_participant_frame(0x14, &drifted_ghost), 96_000);
    let snap3 = session.render_frame(96_050)?;
    assert_eq!(
        snap3
            .traffic
            .iter()
            .filter(|t| t.address_hex == "A8FCAA" || t.address_hex == "331020")
            .count(),
        1
    );
    Ok(())
}

#[test]
fn garmin_gfp_procedures_ident_only_tokens_and_vtf_decode_cleanly() -> Result<(), Box<dyn Error>> {
    let gfp_vtf = b"FPN/RP:DA:KPDX:D:LAVAA5.YKM:R:10R:F:YKM.V448.GEG:F:SEA,N47261W122186:AA:KHIO:A:HELNS5.SEA(13O):AP:R13";
    let parsed = decode_fpn_route(gfp_vtf);
    assert_eq!(
        parsed.departure_tag.as_deref(),
        Some("LAVAA5.YKM (RWY 10R)")
    );
    assert_eq!(parsed.arrival_tag.as_deref(), Some("HELNS5.SEA(13O)"));
    assert_eq!(parsed.approach_tag.as_deref(), Some("R13"));
    let idents: Vec<&str> = parsed.waypoints.iter().map(|w| w.ident.as_str()).collect();
    assert_eq!(idents, vec!["KPDX", "YKM", "V448", "GEG", "SEA", "KHIO"]);
    assert_eq!(parsed.waypoints.first().map(|w| w.has_coords), Some(false));
    assert_eq!(parsed.waypoints.get(4).map(|w| w.has_coords), Some(true));

    let gfp_iaf = b"FPN/RI:DA:KEWR:F:SBJ,N40350W074445:AA:N51:AP:R22.PIYIN";
    let parsed_iaf = decode_fpn_route(gfp_iaf);
    assert_eq!(parsed_iaf.approach_tag.as_deref(), Some("R22.PIYIN"));

    let raw_rec = encode_fpn_ri_raw_record(std::str::from_utf8(gfp_iaf)?)?;
    assert!(raw_rec.ends_with(gfp_iaf));

    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.set_source_mode(TelemetrySourceMode::ConnextLive);
    let tx_batches =
        session.write_panel_flight_plan_json("{\"fpn_body\":\"FPN/RI:DA:KEWR:AA:N51:AP:R22\"}")?;
    assert_eq!(tx_batches.len(), 1);
    session.ingest_connext_bytes(
        &encode_data_record(0x0c, 0x02, 0x50, 0x1000, gfp_iaf),
        5_000,
    );
    let status = session.surveillance_and_panel_status_json();
    assert!(status.contains("\"panel_last_tx_fpn_raw\":\"FPN/RI:DA:KEWR:AA:N51:AP:R22\""));
    assert!(status.contains("\"panel_approach_tag\":\"R22.PIYIN\""));
    assert!(status.contains("\"has_coords\":false"));

    let fpn_with_alt = b"FPN/RP:F:KEWR,N40415W074101:F:47N,N40315W074359@2000:F:SBJ,N40350W074445/A4000A:F:SOLBG,N40352W074440,3000B:F:ARD,N40152W074544:AL:2500-4500";
    let decoded_alt = decode_fpn_route(fpn_with_alt);
    let alts: Vec<Option<&str>> = decoded_alt
        .waypoints
        .iter()
        .map(|w| w.altitude_constraint.as_deref())
        .collect();
    assert_eq!(
        alts,
        vec![
            None,
            Some("@2000"),
            Some(">=4000"),
            Some("<=3000"),
            Some("2500-4500"),
        ]
    );
    session.ingest_connext_bytes(
        &encode_data_record(0x0c, 0x02, 0x50, 0x1000, fpn_with_alt),
        5_500,
    );
    let alt_status = session.surveillance_and_panel_status_json();
    assert!(alt_status.contains("\"altitude_constraint\":\"@2000\""));
    assert!(alt_status.contains("\"altitude_constraint\":\">=4000\""));
    assert!(alt_status.contains("\"altitude_constraint\":\"2500-4500\""));
    Ok(())
}
