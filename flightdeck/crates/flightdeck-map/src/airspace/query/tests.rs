use std::path::Path;

use world_core::GeodeticPosition;

use super::geom::{format_alt_summary, point_in_polygons, zxy_to_tile_id};
use super::types::parse_inline_freqs;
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
