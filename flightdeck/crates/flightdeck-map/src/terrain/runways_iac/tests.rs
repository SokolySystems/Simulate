use crate::terrain::runways::build_airport_runways_geojson;
use flightdeck_link::planet::PlanetaryReference;

#[test]
fn emits_iac_centerline_linestrings_for_paved_midzoom_symbols() {
    let json = build_airport_runways_geojson(
        &PlanetaryReference::earth_wgs84_egm96(),
        40.6925,
        -74.1687,
        30.0,
        &["KEWR".to_owned()],
    );
    let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid geojson");
    let features = parsed["features"].as_array().expect("features array");
    let centerlines: Vec<_> = features
        .iter()
        .filter(|f| f["properties"]["kind"] == "iac_centerline")
        .collect();
    assert!(!centerlines.is_empty(), "expected iac_centerline features");
    for feat in centerlines {
        assert_eq!(feat["geometry"]["type"], "LineString");
        let coords = feat["geometry"]["coordinates"].as_array().expect("coords");
        assert_eq!(coords.len(), 2);
        assert!(feat["properties"]["dest"].is_u64());
        assert!(feat["properties"]["towered"].is_u64());
        assert!(feat["properties"]["rwy_tier"].is_u64());
    }
    let casings: Vec<_> = features
        .iter()
        .filter(|f| f["properties"]["kind"] == "iac_casing")
        .collect();
    assert!(!casings.is_empty(), "expected iac_casing features");
    for feat in casings {
        assert_eq!(feat["geometry"]["type"], "Polygon");
        assert!(feat["properties"]["rwy_tier"].is_u64());
    }
    for kind in ["iac_side", "iac_end"] {
        let edges: Vec<_> = features
            .iter()
            .filter(|f| f["properties"]["kind"] == kind)
            .collect();
        assert!(!edges.is_empty(), "expected {kind} features");
        for feat in edges {
            assert_eq!(feat["geometry"]["type"], "LineString");
            assert_eq!(
                feat["geometry"]["coordinates"].as_array().map(Vec::len),
                Some(2)
            );
            assert!(feat["properties"]["rwy_tier"].is_u64());
        }
    }
}
