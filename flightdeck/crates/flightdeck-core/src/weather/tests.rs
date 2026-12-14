use super::{FlightStage, WeatherAggregator, WeatherRenderParams};
use flightdeck_link::fisb::FisBUplinkDecoder;
use flightdeck_link::fisb::dlac::encode_dlac_text;
use flightdeck_link::gdl90::{Gdl90Decoder, Gdl90Message, encode_uat_uplink_frame};
use flightdeck_map::NavdataStore;
use serde_json::Value;

fn build_unsegmented_apdu(product_id: u16, hour: u8, min: u8, payload: &[u8]) -> Vec<u8> {
    let mut apdu = Vec::with_capacity(4 + payload.len());
    apdu.push(((product_id >> 6) & 0x1f) as u8);
    apdu.push((((product_id & 0x3f) << 2) & 0xfc) as u8);
    apdu.push(((u32::from(hour) << 2) | (u32::from(min) >> 4)) as u8);
    apdu.push(((u32::from(min) & 0x0f) << 4) as u8);
    apdu.extend_from_slice(payload);
    apdu
}

fn build_uplink_432(apdu: &[u8]) -> Vec<u8> {
    let mut uplink = vec![0_u8; 432];
    uplink[6] = 0x20;
    let len = apdu.len();
    uplink[8] = (len >> 1) as u8;
    uplink[9] = ((len & 1) << 7) as u8;
    uplink[10..10 + len].copy_from_slice(apdu);
    uplink
}

#[test]
fn airmass_merges_leidos_awc_and_fisb_with_priority_and_freshness() {
    let mut agg = WeatherAggregator::new();
    let nav = NavdataStore::default();
    let t0 = 1_797_200_000_000_i64;

    // 1. Preflight Leidos reports KJFK as VFR.
    let leidos_json = r#"{"metars":[{"station":"KJFK","flightCategory":"VFR","rawText":"KJFK 10SM SKC","obsMs":1797199000000}],"advisories":[]}"#;
    assert_eq!(agg.ingest_leidos_weather_json(leidos_json, t0, 100), 1);

    // 2. Live Internet AWC reports KJFK as MVFR (higher priority rank 0 > rank 1).
    let awc_json = r#"[{"icaoId":"KJFK","rawOb":"KJFK 18010KT 4SM BKN020","fltCat":"MVFR","obsTime":1797200000,"lat":40.64,"lon":-73.78}]"#;
    assert_eq!(agg.ingest_internet_awc_json(awc_json, t0 + 1_000, 200), 1);

    let geo1: Value =
        serde_json::from_str(&agg.stations_geojson(&nav, WeatherRenderParams::default())).unwrap();
    let f1 = &geo1["features"].as_array().unwrap()[0]["properties"];
    assert_eq!(f1["flight_cat"], "MVFR");
    assert_eq!(f1["source_id"], "internet_awc");

    // 3. Newer FIS-B GDL-90 0x07 METAR arrives in flight showing IFR (rank 0, newer source time).
    let dlac = encode_dlac_text("METAR KJFK 141915Z 31015KT 1SM OVC006\x1e");
    let apdu = build_unsegmented_apdu(413, 19, 15, &dlac);
    let framed = encode_uat_uplink_frame(&build_uplink_432(&apdu));
    let mut gdl = Gdl90Decoder::new();
    let msgs = gdl.ingest(&framed);
    let Gdl90Message::UatUplink(raw) = &msgs[0] else {
        panic!("expected UatUplink");
    };
    let mut fisb = FisBUplinkDecoder::new();
    let events = fisb.ingest_uplink(raw);
    assert_eq!(agg.ingest_fisb_events(&events, t0 + 60_000, 300), 1);

    let geo2: Value =
        serde_json::from_str(&agg.stations_geojson(&nav, WeatherRenderParams::default())).unwrap();
    let f2 = &geo2["features"].as_array().unwrap()[0]["properties"];
    assert_eq!(f2["flight_cat"], "IFR");
    assert_eq!(f2["source_id"], "fisb_uat978");
}

#[test]
fn enroute_stage_filters_high_altitude_gairmet_and_outlines_over_plate() {
    let mut agg = WeatherAggregator::new();
    let t0 = 1_797_200_000_000_i64;
    let adv_json = r#"{
        "metars": [],
        "advisories": [
            {
                "airSigmetId": "TURB-HIGH",
                "hazard": "G-AIRMET TURB",
                "altitudeLow1": 24000,
                "altitudeHi1": 38000,
                "validTimeFrom": 1797199000,
                "validTimeTo": 1797210000,
                "coords": [{"lat":40.0,"lon":-75.0},{"lat":41.0,"lon":-75.0},{"lat":41.0,"lon":-73.0},{"lat":40.0,"lon":-73.0}]
            },
            {
                "airSigmetId": "CONV-1",
                "hazard": "CONVECTIVE SIGMET",
                "altitudeLow1": 0,
                "altitudeHi1": 40000,
                "validTimeFrom": 1797199000,
                "validTimeTo": 1797210000,
                "coords": [{"lat":40.2,"lon":-74.8},{"lat":40.8,"lon":-74.8},{"lat":40.8,"lon":-74.0},{"lat":40.2,"lon":-74.0}]
            }
        ]
    }"#;
    assert_eq!(agg.ingest_internet_awc_json(adv_json, t0, 100), 2);

    // Enroute at 5,500 ft MSL: high-altitude G-AIRMET is suppressed, convective SIGMET stays.
    let enroute_low = WeatherRenderParams {
        stage: FlightStage::EnrouteInflight,
        ownship_msl_ft: Some(5_500.0),
        now_utc_ms: t0,
        zoom: 7.5,
        ..WeatherRenderParams::default()
    };
    let g1: Value = serde_json::from_str(&agg.advisories_geojson(enroute_low)).unwrap();
    let fs1 = g1["features"].as_array().unwrap();
    assert_eq!(fs1.len(), 1);
    assert_eq!(fs1[0]["properties"]["id"], "CONV-1");
    assert_eq!(fs1[0]["properties"]["outline_only"], false);

    // Terminal approach with pinned plate: outline_only = true, fill_opacity = 0.0.
    let approach_plate = WeatherRenderParams {
        stage: FlightStage::TerminalApproach,
        ownship_msl_ft: Some(2_500.0),
        now_utc_ms: t0,
        zoom: 11.2,
        has_pinned_plate: true,
        ..WeatherRenderParams::default()
    };
    let g2: Value = serde_json::from_str(&agg.advisories_geojson(approach_plate)).unwrap();
    let fs2 = g2["features"].as_array().unwrap();
    assert_eq!(fs2[0]["properties"]["outline_only"], true);
    assert_eq!(fs2[0]["properties"]["fill_opacity"], 0.0);
}
