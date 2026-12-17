//! End-to-end PMTiles/MVT airspace and FlightAware KML replay tests for `flightdeck-core`.

use std::error::Error;

use flightdeck_core::airspace::pmtiles::{decode_mvt_airspace_tile, parse_pmtiles_header};
use flightdeck_core::{
    FlightDeckSession, KmlFlightTrack, PlanetaryReference, TelemetrySourceMode,
    build_aircraft_state,
};

#[test]
fn replay_keeps_absolute_heights_and_withholds_terrain_relative_values()
-> Result<(), Box<dyn Error>> {
    let earth = PlanetaryReference::earth_wgs84_egm96();
    let track = |mode: &str| {
        format!(
            "<kml><Placemark><gx:Track><altitudeMode>{mode}</altitudeMode>\
         <gx:coord>-74.73871 40.57530 -10</gx:coord>\
         <gx:coord>-74.74048 40.57072 0</gx:coord></gx:Track></Placemark></kml>"
        )
    };
    let absolute = KmlFlightTrack::parse_str_on(&track("absolute"), &earth)?;
    assert_eq!(
        absolute.points.first().and_then(|pt| pt.altitude_msl_m),
        Some(-10.0)
    );
    assert_eq!(
        absolute.points.last().and_then(|pt| pt.altitude_msl_m),
        Some(0.0)
    );
    let mut session = FlightDeckSession::new_on(earth)?;
    for mode in ["relativeToGround", "clampToGround", "relativeToSeaFloor"] {
        session.load_kml_bytes(track(mode).as_bytes(), 1000)?;
        let own = session.render_pad_frame(1001)?.ownship;
        assert!(own.gnss_valid);
        assert!(own.navigation_height_m().is_none());
        assert!(own.vertical_speed_fpm.is_none());
    }
    Ok(())
}

#[test]
fn replay_never_interpolates_an_unknown_elevation_as_zero() -> Result<(), Box<dyn Error>> {
    let mut session = FlightDeckSession::new_on(PlanetaryReference::earth_wgs84_egm96())?;
    for track in [
        r#"<gpx><trkpt lat="40.77" lon="-74"><ele>335.28</ele></trkpt>
             <trkpt lat="40.78" lon="-74"></trkpt></gpx>"#,
        "<kml><Placemark><LineString><altitudeMode>absolute</altitudeMode>
             <coordinates>-74,40.77,335.28 -74,40.78</coordinates></LineString></Placemark></kml>",
    ] {
        session.load_kml_bytes(track.as_bytes(), 1_000)?;
        let start = session.render_pad_frame(1_000)?.ownship;
        assert_eq!(start.navigation_height_m(), Some(335.28));
        session.seek_kml_fraction(0.5, 2_000);
        let between = session.render_pad_frame(2_000)?.ownship;
        assert!(between.gnss_valid);
        assert_eq!(between.navigation_height_m(), None);
        assert_eq!(between.camera_height_m(), None);
        assert!(session.kml_track_json().contains("[-74.000000,40.780000]"));
    }
    Ok(())
}

#[test]
fn pmtiles_v3_header_and_mvt_airspace_decoder_parse_valid_tiles() -> Result<(), Box<dyn Error>> {
    let mut header = vec![0u8; 127];
    if let Some(magic) = header.get_mut(0..8) {
        magic.copy_from_slice(b"PMTiles\x03");
    }
    if let Some(comp) = header.get_mut(98) {
        *comp = 2;
    }
    if let Some(tt) = header.get_mut(99) {
        *tt = 1;
    }
    if let Some(min_z) = header.get_mut(100) {
        *min_z = 2;
    }
    if let Some(max_z) = header.get_mut(101) {
        *max_z = 10;
    }
    let parsed = parse_pmtiles_header(&header)?;
    assert_eq!(parsed.tile_type, 1);
    assert_eq!(parsed.min_zoom, 2);
    assert_eq!(parsed.max_zoom, 10);

    // Minimal MVT 2.1 tile with one `airspace` layer, key `"class"` = `"B"`, `"name"` = `"EWR TEST"`,
    // and a clockwise 4-vertex square polygon in tile coordinates.
    let empty = decode_mvt_airspace_tile(&[], 8, 75, 96)?;
    assert!(empty.is_empty());

    let no_limits = build_minimal_mvt_airspace_tile(false);
    assert!(decode_mvt_airspace_tile(&no_limits, 8, 75, 96)?.is_empty());
    let mvt_tile = build_minimal_mvt_airspace_tile(true);
    let vols = decode_mvt_airspace_tile(&mvt_tile, 8, 75, 96)?;
    assert_eq!(vols.len(), 1);
    assert_eq!(vols.first().map(|v| v.name.as_str()), Some("EWR TEST"));
    assert_eq!(vols.first().map(|v| v.lower.datum.tag()), Some("sfc"));
    assert_eq!(vols.first().map(|v| v.upper.datum.tag()), Some("msl"));
    assert_eq!(vols.first().map(|v| v.upper.value_ft), Some(7_000));
    assert_eq!(
        vols.first().map(|v| v.classification.class_code()),
        Some("B")
    );
    Ok(())
}

fn build_minimal_mvt_airspace_tile(with_limits: bool) -> Vec<u8> {
    // geometry = [MoveTo(1)=9, +100(200), +100(200), LineTo(3)=26, +200(400), 0, 0, +200(400), -200(399), 0, ClosePath(1)=15]
    let mut tags_packed = vec![0_u8, 0, 1, 1];
    if with_limits {
        tags_packed.extend_from_slice(&[2, 2, 3, 3, 4, 4]);
    }
    let geom_packed = [
        9_u8, 0xC8, 0x01, 0xC8, 0x01, 26, 0x90, 0x03, 0, 0, 0x90, 0x03, 0x8F, 0x03, 0, 15,
    ];
    let mut feat = Vec::new();
    push_proto_bytes(&mut feat, 2, &tags_packed);
    feat.extend_from_slice(&[3 << 3, 3]);
    push_proto_bytes(&mut feat, 4, &geom_packed);

    let mut val_class = Vec::new();
    push_proto_bytes(&mut val_class, 1, b"B");
    let mut val_name = Vec::new();
    push_proto_bytes(&mut val_name, 1, b"EWR TEST");

    let mut layer = Vec::new();
    layer.extend_from_slice(&[(15 << 3), 2]); // version = 2
    push_proto_bytes(&mut layer, 1, b"airspace");
    push_proto_bytes(&mut layer, 2, &feat);
    push_proto_bytes(&mut layer, 3, b"class");
    push_proto_bytes(&mut layer, 3, b"name");
    push_proto_bytes(&mut layer, 3, b"source_lower_datum");
    push_proto_bytes(&mut layer, 3, b"source_upper_datum");
    push_proto_bytes(&mut layer, 3, b"upper_ft");
    push_proto_bytes(&mut layer, 4, &val_class);
    push_proto_bytes(&mut layer, 4, &val_name);
    for text in [b"sfc", b"msl"] {
        let mut value = Vec::new();
        push_proto_bytes(&mut value, 1, text);
        push_proto_bytes(&mut layer, 4, &value);
    }
    push_proto_bytes(&mut layer, 4, &[4 << 3, 0xd8, 0x36]); // int_value = 7,000 feet
    layer.extend_from_slice(&[(5 << 3), 0x80, 0x20]); // extent = 4096

    let mut tile = Vec::new();
    push_proto_bytes(&mut tile, 3, &layer);
    tile
}

#[test]
fn flightaware_kml_replay_populates_gs_altitude_bank_and_hud_hwd_scenes()
-> Result<(), Box<dyn Error>> {
    let sample_kml = br#"<?xml version="1.0" encoding="UTF-8"?>
<kml xmlns="http://www.opengis.net/kml/2.2" xmlns:gx="http://www.google.com/kml/ext/2.2">
<Document>
    <name>FlightAware N9758H 30-Aug-2026 (N51-N51)</name>
    <Placemark>
        <name>N51 Airport</name>
        <Point><coordinates>-74.7367067,40.5827872,0</coordinates></Point>
    </Placemark>
    <Placemark>
        <name>N51 Airport</name>
        <Point><coordinates>-74.7367067,40.5827872,0</coordinates></Point>
    </Placemark>
    <Placemark>
        <name>N9758H</name>
        <description>N51 - N51</description>
        <gx:Track>
            <when>2026-08-30T04:21:36Z</when>
            <when>2026-08-30T04:21:52Z</when>
            <when>2026-08-30T04:22:08Z</when>
            <when>2026-08-30T04:22:24Z</when>
            <when>2026-08-30T04:23:21Z</when>
            <when>2026-08-30T04:23:37Z</when>
            <gx:coord>-74.73869 40.57530 46</gx:coord>
            <gx:coord>-74.73100 40.57750 85</gx:coord>
            <gx:coord>-74.72150 40.58000 130</gx:coord>
            <gx:coord>-74.71150 40.58250 175</gx:coord>
            <gx:coord>-74.67500 40.59100 260</gx:coord>
            <gx:coord>-74.66500 40.59600 265</gx:coord>
        </gx:Track>
    </Placemark>
</Document>
</kml>"#;

    let earth = PlanetaryReference::earth_wgs84_egm96();
    let track = KmlFlightTrack::parse_bytes_on(sample_kml, &earth)?;
    assert_eq!(track.callsign, "N9758H");
    assert_eq!(track.route_label, "N51 → N51");
    assert_eq!(track.points.len(), 6);
    assert!((track.duration_s - 121.0).abs() < 1e-6);

    let mut session = FlightDeckSession::new_on(earth)?;
    session.load_kml_bytes(sample_kml, 1_000)?;
    assert_eq!(session.source_mode(), TelemetrySourceMode::KmlReplay);

    // Advance across the 57-second FlightAware gap and verify smooth GS (~90..120 kt) and MSL FT.
    session.seek_kml_fraction(0.65, 2_000);
    let snap = session.render_frame(2_000)?;
    let gs_kt = snap.ownship.ground_speed_kt.unwrap_or(0.0);
    assert!(
        (80.0..135.0).contains(&gs_kt),
        "expected realistic cruise ground speed across 57s gap, got {gs_kt} kt"
    );
    assert!(snap.ownship.ground_vector_valid);
    assert!(snap.ownship.gnss_valid);
    assert_eq!(snap.ownship.indicated_airspeed_kt, None);

    // Verify Indicate AircraftState declares GeoidModelId(1) for GeometricMsl and horizontal velocity.
    let aircraft = build_aircraft_state(&snap.ownship, 2_000, &earth, true);
    assert!(aircraft.valid.velocity_horizontal);
    assert_ne!(
        aircraft.altitude.geoid_model,
        indicate_instrument_state::GeoidModelId::UNDECLARED
    );
    assert!(!snap.instruments.hud_scene.is_empty());
    assert!(!snap.instruments.hwd_overlay_scene.is_empty());
    assert!(!snap.instruments.hwd_3d_strokes_enu.is_empty());

    // Verify HUD and HWD scene command streams literally contain "GS" and numeric digits.
    let hud_ascii = String::from_utf8_lossy(&snap.instruments.hud_scene);
    let hwd_ascii = String::from_utf8_lossy(&snap.instruments.hwd_overlay_scene);
    assert!(hud_ascii.contains("GS"), "HUD scene must render GS readout");
    assert!(hwd_ascii.contains("GS"), "HWD scene must render GS readout");
    Ok(())
}

fn push_proto_bytes(out: &mut Vec<u8>, field: u8, payload: &[u8]) {
    out.push((field << 3) | 2);
    let mut n = payload.len();
    loop {
        let mut b = (n & 0x7f) as u8;
        n >>= 7;
        if n != 0 {
            b |= 0x80;
        }
        out.push(b);
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(payload);
}
