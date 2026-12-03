use super::*;

#[test]
fn emits_iac_runways_and_stratified_airport_layers() {
    let layers =
        build_aero_nav_style_layers("efb-aero-points", None, false, MapSymbologyScale::default());
    let ids: Vec<&str> = layers
        .iter()
        .filter_map(|v| v.get("id").and_then(Value::as_str))
        .collect();
    assert!(ids.contains(&"aero-iac-runway-casing"));
    assert!(ids.contains(&"aero-iac-runway-line"));
    assert!(ids.contains(&"aero-navaid-mag-rose"));
    assert!(ids.contains(&"aero-point-distant-fallback"));
    assert!(ids.contains(&"aero-point-map-aligned-major"));
    assert!(ids.contains(&"aero-airport-ident-major"));
    assert!(ids.contains(&"aero-runway-end-label"));
}

#[test]
fn mag_rose_is_map_pitch_and_rotation_aligned_with_perspective_density() {
    let layers = build_aero_nav_symbol_style_layers(
        "aero_nav_points",
        None,
        false,
        MapSymbologyScale::default(),
    );
    let rose = layers
        .iter()
        .find(|v| v.get("id").and_then(Value::as_str) == Some("aero-navaid-mag-rose"))
        .expect("mag rose layer");
    assert_eq!(rose["layout"]["icon-pitch-alignment"], "map");
    assert_eq!(rose["layout"]["icon-rotation-alignment"], "map");
    assert_eq!(rose["metadata"]["maplibre-rs:perspective-density"], true);
}

#[test]
fn distant_fallback_shows_horizon_icons_for_true_runway_airports_only() {
    let layers = build_aero_nav_symbol_style_layers(
        "aero_nav_points",
        None,
        false,
        MapSymbologyScale::default(),
    );
    let fallback = layers
        .iter()
        .find(|v| v.get("id").and_then(Value::as_str) == Some("aero-point-distant-fallback"))
        .expect("distant fallback layer");
    assert_eq!(fallback["maxzoom"], 9.8);
    assert_eq!(
        fallback["metadata"]["maplibre-rs:perspective-density"],
        true
    );
    assert_eq!(
        fallback["filter"],
        json!([
            "all",
            ["has", "icon_id"],
            ["==", ["get", "use_true_runway"], true]
        ])
    );
}

#[test]
fn physical_beacons_gate_horizon_clutter_and_respect_collision_priority() {
    let layers =
        build_physical_beacon_style_layers("airport_beacons", false, MapSymbologyScale::default());
    let star = layers
        .iter()
        .find(|v| v.get("id").and_then(Value::as_str) == Some("aero-airport-beacon-physical"))
        .expect("beacon star layer");
    assert!(
        star["minzoom"].as_f64().is_some_and(|z| z >= 10.5),
        "beacon minzoom must be >= 10.5"
    );
    assert_eq!(star["metadata"]["maplibre-rs:perspective-density"], true);
    assert_eq!(star["layout"]["icon-allow-overlap"], false);
    assert_eq!(star["layout"]["icon-ignore-placement"], false);
    assert!(star["layout"].get("symbol-sort-key").is_some());
}
