use std::path::Path;

use flightbag_core::{
    AirspaceClassification, AirspaceVolume, ControlledAirspaceClass, ControlledLocalType,
    VerticalLimit,
};
use world_core::GeodeticPosition;

use super::super::pmtiles::DecodedAirspaceFeature;
use super::geom::{format_alt_summary, point_in_polygons, zxy_to_tile_id};
use super::merge::merge_point_hits;
use super::types::{is_background_class_e, parse_inline_freqs};
use super::{AirspacePmTilesIndex, AirspacePolygon, AltitudeDatum};

#[test]
fn point_in_polygon_honors_holes() {
    let exterior = vec![
        GeodeticPosition::wgs84(40.0, -75.0, 0.0),
        GeodeticPosition::wgs84(40.0, -74.0, 0.0),
        GeodeticPosition::wgs84(41.0, -74.0, 0.0),
        GeodeticPosition::wgs84(41.0, -75.0, 0.0),
    ];
    let hole = vec![
        GeodeticPosition::wgs84(40.4, -74.6, 0.0),
        GeodeticPosition::wgs84(40.4, -74.4, 0.0),
        GeodeticPosition::wgs84(40.6, -74.4, 0.0),
        GeodeticPosition::wgs84(40.6, -74.6, 0.0),
    ];
    let poly = AirspacePolygon {
        exterior,
        interiors: vec![hole],
    };
    assert!(point_in_polygons(std::slice::from_ref(&poly), 40.2, -74.2));
    assert!(!point_in_polygons(std::slice::from_ref(&poly), 40.5, -74.5));
    assert!(!point_in_polygons(std::slice::from_ref(&poly), 39.5, -74.5));
}

#[test]
fn inline_freq_and_alt_formatting_match_spec() {
    let parsed = parse_inline_freqs("126.85|CTR|OAKLAND CENTER|LOW;132.95|CTR|OAKLAND CENTER|HIGH");
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed[0].freq_khz, 126_850);
    assert_eq!(parsed[0].role, "CTR");
    assert_eq!(
        format_alt_summary(0, AltitudeDatum::Surface, 13_499, AltitudeDatum::Msl),
        "SFC - 13,499' MSL"
    );
    assert_eq!(zxy_to_tile_id(0, 0, 0), 0);
    assert_eq!(zxy_to_tile_id(1, 0, 0), 1);
}

#[test]
fn queries_compiled_2026_11_26_archive_when_present() {
    let pmtiles = Path::new("/tmp/fb-comms-2026-11-26/airspace.pmtiles");
    let wpt = Path::new("/tmp/fb-comms-2026-11-26/nasr_waypoints.bin");
    if !pmtiles.exists() || !wpt.exists() {
        return;
    }
    let wpt_bytes = std::fs::read(wpt).unwrap();
    let idx_wpt = flightbag_core::waypoints::SimWptIndex::from_bytes(&wpt_bytes).unwrap();
    let comms = idx_wpt.comms();
    assert!(comms.is_some());

    let mut air = AirspacePmTilesIndex::open(pmtiles).unwrap();
    let walker_hits = air.airspaces_at_point(38.39, -119.55, comms);
    assert!(
        walker_hits.iter().any(|h| h.name.contains("WALKER")),
        "expected WALKER MOA at 38.39,-119.55: {walker_hits:?}"
    );
    let walker_hit = walker_hits
        .iter()
        .find(|h| h.name.contains("WALKER") && !h.frequencies.is_empty());
    assert!(
        walker_hit.is_some(),
        "expected WALKER MOA to carry ATC frequencies: {walker_hits:?}"
    );

    let search_hits = air.search_airspaces("WALKER", Some((38.39, -119.55)), comms, 8);
    assert!(search_hits.iter().any(|h| h.name.contains("WALKER")));
}

fn rect_poly(lat0: f64, lon0: f64, lat1: f64, lon1: f64) -> AirspacePolygon {
    AirspacePolygon {
        exterior: vec![
            GeodeticPosition::wgs84(lat0, lon0, 0.0),
            GeodeticPosition::wgs84(lat0, lon1, 0.0),
            GeodeticPosition::wgs84(lat1, lon1, 0.0),
            GeodeticPosition::wgs84(lat1, lon0, 0.0),
        ],
        interiors: Vec::new(),
    }
}

#[allow(clippy::too_many_arguments)]
fn synth_feat(
    raw_key: &str,
    ident: &str,
    name: &str,
    class: ControlledAirspaceClass,
    local_type: ControlledLocalType,
    part: &str,
    lo_ft: i32,
    lo_excl: bool,
    hi_ft: i32,
    hi_excl: bool,
    sector_upper_ft: Option<i32>,
    poly: AirspacePolygon,
) -> DecodedAirspaceFeature {
    let lo_datum = if lo_ft == 0 {
        AltitudeDatum::Surface
    } else {
        AltitudeDatum::Msl
    };
    DecodedAirspaceFeature {
        volume: AirspaceVolume {
            airspace_key: format!("{raw_key}#{part}@{lo_ft}..{hi_ft}"),
            ident: ident.to_owned(),
            name: name.to_owned(),
            sector: Some(part.to_owned()),
            classification: AirspaceClassification::Controlled { class, local_type },
            lower: VerticalLimit {
                datum: lo_datum,
                value_ft: lo_ft,
                exclusive: lo_excl,
            },
            upper: VerticalLimit {
                datum: AltitudeDatum::Msl,
                value_ft: hi_ft,
                exclusive: hi_excl,
            },
            hours_of_use: None,
            controlling_agency: Some("NEW YORK APCH".to_owned()),
            polygons: vec![poly],
        },
        raw_airspace_key: raw_key.to_owned(),
        part: part.to_owned(),
        sector_upper_ft,
        freqs_raw: String::new(),
        notes: String::new(),
        is_enroute_blanket: false,
        display_upper_datum: AltitudeDatum::Msl,
    }
}

fn b_feat(
    part: &str,
    lo_ft: i32,
    lo_excl: bool,
    hi_ft: i32,
    poly: AirspacePolygon,
) -> DecodedAirspaceFeature {
    synth_feat(
        "JFK B",
        "JFK",
        "NEW YORK CLASS B",
        ControlledAirspaceClass::ClassB,
        ControlledLocalType::ClassB,
        part,
        lo_ft,
        lo_excl,
        hi_ft,
        false,
        Some(7000),
        poly,
    )
}

fn d_feat(
    part: &str,
    lo_ft: i32,
    hi_ft: i32,
    hi_excl: bool,
    sec: i32,
    poly: AirspacePolygon,
) -> DecodedAirspaceFeature {
    synth_feat(
        "MMU D",
        "MMU",
        "MORRISTOWN CLASS D",
        ControlledAirspaceClass::ClassD,
        ControlledLocalType::ClassD,
        part,
        lo_ft,
        false,
        hi_ft,
        hi_excl,
        Some(sec),
        poly,
    )
}

#[test]
fn merges_ny_class_b_shelves_and_picks_floor_polygon() {
    let walls_poly = rect_poly(40.0, -75.0, 41.0, -73.0);
    let floor_poly = rect_poly(40.6, -74.3, 40.8, -74.1);
    let f1 = b_feat("floor", 500, true, 800, floor_poly);
    let f2 = b_feat("walls", 800, false, 3000, walls_poly.clone());
    let f3 = b_feat("roof", 3000, false, 7000, walls_poly);
    let hits = merge_point_hits(&[&f1, &f2, &f3], (40.72, -74.22), None);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].altitude_summary, "501' MSL - 7,000' MSL");
    assert!(hits[0].outline_geojson.contains("\"class_code\":\"B\""));
    assert!(hits[0].outline_geojson.contains("\"lower_m\":152.40"));
    assert!(hits[0].outline_geojson.contains("\"upper_m\":2133.60"));
    assert!(hits[0].outline_geojson.contains("\"has_floor_rim\":true"));
    assert!(hits[0].outline_geojson.contains("[-74.30000,40.60000]"));
    assert!(serde_json::from_str::<serde_json::Value>(&hits[0].outline_geojson).is_ok());
}

#[test]
fn merges_kmmu_class_d_and_annotates_overlying_class_b_exclusion() {
    let west_a = d_feat(
        "walls",
        0,
        1800,
        false,
        2700,
        rect_poly(40.7, -74.5, 40.9, -74.3),
    );
    let west_b = d_feat(
        "roof",
        1800,
        2700,
        false,
        2700,
        rect_poly(40.7, -74.5, 40.9, -74.35),
    );
    let west_hits = merge_point_hits(&[&west_a, &west_b], (40.786, -74.378), None);
    assert_eq!(west_hits.len(), 1);
    assert_eq!(west_hits[0].altitude_summary, "SFC - 2,700' MSL");
    assert!(west_hits[0].remarks.is_empty());

    let east_roof = d_feat(
        "roof",
        0,
        1800,
        true,
        1800,
        rect_poly(40.7, -74.35, 40.9, -74.3),
    );
    let ny_b = b_feat(
        "floor",
        1800,
        false,
        7000,
        rect_poly(40.6, -74.4, 40.9, -74.2),
    );
    let east_hits = merge_point_hits(&[&west_a, &east_roof, &ny_b], (40.7757, -74.3362), None);
    assert_eq!(east_hits.len(), 2);
    let mmu = east_hits.iter().find(|h| h.class_code == "D");
    assert!(mmu.is_some());
    if let Some(mmu) = mmu {
        assert_eq!(mmu.altitude_summary, "SFC - 1,799' MSL");
        assert!(
            mmu.remarks
                .contains("Excludes overlying NEW YORK CLASS B (14 CFR § 71.9).")
        );
        assert!(!mmu.remarks.contains("2,700"));
        assert!(mmu.outline_geojson.contains("\"upper_m\":548.64"));
        assert!(mmu.outline_geojson.contains("\"lower_datum\":\"agl\""));
        assert!(mmu.outline_geojson.contains("\"upper_datum\":\"msl\""));
        assert!(mmu.outline_geojson.contains("\"has_floor_rim\":false"));
    }
}

#[test]
fn truncates_class_d_at_overlying_class_b_boundary_even_when_boundary_slabs_overlap() {
    let mmu_low = d_feat(
        "walls",
        0,
        1800,
        false,
        2700,
        rect_poly(40.7, -74.5, 40.9, -74.3),
    );
    let mmu_high = d_feat(
        "roof",
        1800,
        2700,
        false,
        2700,
        rect_poly(40.7, -74.5, 40.9, -74.35),
    );
    let mmu_east_roof = d_feat(
        "roof",
        0,
        1800,
        true,
        1800,
        rect_poly(40.7, -74.35, 40.9, -74.3),
    );
    let ny_b = b_feat(
        "floor",
        1800,
        false,
        7000,
        rect_poly(40.6, -74.4, 40.9, -74.2),
    );
    let hits = merge_point_hits(
        &[&mmu_low, &mmu_high, &mmu_east_roof, &ny_b],
        (40.78, -74.35),
        None,
    );
    let mmu = hits.iter().find(|h| h.class_code == "D");
    assert!(mmu.is_some());
    if let Some(mmu) = mmu {
        assert_eq!(mmu.upper_ft, 1800);
        assert_eq!(mmu.altitude_summary, "SFC - 1,799' MSL");
        assert!(mmu.outline_geojson.contains("\"upper_m\":548.64"));
        assert!(!mmu.outline_geojson.contains("822.96"));
        assert!(!mmu.remarks.contains("2,700"));
        assert!(
            mmu.remarks
                .contains("Excludes overlying NEW YORK CLASS B (14 CFR § 71.9).")
        );
    }
}

#[test]
fn preserves_vertical_gaps_and_distinguishes_class_e_subtypes() {
    let p = rect_poly(32.0, -117.5, 33.0, -116.5);
    let low = synth_feat(
        "SAN B",
        "SAN",
        "SAN DIEGO CLASS B",
        ControlledAirspaceClass::ClassB,
        ControlledLocalType::ClassB,
        "walls",
        0,
        false,
        3300,
        false,
        None,
        p.clone(),
    );
    let high = synth_feat(
        "SAN B",
        "SAN",
        "SAN DIEGO CLASS B",
        ControlledAirspaceClass::ClassB,
        ControlledLocalType::ClassB,
        "floor",
        4700,
        false,
        10000,
        false,
        None,
        p,
    );
    let hits = merge_point_hits(&[&low, &high], (32.73, -117.18), None);
    assert_eq!(hits.len(), 2);

    assert!(!is_background_class_e(AirspaceClassification::Controlled {
        class: ControlledAirspaceClass::ClassE,
        local_type: ControlledLocalType::ClassE2Surface,
    }));
    assert!(!is_background_class_e(AirspaceClassification::Controlled {
        class: ControlledAirspaceClass::ClassE,
        local_type: ControlledLocalType::ClassE4Extension,
    }));
    assert!(is_background_class_e(AirspaceClassification::Controlled {
        class: ControlledAirspaceClass::ClassE,
        local_type: ControlledLocalType::ClassE5Transition,
    }));
}

#[test]
fn queries_ipad_bundle_airspace_merges_kmmu_ny_b_and_kecg_when_present() {
    let pmtiles = Path::new("/Users/fangluo/FSgame/target/ipad-bundle-resources/airspace.pmtiles");
    let wpt = Path::new("/Users/fangluo/FSgame/target/ipad-bundle-resources/nasr_waypoints.bin");
    if !pmtiles.exists() {
        return;
    }
    let Ok(mut air) = AirspacePmTilesIndex::open(pmtiles) else {
        return;
    };
    let wpt_idx = std::fs::read(wpt)
        .ok()
        .and_then(|bytes| flightbag_core::waypoints::SimWptIndex::from_bytes(&bytes));
    let comms = wpt_idx.as_ref().and_then(|idx| idx.comms());

    let west = air.airspaces_at_point(40.7860, -74.3778, comms);
    assert_eq!(
        west.iter()
            .filter(|h| h.name == "MORRISTOWN CLASS D")
            .count(),
        1
    );
    assert_eq!(
        west.iter().filter(|h| h.name == "NEW YORK CLASS B").count(),
        1
    );
    assert!(
        west.iter()
            .any(|h| h.local_type == "CLASS_E5" && h.is_enroute_blanket)
    );
    if comms.is_some() {
        let west_mmu = west.iter().find(|h| h.name == "MORRISTOWN CLASS D");
        assert!(west_mmu.is_some_and(|h| {
            h.hours.contains("0645-2230") && h.remarks.contains("WHEN TWR CLSD")
        }));
    }

    let east = air.airspaces_at_point(40.7757, -74.3362, comms);
    assert_eq!(
        east.iter()
            .filter(|h| h.name == "MORRISTOWN CLASS D")
            .count(),
        1
    );
    assert_eq!(
        east.iter().filter(|h| h.name == "NEW YORK CLASS B").count(),
        1
    );
    let east_mmu = east.iter().find(|h| h.name == "MORRISTOWN CLASS D");
    assert!(east_mmu.is_some_and(|h| {
        h.altitude_summary == "SFC - 1,799' MSL"
            && h.remarks.contains("14 CFR § 71.9")
            && !h.remarks.contains("2,700")
            && (comms.is_none()
                || (h.hours.contains("0645-2230") && h.remarks.contains("WHEN TWR CLSD")))
    }));

    let ewr = air.airspaces_at_point(40.76, -74.24, comms);
    assert!(
        ewr.iter()
            .any(|h| h.name == "NEW YORK CLASS B" && h.altitude_summary == "501' MSL - 7,000' MSL")
    );
    for h in &ewr {
        assert!(serde_json::from_str::<serde_json::Value>(&h.outline_geojson).is_ok());
    }

    let ecg = air.airspaces_at_point(36.34, -76.16, comms);
    assert!(
        ecg.iter()
            .any(|h| h.local_type == "CLASS_E4" && !h.is_enroute_blanket)
    );
    assert!(
        ecg.iter()
            .any(|h| h.local_type == "CLASS_E5" && h.is_enroute_blanket)
    );
}

#[test]
fn high_altitude_airspace_never_panics_on_clamp_and_produces_valid_geojson() {
    let f = synth_feat(
        "UIR-ZNY",
        "KZNY",
        "NEW YORK UIR",
        ControlledAirspaceClass::ClassE,
        ControlledLocalType::ClassE6Enroute,
        "full",
        24_000,
        false,
        60_000,
        false,
        None,
        rect_poly(39.0, -76.0, 42.0, -72.0),
    );
    let hits = merge_point_hits(&[&f], (40.5, -74.2), None);
    assert_eq!(hits.len(), 1);
    assert!(serde_json::from_str::<serde_json::Value>(&hits[0].outline_geojson).is_ok());
    assert!(hits[0].outline_geojson.contains("\"lower_m\":7315.20"));
    assert!(hits[0].outline_geojson.contains("\"upper_m\":18288.00"));
}

#[test]
fn sfc_to_fl600_restricted_highlight_is_not_truncated_at_18000_ft() {
    let mut f = synth_feat(
        "R-6604B",
        "R-6604B",
        "R-6604B CHINCOTEAGUE INLET, VA",
        ControlledAirspaceClass::ClassB,
        ControlledLocalType::ClassB,
        "full",
        0,
        false,
        60_000,
        false,
        None,
        rect_poly(37.78, -75.52, 37.95, -75.41),
    );
    f.volume.classification = AirspaceClassification::SpecialUse(flightbag_core::SuaKind::Restricted);
    let hits = merge_point_hits(&[&f], (37.86, -75.49), None);
    assert_eq!(hits.len(), 1);
    assert!(hits[0].outline_geojson.contains("\"lower_m\":0.00"));
    assert!(hits[0].outline_geojson.contains("\"upper_m\":18288.00"));
    assert!(hits[0].outline_geojson.contains("\"lower_datum\":\"agl\""));
    assert!(hits[0].outline_geojson.contains("\"upper_datum\":\"msl\""));
    assert!(hits[0].outline_geojson.contains("\"has_floor_rim\":false"));
}
