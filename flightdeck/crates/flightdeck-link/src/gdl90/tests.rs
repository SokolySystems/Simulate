use super::*;
use crate::telemetry::FEET_TO_METRES;

fn ingest(decoder: &mut Gdl90Decoder, own: &mut OwnshipState, bytes: &[u8]) {
    for msg in decoder.ingest(bytes) {
        assert!(apply_gdl90_message(own, &msg, 50).is_none());
    }
}

fn ny_ownship() -> Vec<u8> {
    encode_participant_frame(
        0x0a,
        &Gdl90ParticipantReport {
            namespace: AddressNamespace::Icao,
            address: 1,
            latitude_deg: 40.775,
            longitude_deg: -73.999,
            pressure_altitude_ft: Some(1500),
            track_or_heading_deg: None,
            horizontal_speed_kt: None,
            vertical_speed_fpm: None,
            airborne: true,
            nic: 9,
            nac_p: 9,
            emitter_category: None,
            callsign: None,
            traffic_alert: false,
        },
    )
}

#[test]
fn standard_geometric_height_and_declared_msl_share_a_chart_datum() {
    let mut decoder = Gdl90Decoder::new();
    let mut own = OwnshipState::default();
    ingest(&mut decoder, &mut own, &ny_ownship());
    assert!(own.navigation_height_m().is_none());
    assert_eq!(own.camera_height_m(), Some(1500. * FEET_TO_METRES));
    let height = 1100. * FEET_TO_METRES;
    let geo = encode_geo_altitude_frame(height);
    ingest(&mut decoder, &mut own, &geo);
    let n = crate::planet::egm96_undulation_m(
        own.latitude_deg.unwrap().to_radians(),
        own.longitude_deg.unwrap().to_radians(),
    );
    assert!(n.abs() > 20.);
    assert!((own.navigation_height_m().unwrap() - (height - n)).abs() < 1e-6);
    ingest(
        &mut decoder,
        &mut own,
        &encode_foreflight_id_frame("MSL", "MSL test"),
    );
    ingest(&mut decoder, &mut own, &geo);
    assert_eq!(own.navigation_height_m(), Some(height));
    assert_eq!(own.camera_height_m(), Some(height));
    assert_eq!(own.best_altitude_m(), Some(1500. * FEET_TO_METRES));
    let mut caps = [0_u8; 39];
    caps[..3].copy_from_slice(&[0x65, 0, 1]);
    caps[35] = 1;
    caps[38] = 2;
    ingest(&mut decoder, &mut own, &encode_gdl90_frame(&caps));
    ingest(&mut decoder, &mut own, &geo);
    assert!((own.navigation_height_m().unwrap() - (height - n)).abs() < 1e-6);
}

#[test]
fn vertical_warning_or_missing_position_cannot_produce_msl() {
    let mut decoder = Gdl90Decoder::new();
    let mut own = OwnshipState::default();
    let geo = encode_geo_altitude_frame(300.);
    ingest(&mut decoder, &mut own, &geo);
    assert_eq!(own.gnss_altitude_m, None);
    ingest(&mut decoder, &mut own, &ny_ownship());
    ingest(&mut decoder, &mut own, &geo);
    assert!(own.navigation_height_m().is_some());
    ingest(
        &mut decoder,
        &mut own,
        &encode_gdl90_frame(&[0x0B, 0, 80, 0x80, 0]),
    );
    assert!(own.navigation_height_m().is_none());
    assert_eq!(own.camera_height_m(), Some(1500. * FEET_TO_METRES));
}
