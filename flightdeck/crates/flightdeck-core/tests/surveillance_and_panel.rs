//! End-to-end tests for multi-source `world-surveillance` aggregation (`Internet ADS-B` +
//! `Hardware GDL-90` + `Garmin Connext Panel`), panel/tail ownship ADS-B omission, CXP MD5
//! challenge-response authentication, and bidirectional `FPN/RP` / `FPN/RI` flight-plan sync.

use std::error::Error;

use flightdeck_core::connext::auth::{
    ConnextAuthConfig, ConnextHandshakePhase, DEVICE_COUNTER_BODY, GREETING_BODY, md5,
};
use flightdeck_core::connext::nmea::decode_traffic_payload;
use flightdeck_core::connext::{
    ConnextEvent, ConnextIngestor, decode_hex, encode_control_record, encode_data_record,
};
use flightdeck_core::gdl90::{Gdl90ParticipantReport, encode_participant_frame};
use flightdeck_core::traffic::ownship_icao::{parse_icao24_hex, us_n_number_to_icao24};
use flightdeck_core::{
    FlightDeckSession, PlanetaryReference, SOURCE_MASK_GDL90, SOURCE_MASK_INTERNET,
    SOURCE_MASK_PANEL, TelemetrySourceMode,
};
use world::surveillance::{AddressNamespace, EmitterCategory};

/// Verified 48-byte CXP digest seed from `PanelConnect` capture `1785131744`.
const TEST_IDENTITY48: [u8; 48] = [
    0x21, 0x53, 0x7c, 0x8b, 0x28, 0xb8, 0xdc, 0x1c, 0x43, 0xd5, 0x4d, 0xbb, 0x7c, 0xa5, 0x98, 0xd5,
    0x75, 0xc4, 0x88, 0x02, 0xe6, 0xab, 0xba, 0xd5, 0x59, 0x89, 0xf3, 0xeb, 0x5a, 0x51, 0x48, 0x57,
    0x13, 0x5c, 0xc9, 0x8e, 0x01, 0x1d, 0x35, 0x5b, 0xb2, 0xf2, 0xd0, 0x3e, 0xdf, 0xa3, 0x38, 0x1d,
];

#[test]
fn faa_n_number_and_cxp_md5_match_captured_aircraft_hardware_vectors() -> Result<(), Box<dyn Error>>
{
    assert_eq!(us_n_number_to_icao24("N9758H"), Some(0xAD_99B0));
    assert_eq!(us_n_number_to_icao24("N19880"), Some(0xA1_896C));
    assert_eq!(us_n_number_to_icao24("N1"), Some(0xA0_0001));
    assert_eq!(us_n_number_to_icao24("N99999"), Some(0xAD_F7C7));
    assert_eq!(parse_icao24_hex("0xAD99B0"), Some(0xAD_99B0));

    let challenge = decode_hex("0f721cabc49112e5f85c70754b2f6b15")?;
    let expected_resp = decode_hex("e95f320672d998629fa78c416884692e")?;
    let rand16 = decode_hex("5ab0f5b551e2279db989443bfc21523c")?;
    let expected_accept = decode_hex("8505ccc84e216f0928eecec4e6cc12a9")?;

    let cfg = ConnextAuthConfig {
        key_slot: 9,
        digest_seed: TEST_IDENTITY48,
        authorization_blob: b"GRM_SALT_TEST".to_vec(),
    };
    let chal_arr = <[u8; 16]>::try_from(challenge.as_slice())?;
    let rand_arr = <[u8; 16]>::try_from(rand16.as_slice())?;
    assert_eq!(cfg.digest(&chal_arr).as_slice(), expected_resp.as_slice());
    assert_eq!(cfg.digest(&rand_arr).as_slice(), expected_accept.as_slice());
    assert_eq!(
        md5(b"abc"),
        <[u8; 16]>::try_from(decode_hex("900150983cd24fb0d6963f7d28e17f72")?.as_slice())?
    );
    Ok(())
}

#[test]
fn garmin_cxp_handshake_auth_lifecycle_and_fpl() -> Result<(), Box<dyn Error>> {
    let mut ingestor = ConnextIngestor::new();
    let cfg = ConnextAuthConfig {
        key_slot: 9,
        digest_seed: TEST_IDENTITY48,
        authorization_blob: vec![0x47; 588],
    };
    ingestor.set_auth_config(Some(cfg.clone()));

    let b1 = ingestor.ingest(&encode_control_record(GREETING_BODY), 100);
    assert_eq!(ingestor.phase(), ConnextHandshakePhase::AwaitHandshake);
    assert_eq!(b1.writes.len(), 1);
    assert!(ingestor.tick(150).writes.is_empty());

    let b2 = ingestor.ingest(&encode_control_record(DEVICE_COUNTER_BODY), 200);
    assert_eq!(ingestor.phase(), ConnextHandshakePhase::AwaitAuthorization);
    assert_eq!(b2.writes.len(), 1);
    assert!(ingestor.tick(250).writes.is_empty());

    let b3 = ingestor.ingest(
        &encode_data_record(0x0c, 0x02, 0x00, 0x0000, &[0x11_u8; 16]),
        1_500,
    );
    assert_eq!(ingestor.phase(), ConnextHandshakePhase::AwaitAcceptance);
    assert!(ingestor.tick(1_550).writes.is_empty());
    let resp_pkt = b3.writes.first().ok_or("missing challenge response")?;
    let nonce_arr = <[u8; 16]>::try_from(resp_pkt.get(28..44).ok_or("missing nonce")?)?;

    let accept = cfg.digest(&nonce_arr);
    let mut post_accept = encode_data_record(0x0c, 0x04, 0x00, 0x0000, &accept);
    post_accept.extend_from_slice(&encode_data_record(0x0c, 0x00, 0x00, 0x0000, &[0u8; 220]));
    let b4 = ingestor.ingest(&post_accept, 1_750);
    assert!(ingestor.authenticated());
    assert_eq!(ingestor.phase(), ConnextHandshakePhase::Authenticated);
    assert!(!b4.writes.is_empty());
    assert!(
        ingestor
            .ingest(
                &encode_data_record(0x0c, 0x00, 0x00, 0x0000, &[0u8; 220]),
                1_800
            )
            .writes
            .is_empty()
    );
    assert!(ingestor.tick(6_000).writes.is_empty());
    assert_eq!(ingestor.tick(6_750).writes.first().map(Vec::len), Some(26));

    let dev_body = b"\xf0\x0a3.22\x005GH002756\x00GPS 175\x00006-B2800-19\x00\x00";
    let b5 = ingestor.ingest(
        &encode_data_record(0x0c, 0x00, 0x10, 0x0000, dev_body),
        2_000,
    );
    assert_eq!(b5.writes.len(), 2);
    assert!(ingestor.registration_sent());
    let fpl_adv = encode_data_record(0x0c, 0x00, 0x50, 0x1000, b"\x2f\x00\x04\x00\xc0\x0d\x03");
    assert_eq!(ingestor.ingest(&fpl_adv, 2_050).writes.len(), 1);
    assert!(ingestor.ingest(&fpl_adv, 2_100).writes.is_empty());
    assert_eq!(
        ingestor.device_fields().get(2).map(String::as_str),
        Some("GPS 175")
    );
    Ok(())
}

#[test]
fn garmin_bidirectional_fpl_get_and_send_roundtrip() -> Result<(), Box<dyn Error>> {
    let mut ingestor = ConnextIngestor::new();
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.configure_connext_auth(9, &TEST_IDENTITY48, &[0x47; 588]);
    assert_eq!(
        session.request_panel_flight_plan().first().map(Vec::len),
        Some(26)
    );

    let fpl_json = r#"[{"ident":"KEWR","lat":40.6925,"lon":-74.1687},{"ident":"SBJ","lat":40.583333,"lon":-74.741667},{"ident":"N51","lat":40.582787,"lon":-74.736707}]"#;
    let tx_writes = session.write_panel_flight_plan_json(fpl_json)?;
    let tx_body = tx_writes
        .first()
        .and_then(|p| p.get(8..))
        .ok_or("missing FPN/RI body")?;
    assert!(tx_body.starts_with(b"FPN/RI:F:KEWR,N40416W074101:F:SBJ,N40350W074445:F:N51,"));

    let mut adopted_body = b"FPN/RP".to_vec();
    adopted_body.extend_from_slice(tx_body.get(6..).unwrap_or(&[]));
    let mut rx_stream = encode_data_record(0x0c, 0x02, 0x50, 0x1000, &adopted_body);
    rx_stream.extend_from_slice(&encode_data_record(
        0x0c,
        0x10,
        0x50,
        0x1000,
        b"FPN/RP:ON:KEWR,N40416W074101:OF:SBJ,N40350W074445",
    ));
    let b6 = ingestor.ingest(&rx_stream, 3_000);
    assert!(
        b6.events
            .iter()
            .any(|e| matches!(e, ConnextEvent::Route(w) if w.len() == 3))
    );

    session.ingest_connext_bytes(&rx_stream, 3_000);
    let status_json = session.surveillance_and_panel_status_json();
    assert!(status_json.contains("\"panel_route_rx_count\":1"));
    assert!(status_json.contains("\"ident\":\"KEWR\""));
    assert!(status_json.contains("\"to\":\"SBJ\""));
    Ok(())
}

fn build_panel_ownship_and_ual_bytes() -> Vec<u8> {
    let gga = b"$GPGGA,120000.00,4041.5500,N,07410.1200,W,2,12,0.8,950.0,M,-34.0,M,,*00\r\n";
    let mut body = vec![0u8];
    let mut own_slot = [0u8; 31];
    if let Some(id_dst) = own_slot.get_mut(0..3) {
        id_dst.copy_from_slice(&[0xb0, 0x99, 0xad]);
    }
    if let Some(lat_dst) = own_slot.get_mut(4..7) {
        lat_dst.copy_from_slice(&[0x00, 0x00, 0xb7]);
    }
    if let Some(cs_dst) = own_slot.get_mut(17..25) {
        cs_dst.copy_from_slice(b"N9758H  ");
    }
    body.extend_from_slice(&own_slot);

    let mut ual_slot = [0u8; 31];
    if let Some(id_dst) = ual_slot.get_mut(0..4) {
        id_dst.copy_from_slice(&[0x00, 0x45, 0x23, 0xa1]);
    }
    let lat_raw = ((40.72 / 180.0) * 8_388_608.0) as i32;
    let lon_raw = ((-74.12 / 180.0) * 8_388_608.0) as i32;
    if let (Some(ld), Some(ls)) = (ual_slot.get_mut(4..7), lat_raw.to_le_bytes().get(0..3)) {
        ld.copy_from_slice(ls);
    }
    if let (Some(ld), Some(ls)) = (ual_slot.get_mut(7..10), lon_raw.to_le_bytes().get(0..3)) {
        ld.copy_from_slice(ls);
    }
    let alt_code: u16 = ((3_000 + 1_000) / 25) as u16;
    if let Some(a0) = ual_slot.get_mut(10) {
        *a0 = (alt_code & 0xff) as u8;
    }
    if let Some(a1) = ual_slot.get_mut(11) {
        *a1 = 0xd0 | (((alt_code >> 8) & 0x0f) as u8);
    }
    if let Some(v_dst) = ual_slot.get_mut(13..18) {
        v_dst.copy_from_slice(&[0xd2, 0x00, 0x00, 0x30, 0x03]);
    }
    if let Some(cs_dst) = ual_slot.get_mut(18..26) {
        cs_dst.copy_from_slice(b"UAL1439 ");
    }
    body.extend_from_slice(&ual_slot);

    let mut out = encode_data_record(0x0c, 0x00, 0x20, 0x0000, gga);
    out.extend_from_slice(&encode_data_record(0x04, 0x02, 0x30, 0x0000, &body));
    out
}

#[test]
fn multi_source_internet_gdl90_and_panel_traffic_fuse_and_omit_panel_ownship()
-> Result<(), Box<dyn Error>> {
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.set_source_mode(TelemetrySourceMode::ConnextLive);
    session.ingest_connext_bytes(&build_panel_ownship_and_ual_bytes(), 1_000);

    let gdl_target = Gdl90ParticipantReport {
        namespace: AddressNamespace::Icao,
        address: 0xA8_FCAA,
        latitude_deg: 40.6650,
        longitude_deg: -74.2100,
        pressure_altitude_ft: Some(2_800),
        track_or_heading_deg: Some(45.0),
        horizontal_speed_kt: Some(180.0),
        vertical_speed_fpm: Some(300.0),
        airborne: true,
        nic: 9,
        nac_p: 9,
        emitter_category: Some(EmitterCategory::LargeAircraft),
        callsign: Some("JBU1990".to_owned()),
        traffic_alert: false,
    };
    session.ingest_gdl90_bytes(&encode_participant_frame(0x14, &gdl_target), 1_050);

    let internet_json = br#"{"ac":[
        {"hex":"a4b5c6","flight":"DAL402  ","lat":40.7812,"lon":-74.0510,"alt_baro":4500,"gs":220.5,"track":215.0,"baro_rate":-450,"category":"A3","type":"adsb_icao","nic":8,"nac_p":9,"seen_pos":0.4},
        {"hex":"ad99b0","flight":"N9758H  ","lat":40.6926,"lon":-74.1686,"alt_baro":3100,"gs":120.0,"track":40.0,"category":"A1","type":"adsb_icao","nic":9,"nac_p":10,"seen_pos":0.2}
    ]}"#;
    assert_eq!(session.ingest_internet_adsb_json(internet_json, 1_100), 2);

    let snap = session.render_frame(1_200)?;
    let shown_cs: Vec<&str> = snap.traffic.iter().map(|t| t.callsign.as_str()).collect();
    assert!(shown_cs.contains(&"UAL1439"));
    assert!(shown_cs.contains(&"JBU1990"));
    assert!(shown_cs.contains(&"DAL402"));
    assert!(!shown_cs.contains(&"N9758H"));

    let status = session.surveillance_and_panel_status_json();
    assert!(status.contains("\"ownship_icao_hex\":\"AD99B0\""));
    assert!(status.contains("\"ownship_callsign\":\"N9758H\""));
    assert!(status.contains("\"ownship_source\":\"Garmin Panel\""));
    assert!(status.contains("\"omitted_ownship_tracks\":1"));

    session.set_ownship_adsb_filter(false, None);
    let snap_all = session.render_frame(1_250)?;
    let own_target = snap_all
        .traffic
        .iter()
        .find(|t| t.address_hex == "AD99B0")
        .ok_or("expected AD99B0 when omit_ownship_adsb == false")?;
    assert!(own_target.ownship_shadow);
    Ok(())
}

#[test]
fn real_fs210_svc_0x30_capture_decodes_true_icao24_velocity_and_emitter_category()
-> Result<(), Box<dyn Error>> {
    let mut body = vec![0x00_u8];
    let own_bytes = decode_hex("b099ad1adb1cb7daca2e000000008000004e39373538482020000e00ffff1e")?;
    let n962pj_bytes =
        decode_hex("00e264ad28f11c7815cb77d00087000027014e393632504a0000008101ffff")?;
    let baw9159_bytes =
        decode_hex("00f907404dbf1cc1a2cb40d600f8010032054241573931353900009f1fffff")?;
    body.extend_from_slice(&own_bytes);
    body.extend_from_slice(&n962pj_bytes);
    body.extend_from_slice(&baw9159_bytes);

    let (own, targets) = decode_traffic_payload(0x02, &body);
    let own = own.ok_or("missing ownship")?;
    assert_eq!(own.mode_s_code, 0xAD_99B0);
    assert_eq!(own.callsign.as_deref(), Some("N9758H"));
    assert_eq!(targets.len(), 2);

    let ga = targets.first().ok_or("missing N962PJ")?;
    assert_eq!(ga.namespace, AddressNamespace::Icao);
    assert_eq!(ga.address, 0xAD_64E2);
    assert_eq!(Some(ga.address), us_n_number_to_icao24("N962PJ"));
    assert_eq!(ga.callsign.as_deref(), Some("N962PJ"));
    assert_eq!(ga.ground_speed_kt, Some(135.0));
    assert_eq!(ga.emitter_category, Some(EmitterCategory::LightAircraft));

    let heavy = targets.get(1).ok_or("missing BAW9159")?;
    assert_eq!(heavy.address, 0x40_07F9);
    assert_eq!(heavy.callsign.as_deref(), Some("BAW9159"));
    assert_eq!(heavy.pressure_altitude_ft, Some(39_000));
    assert_eq!(heavy.ground_speed_kt, Some(504.0));
    assert_eq!(heavy.vertical_speed_fpm, Some(0));
    assert_eq!(heavy.emitter_category, Some(EmitterCategory::HeavyAircraft));
    Ok(())
}

fn seed_dedup_gdl90_reports(session: &mut FlightDeckSession) {
    let ual_gdl = Gdl90ParticipantReport {
        namespace: AddressNamespace::Icao,
        address: 0xA1_2345,
        latitude_deg: 40.7201,
        longitude_deg: -74.1199,
        pressure_altitude_ft: Some(3_000),
        track_or_heading_deg: Some(67.5),
        horizontal_speed_kt: Some(210.0),
        vertical_speed_fpm: Some(0.0),
        airborne: true,
        nic: 9,
        nac_p: 10,
        emitter_category: Some(EmitterCategory::LargeAircraft),
        callsign: Some("UAL1439".to_owned()),
        traffic_alert: false,
    };
    let jbu_icao = Gdl90ParticipantReport {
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
        callsign: None,
        traffic_alert: false,
    };
    let jbu_tisb_ghost = Gdl90ParticipantReport {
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
    let dal_parallel = Gdl90ParticipantReport {
        namespace: AddressNamespace::Icao,
        address: 0xA4_4444,
        latitude_deg: 40.6674,
        longitude_deg: -74.2078,
        pressure_altitude_ft: Some(2_850),
        track_or_heading_deg: Some(45.0),
        horizontal_speed_kt: Some(182.0),
        vertical_speed_fpm: Some(0.0),
        airborne: true,
        nic: 9,
        nac_p: 9,
        emitter_category: Some(EmitterCategory::LargeAircraft),
        callsign: Some("DAL888".to_owned()),
        traffic_alert: false,
    };
    session.ingest_gdl90_bytes(&encode_participant_frame(0x14, &ual_gdl), 2_020);
    session.ingest_gdl90_bytes(&encode_participant_frame(0x14, &jbu_icao), 2_030);
    session.ingest_gdl90_bytes(&encode_participant_frame(0x14, &jbu_tisb_ghost), 2_035);
    session.ingest_gdl90_bytes(&encode_participant_frame(0x14, &dal_parallel), 2_040);
}

#[test]
fn multi_source_dedup_suppresses_tisb_and_mlat_ghosts_while_preserving_parallel_aircraft()
-> Result<(), Box<dyn Error>> {
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    session.set_source_mode(TelemetrySourceMode::ConnextLive);
    session.ingest_connext_bytes(&build_panel_ownship_and_ual_bytes(), 2_000);
    seed_dedup_gdl90_reports(&mut session);

    // Delayed Internet ADS-B (`seen_pos = 2.6 s` lagging behind live UAL1439) + `~29a104` MLAT ghost for `JBU1990`.
    let internet_json = br#"{"ac":[
        {"hex":"a12345","flight":"UAL1439 ","lat":40.7180,"lon":-74.1232,"alt_baro":3000,"gs":210.0,"track":67.5,"type":"adsb_icao","nic":8,"nac_p":9,"seen_pos":2.6},
        {"hex":"~29a104","flight":"JBU1990 ","lat":40.6645,"lon":-74.2108,"alt_baro":2775,"gs":179.0,"track":44.0,"type":"mlat","seen_pos":0.4}
    ]}"#;
    assert_eq!(session.ingest_internet_adsb_json(internet_json, 2_060), 2);

    let snap = session.render_frame(2_100)?;
    assert_eq!(snap.traffic.len(), 3);

    let ual = snap
        .traffic
        .iter()
        .find(|t| t.address_hex == "A12345")
        .ok_or("missing UAL1439")?;
    assert_eq!(
        ual.source_mask,
        SOURCE_MASK_PANEL | SOURCE_MASK_GDL90 | SOURCE_MASK_INTERNET
    );
    // Live GDL-90 position (~40.7201) wins over 2.6 s stale Internet ADS-B (~40.7180): zero rubber-banding!
    assert!((ual.latitude_deg - 40.7201).abs() < 0.0005);

    let jbu = snap
        .traffic
        .iter()
        .find(|t| t.address_hex == "A8FCAA")
        .ok_or("missing JBU1990")?;
    assert_eq!(jbu.callsign, "JBU1990");
    assert_eq!(jbu.source_mask, SOURCE_MASK_GDL90 | SOURCE_MASK_INTERNET);

    assert!(
        snap.traffic
            .iter()
            .any(|t| t.address_hex == "A44444" && t.callsign == "DAL888")
    );

    let status = session.surveillance_and_panel_status_json();
    assert!(status.contains("\"deduped_ghost_tracks\":2"));
    assert!(status.contains("\"multi_source_tracks\":2"));
    Ok(())
}
