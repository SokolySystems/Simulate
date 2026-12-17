use super::*;
use serde_json::json;

#[test]
fn repeated_taps_advance_through_disjoint_shelves_and_clear() {
    let shelves = || vec!["lower".to_owned(), "upper".to_owned()];
    assert_eq!(next_outline(None, shelves()).as_deref(), Some("lower"));
    assert_eq!(
        next_outline(Some("lower"), shelves()).as_deref(),
        Some("upper")
    );
    assert!(next_outline(Some("upper"), shelves()).is_none());
    assert_eq!(
        next_outline(Some("other"), shelves()).as_deref(),
        Some("lower")
    );
    assert!(next_outline(Some("lower"), Vec::new()).is_none());
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn range_loader_matches_ipad_inspection_on_the_staged_nasr_archive() {
    use flightdeck_map::airspace::query::AirspacePmTilesIndex;
    use std::path::Path;

    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/ipad-bundle-resources/airspace.pmtiles");
    if !path.exists() {
        return;
    }
    let path = path.canonicalize().unwrap();
    let mut ipad = AirspacePmTilesIndex::open(&path).unwrap();
    let mut endpoints = SceneryEndpoints::catalog(0, 0);
    let url = format!("pmtiles://file://{}/{{z}}/{{x}}/{{y}}", path.display());
    endpoints.nasr_airspace = Some(json!({"type":"vector","tiles":[url],"minzoom":2,"maxzoom":10}));
    let state = Inspection::new(&endpoints).unwrap();
    let loader = crate::HybridTileLoader::new(None, None).into_shared_loader();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    for (lat, lon) in [
        (40.775, -73.999),
        (40.775, -73.9918693),
        (40.775, -73.9916555),
        (40.765, -74.0171196),
        (40.765, -74.0169058),
        (40.765, -73.9981479),
        (40.765, -73.9979341),
        (32.9084778, -117.2972004),
        (29.8927, -86.6517),
        (37.86, -75.49),
        (32.83313, -110.00849),
    ] {
        let point = AirspacePoint::new(lat, lon).unwrap();
        let outlines = runtime.block_on(state.archive.outlines(&loader, point));
        let expected: Vec<_> = ipad
            .airspaces_at_point(lat, lon, None)
            .into_iter()
            .filter(|hit| {
                !hit.is_enroute_blanket
                    && !matches!(
                        hit.class_code.as_str(),
                        "ARTCC" | "FIR" | "UIR" | "ADIZ" | "G"
                    )
            })
            .map(|hit| hit.outline_geojson)
            .collect();
        assert!(!expected.is_empty(), "{lat} {lon}");
        assert_eq!(outlines.len(), expected.len(), "{lat} {lon}");
        assert!(
            outlines == expected,
            "Different inspection geometry at {lat} {lon}"
        );
    }
}
