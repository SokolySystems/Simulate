//! End-to-end integration tests for `flightdeck-core`.

use std::error::Error;

use flightdeck_core::connext::{decode_hex, encode_ahrs_record};
use flightdeck_core::gdl90::{
    Gdl90AhrsReport, Gdl90Decoder, Gdl90Message, Gdl90ParticipantReport, crc16_gdl90,
    encode_ahrs_frame, encode_participant_frame,
};
use flightdeck_core::{
    AirspaceAlertLevel, CrownBlend, FlightDeckSession, HeadPose, MAX_VIRTUAL_OPACITY,
    MIN_PASSTHROUGH_FRACTION, PlanetaryReference, TelemetrySourceMode, TrafficThreat,
    build_aircraft_state, decode_frame_header, encode_frame_snapshot, encode_glyph_pack,
    verified_glyph_pack,
};
use world::surveillance::{AddressNamespace, EmitterCategory};

#[test]
fn digital_crown_blend_always_preserves_real_world_passthrough_floor() {
    for step in -20..=120 {
        let raw = step as f32 * 0.01;
        let weights = CrownBlend::new(raw).weights();
        assert!(weights.passthrough_fraction >= MIN_PASSTHROUGH_FRACTION);
        assert!(weights.virtual_terrain_opacity <= MAX_VIRTUAL_OPACITY);
        assert!(
            (weights.passthrough_fraction + weights.virtual_terrain_opacity - 1.0).abs() < 1e-5
        );
    }

    let nan_weights = CrownBlend::new(f32::NAN).weights();
    assert_eq!(nan_weights.crown_turn, 0.0);
    assert!((nan_weights.passthrough_fraction - 1.0).abs() < 1e-6);

    let mut crown = CrownBlend::new(0.8);
    crown.rotate_by(0.9);
    let maxed = crown.weights();
    assert!((maxed.virtual_terrain_opacity - 0.85).abs() < 1e-6);
    assert!((maxed.passthrough_fraction - 0.15).abs() < 1e-6);
}

#[test]
fn connext_live_capture_decodes_ownship_traffic_callsigns_and_route() -> Result<(), Box<dyn Error>>
{
    const REAL_CAPTURE_ROWS: &[(u64, &str)] = &[
        (0, "010f00020000000000000000000114"),
        (
            2002,
            "012f000c00100000f00a332e3232003547483030323735360047505320313735003030362d42323830302d31390000",
        ),
        (
            2158,
            "010c000c00220000000040430159000c002000002447504747412c3035353731392e38302c343033312e3630323733372c4e2c30373433352e3736373737352c572c322c31342c30302e382c30303032342e382c4d2c303033332e372c4d2c2c2a34390d0a0118000c0021000000000000000000000000000000000109000c102100000001a4000c02300000006c89a1a9d11c30f4ca2f000000008000004e3139383830202000fbffffff0400a8fcaa41b01c09cbca3fd1001c61fe13034a42553139393000008d05ffff00aa430c43c71c3835cb39d10020510271034457493233363300005d05ffff00ea60a35f361da495cabfd300a7e1ff510541544e3333343500007e12ffff00214b3c33661c6febc99fd500ebf1ff2905444c48343939000000381cffff010e000c0250001046504e2f5250010e000c1050001046504e2f5250",
        ),
        (
            5000,
            "015f000c0250001046504e2f52503a463a34374e2c4e3430333135573037343335393a463a53424a2c4e3430333530573037343434353a463a4a464b2c4e3430333830573037333436333a463a4b4d54502c4e3431303436573037313535320138000c1050001046504e2f52503a4f4e3a34374e2c4e3430333135573037343335393a4f463a53424a2c4e343033353057303734343435",
        ),
    ];

    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.set_source_mode(TelemetrySourceMode::ConnextLive);

    // At t = 0 ms only the 0x02 control handshake has arrived; GNSS must remain honestly invalid.
    let &(t0, hex0) = &REAL_CAPTURE_ROWS[0];
    let _ = session.ingest_connext_bytes(&decode_hex(hex0)?, t0);
    let boot_snap = session.render_frame(0)?;
    assert!(!boot_snap.ownship.gnss_valid);

    let _ =
        session.ingest_connext_bytes(&decode_hex(REAL_CAPTURE_ROWS[1].1)?, REAL_CAPTURE_ROWS[1].0);
    let _ =
        session.ingest_connext_bytes(&decode_hex(REAL_CAPTURE_ROWS[2].1)?, REAL_CAPTURE_ROWS[2].0);
    let telemetry_snap = session.render_frame(2_200)?;
    assert!(telemetry_snap.ownship.gnss_valid);
    assert_eq!(
        telemetry_snap
            .ownship
            .identity
            .as_ref()
            .and_then(|id| id.callsign.as_deref()),
        Some("N19880")
    );
    assert_eq!(telemetry_snap.ownship.pressure_altitude_ft, Some(192.0));
    // Connext carries neither airspeed nor vertical speed; before dh/dt is derived, both stay None.
    assert_eq!(telemetry_snap.ownship.indicated_airspeed_kt, None);
    assert_eq!(telemetry_snap.ownship.vertical_speed_fpm, None);

    let _ =
        session.ingest_connext_bytes(&decode_hex(REAL_CAPTURE_ROWS[3].1)?, REAL_CAPTURE_ROWS[3].0);
    let snap = session.render_frame(5_100)?;
    assert_eq!(snap.ownship.indicated_airspeed_kt, None);

    let route_idents: Vec<&str> = snap
        .ownship
        .route
        .waypoints
        .iter()
        .map(|w| w.ident.as_str())
        .collect();
    assert_eq!(route_idents, vec!["47N", "SBJ", "JFK", "KMTP"]);
    assert!(snap.ownship.route.active_leg.is_some());

    let callsigns: Vec<&str> = snap.traffic.iter().map(|t| t.callsign.as_str()).collect();
    for expected in ["JBU1990", "DWI2363", "ATN3345", "DLH499"] {
        assert!(
            callsigns.contains(&expected),
            "missing Connext ADS-B callsign {expected} in {callsigns:?}"
        );
    }

    // Ingest an airborne Connext AHRS frame and verify WMM2025 true heading + HWD 3D strokes.
    let _ = session.ingest_connext_bytes(&encode_ahrs_record(275.0, 4.0, -8.0), 5_200);
    let air_snap = session.render_frame(5_250)?;
    assert!(air_snap.ownship.true_heading_deg.is_some());
    assert!(!air_snap.instruments.hwd_3d_strokes_enu.is_empty());
    assert_eq!(air_snap.ownship.indicated_airspeed_kt, None);
    Ok(())
}

#[test]
fn gdl90_crc_and_live_ownship_traffic_ahrs_roundtrip() -> Result<(), Box<dyn Error>> {
    // Official FAA GDL-90 Public ICD §2.2.3.3 heartbeat FCS check vector (`0x8BB3`, LSB-first `B3 8B`).
    let icd_heartbeat = [0x00_u8, 0x81, 0x41, 0xDB, 0xD0, 0x08, 0x02];
    assert_eq!(crc16_gdl90(&icd_heartbeat), 0x8BB3);

    let own = Gdl90ParticipantReport {
        namespace: AddressNamespace::Icao,
        address: 0xAD_1234,
        latitude_deg: 40.5800,
        longitude_deg: -74.4600,
        pressure_altitude_ft: Some(3_000),
        track_or_heading_deg: Some(60.0),
        horizontal_speed_kt: Some(130.0),
        vertical_speed_fpm: Some(256.0),
        airborne: true,
        nic: 9,
        nac_p: 9,
        emitter_category: Some(EmitterCategory::LightAircraft),
        callsign: Some("N123SV".to_owned()),
        traffic_alert: false,
    };
    let traffic = Gdl90ParticipantReport {
        namespace: AddressNamespace::Icao,
        address: 0xA8_FCAA,
        latitude_deg: 40.5920,
        longitude_deg: -74.4350,
        pressure_altitude_ft: Some(3_400),
        track_or_heading_deg: Some(240.0),
        horizontal_speed_kt: Some(185.0),
        vertical_speed_fpm: Some(-512.0),
        airborne: true,
        nic: 8,
        nac_p: 8,
        emitter_category: Some(EmitterCategory::LargeAircraft),
        callsign: Some("JBU1990".to_owned()),
        traffic_alert: true,
    };
    let ahrs = Gdl90AhrsReport {
        roll_deg: Some(-12.5),
        pitch_deg: Some(4.2),
        heading_deg: Some(73.0),
        heading_is_magnetic: true,
        indicated_airspeed_kt: Some(126.0),
        true_airspeed_kt: Some(133.0),
    };

    let mut stream = encode_participant_frame(0x0A, &own);
    stream.extend_from_slice(&encode_participant_frame(0x14, &traffic));
    stream.extend_from_slice(&encode_ahrs_frame(&ahrs));

    let mut dec = Gdl90Decoder::new();
    let decoded = dec.ingest(&stream);
    assert_eq!(decoded.len(), 3);
    assert!(matches!(decoded.first(), Some(Gdl90Message::Ownship(_))));

    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.set_source_mode(TelemetrySourceMode::Gdl90Live);
    session.ingest_gdl90_bytes(&stream, 1_000);
    let snap = session.render_frame(1_050)?;
    assert_eq!(snap.gdl90_frames, 3);
    assert_eq!(snap.ownship.indicated_airspeed_kt, Some(126.0));
    assert!(snap.traffic.iter().any(|t| t.callsign == "JBU1990"));
    Ok(())
}

fn sample_gdl90_stream() -> (Gdl90ParticipantReport, Vec<u8>) {
    let own = Gdl90ParticipantReport {
        namespace: AddressNamespace::Icao,
        address: 0xAD_1234,
        latitude_deg: 40.5850,
        longitude_deg: -74.5100,
        pressure_altitude_ft: Some(2_400),
        track_or_heading_deg: Some(72.0),
        horizontal_speed_kt: Some(120.0),
        vertical_speed_fpm: Some(0.0),
        airborne: true,
        nic: 9,
        nac_p: 9,
        emitter_category: Some(EmitterCategory::LightAircraft),
        callsign: Some("N123SV".to_owned()),
        traffic_alert: false,
    };
    let traffic = Gdl90ParticipantReport {
        namespace: AddressNamespace::Icao,
        address: 0xA8_8420,
        latitude_deg: 40.5920,
        longitude_deg: -74.4750,
        pressure_altitude_ft: Some(2_450),
        track_or_heading_deg: Some(252.0),
        horizontal_speed_kt: Some(180.0),
        vertical_speed_fpm: Some(0.0),
        airborne: true,
        nic: 8,
        nac_p: 8,
        emitter_category: Some(EmitterCategory::LargeAircraft),
        callsign: Some("UAL842".to_owned()),
        traffic_alert: true,
    };
    let ahrs = Gdl90AhrsReport {
        roll_deg: Some(0.0),
        pitch_deg: Some(2.0),
        heading_deg: Some(72.0),
        heading_is_magnetic: true,
        indicated_airspeed_kt: Some(115.0),
        true_airspeed_kt: Some(120.0),
    };
    let mut stream = encode_participant_frame(0x0A, &own);
    stream.extend_from_slice(&encode_participant_frame(0x14, &traffic));
    stream.extend_from_slice(&encode_ahrs_frame(&ahrs));
    (own, stream)
}

#[test]
fn gdl90_live_airspace_cpa_threats_and_hwd_compact_mode() -> Result<(), Box<dyn Error>> {
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    assert_eq!(session.source_mode(), TelemetrySourceMode::Gdl90Live);
    session.set_crown_turn(0.75);

    // Waiting-for-signal GDL-90 session before packets arrive stays invalid without fabricated motion.
    let waiting = session.render_frame(100)?;
    assert!(!waiting.ownship.gnss_valid);

    let (own, stream) = sample_gdl90_stream();
    session.ingest_gdl90_bytes(&stream, 1_950);

    let snap = session.render_frame(2_000)?;
    assert!(!snap.terrain.positions_enu_m.is_empty());
    assert!(!snap.terrain.runways.is_empty());
    assert!(!snap.airspaces.is_empty());
    assert!(
        snap.traffic
            .iter()
            .any(|t| t.callsign == "UAL842" && t.threat >= TrafficThreat::TrafficAdvisory)
    );
    assert!(!snap.instruments.hwd_3d_strokes_enu.is_empty());
    assert!(!snap.instruments.hwd_compact_mode);
    assert!(!snap.instruments.hud_scene.is_empty());
    assert!(!snap.instruments.pfd_scene.is_empty());
    assert!(!snap.instruments.hsi_scene.is_empty());
    assert!(!snap.instruments.terrain_volume_scene.is_empty());

    for (yaw_deg, expect_compact, ts) in [
        (45.0_f32, true, 2_100),
        (31.0, true, 2_200),
        (10.0, false, 2_300),
    ] {
        session.set_head_pose(HeadPose {
            yaw_rad: yaw_deg.to_radians(),
            pitch_rad: 0.0,
            roll_rad: 0.0,
        });
        let frame = session.render_frame(ts)?;
        assert_eq!(frame.instruments.hwd_compact_mode, expect_compact);
    }

    // Approach inside KEWR Class B triggers InsideControlled alert.
    let kewr_own = Gdl90ParticipantReport {
        latitude_deg: 40.6895,
        longitude_deg: -74.1745,
        pressure_altitude_ft: Some(1_500),
        ..own
    };
    session.ingest_gdl90_bytes(&encode_participant_frame(0x0A, &kewr_own), 9_950);
    let kewr_snap = session.render_frame(10_000)?;
    assert!(kewr_snap.airspace_alert.level >= AirspaceAlertLevel::InsideControlled);

    // Binary wire snapshot & glyph pack round-trip header verification.
    let wire_bytes = encode_frame_snapshot(&kewr_snap);
    let hdr = decode_frame_header(&wire_bytes)?;
    assert_eq!(hdr.source_mode_code, 5);
    assert!(hdr.passthrough_fraction >= MIN_PASSTHROUGH_FRACTION);

    let glyph_bytes = encode_glyph_pack(&verified_glyph_pack());
    assert_eq!(glyph_bytes.get(0..4), Some(b"FDKG".as_slice()));
    Ok(())
}

#[test]
fn explicit_lunar_body_never_assumes_earth_wgs84_or_egm96() -> Result<(), Box<dyn Error>> {
    let moon = PlanetaryReference::moon_iau();
    let mut session = FlightDeckSession::new_on(moon)?;
    let lunar_own = Gdl90ParticipantReport {
        namespace: AddressNamespace::Icao,
        address: 0xAA_0011,
        latitude_deg: 0.674,
        longitude_deg: 23.473,
        pressure_altitude_ft: None,
        track_or_heading_deg: Some(90.0),
        horizontal_speed_kt: Some(45.0),
        vertical_speed_fpm: Some(-120.0),
        airborne: true,
        nic: 9,
        nac_p: 9,
        emitter_category: None,
        callsign: Some("EAGLE".to_owned()),
        traffic_alert: false,
    };
    session.ingest_gdl90_bytes(&encode_participant_frame(0x0A, &lunar_own), 3_950);
    let snap = session.render_frame(4_000)?;

    assert_eq!(snap.planet, moon);
    assert!((snap.planet.render_radius_m - 1_737_400.0).abs() < 1.0);
    assert!(snap.ownship.gnss_valid);
    assert_eq!(snap.ownship.magnetic_variation_deg_east, None);
    assert_eq!(snap.ownship.magnetic_heading_deg, None);
    assert_eq!(snap.ownship.indicated_airspeed_kt, None);
    assert_eq!(snap.ownship.pressure_altitude_ft, None);
    assert!(
        snap.airspaces.is_empty(),
        "FAA NASR must not leak onto Moon"
    );
    assert!(
        snap.traffic.is_empty(),
        "1090ES ADS-B must not leak onto Moon"
    );
    assert!(snap.terrain.runways.is_empty());

    let aircraft = build_aircraft_state(&snap.ownship, 4_000, &moon, false);
    assert_eq!(
        aircraft.altitude.geoid_model,
        indicate_instrument_state::GeoidModelId::UNDECLARED
    );
    assert!(!aircraft.valid.variation);
    assert!(!snap.instruments.hud_scene.is_empty());

    let sky = session.evaluate_sky(1_788_116_400.0, 0.674, 23.473, 1_150.0);
    assert!(!sky.atmosphere);
    assert!(sky.moon_direction_fixed.is_none());
    assert!(session.sky_star_count() > 4_000);
    Ok(())
}

#[test]
fn horizontal_reports_cannot_keep_an_old_msl_height_alive() -> Result<(), Box<dyn Error>> {
    use flightdeck_core::gdl90::{encode_foreflight_id_frame, encode_geo_altitude_frame};

    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.set_source_mode(TelemetrySourceMode::Gdl90Live);
    let (own, _) = sample_gdl90_stream();
    let horizontal = encode_participant_frame(0x0A, &own);
    let height = encode_geo_altitude_frame(335.28);
    session.ingest_gdl90_bytes(&encode_foreflight_id_frame("EFB", "EFB"), 1_000);
    session.ingest_gdl90_bytes(&horizontal, 1_000);
    session.ingest_gdl90_bytes(&height, 1_000);
    let fix = session.render_pad_frame(1_010)?.ownship;
    assert_eq!(fix.navigation_height_m(), Some(1100.0 * 0.3048));
    session.ingest_gdl90_bytes(&horizontal, 6_000);
    let stale = session.render_pad_frame(6_001)?.ownship;
    assert!(stale.gnss_valid);
    assert_eq!(stale.navigation_height_m(), None);
    assert_eq!(stale.camera_height_m(), Some(2400.0 * 0.3048));
    session.ingest_gdl90_bytes(&height, 6_010);
    assert_eq!(
        session
            .render_pad_frame(6_020)?
            .ownship
            .navigation_height_m(),
        Some(1100.0 * 0.3048)
    );
    session.ingest_gdl90_bytes(&height, 11_010);
    let expired = session.render_pad_frame(11_020)?.ownship;
    assert!(expired.navigation_height_m().is_none());
    assert!(expired.camera_height_m().is_none());
    Ok(())
}

#[test]
fn unavailable_pressure_withdraws_the_camera_fallback() -> Result<(), Box<dyn Error>> {
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.set_source_mode(TelemetrySourceMode::Gdl90Live);
    let (mut own, _) = sample_gdl90_stream();
    session.ingest_gdl90_bytes(&encode_participant_frame(0x0A, &own), 1_000);
    let before = session.render_pad_frame(1_001)?.ownship;
    assert_eq!(before.camera_height_m(), Some(2400.0 * 0.3048));
    own.pressure_altitude_ft = None;
    session.ingest_gdl90_bytes(&encode_participant_frame(0x0A, &own), 2_000);
    let after = session.render_pad_frame(2_001)?.ownship;
    assert!(after.gnss_valid);
    assert_eq!(after.camera_height_m(), None);
    Ok(())
}

#[test]
fn gga_reports_msl_validity_and_rmc_only_updates_position() -> Result<(), Box<dyn Error>> {
    use flightdeck_core::connext::encode_data_record;
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.set_source_mode(TelemetrySourceMode::ConnextLive);
    let gga = |value: &str| {
        let body =
            format!("$GPGGA,160000.00,4046.5000,N,07400.0000,W,1,10,0.8,{value},-34.0,M,,\r\n");
        encode_data_record(0x0c, 0, 0x20, 0, body.as_bytes())
    };
    let rmc = encode_data_record(
        0x0c,
        2,
        0x20,
        0,
        b"$GPRMC,160000.00,A,4046.5000,N,07400.0000,W,0.0,0.0,171226,13.0,W,A\r\n",
    );
    for (time, invalid) in [(1_000, ",M"), (2_000, "300.0,F"), (3_000, "NaN,M")] {
        session.ingest_connext_bytes(&gga("335.28,M"), time);
        session.ingest_connext_bytes(&rmc, time + 10);
        let valid = session.render_pad_frame(time + 20)?.ownship;
        assert_eq!(valid.navigation_height_m(), Some(335.28));
        session.ingest_connext_bytes(&gga(invalid), time + 500);
        let lost = session.render_pad_frame(time + 510)?.ownship;
        assert!(lost.gnss_valid);
        assert_eq!(lost.navigation_height_m(), None);
    }
    Ok(())
}
