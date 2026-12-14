use super::*;
use serde_json::json;

#[test]
fn emits_iac_runways_and_stratified_airport_layers() {
    let layers =
        build_aero_nav_style_layers("efb-aero-points", None, false, MapSymbologyScale::default());
    let ids: Vec<&str> = layers
        .iter()
        .filter_map(|v| v.get("id").and_then(Value::as_str))
        .collect();
    assert!(!ids.contains(&"aero-iac-runway-casing"));
    assert!(!ids.contains(&"aero-iac-runway-line"));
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
    assert_eq!(fallback["maxzoom"], 8.5);
    assert_eq!(
        fallback["metadata"]["maplibre-rs:perspective-density"],
        true
    );
    assert_eq!(
        fallback["filter"],
        json!([
            "all",
            ["has", "icon_id"],
            ["==", ["get", "use_true_runway"], true],
            ["!", ["has", "rwy_tier"]]
        ])
    );
}

#[test]
fn pre_crossover_and_detail_airport_layers_are_mutually_exclusive_without_perspective_shift() {
    use super::super::style_preset::{MapStyleOverrides, MapStylePresetId, ResolvedMapStyleConfig};
    use super::super::symbology::RWY_CROSSOVER_ZOOMS;

    let layers = build_aero_nav_symbol_style_layers(
        "aero_nav_points",
        None,
        false,
        MapSymbologyScale::default(),
    );
    for (idx, &cross_z) in RWY_CROSSOVER_ZOOMS.iter().enumerate() {
        for slug in ["upright", "aligned"] {
            let id = format!("aero-airport-pre-{slug}-t{idx}");
            let layer = layers
                .iter()
                .find(|v| v.get("id").and_then(Value::as_str) == Some(&id))
                .unwrap_or_else(|| panic!("missing {id}"));
            assert_eq!(layer["maxzoom"], cross_z);
            assert!(
                layer.get("metadata").is_none(),
                "{id} must not shift maxzoom under 3D pitch"
            );
        }
    }
    let ident_pos = layers
        .iter()
        .position(|v| v.get("id").and_then(Value::as_str) == Some("aero-airport-ident-major"))
        .expect("aero-airport-ident-major layer");
    let pre_pos = layers
        .iter()
        .position(|v| v.get("id").and_then(Value::as_str) == Some("aero-airport-pre-upright-t0"))
        .expect("aero-airport-pre-upright-t0 layer");
    assert!(
        pre_pos > ident_pos,
        "pre-crossover circular airport icon must appear after ident labels for reverse-order placement"
    );
    let detail = layers
        .iter()
        .find(|v| v.get("id").and_then(Value::as_str) == Some("aero-airport-detail-symbol"))
        .expect("aero-airport-detail-symbol layer");
    assert_eq!(detail["minzoom"], 12.2);
    assert_eq!(detail["layout"]["icon-image"], json!(["get", "detail_icon_id"]));
    assert!(
        detail.get("metadata").is_none(),
        "detail symbol must not shift minzoom under 3D pitch"
    );

    let suppressed = ResolvedMapStyleConfig::resolve(
        MapStylePresetId::Briefing,
        &MapStyleOverrides {
            show_detail_arp_circle: Some(false),
            ..MapStyleOverrides::default()
        },
    );
    let sup_layers = build_aero_nav_symbol_style_layers_for_preset(
        "aero_nav_points",
        None,
        false,
        MapSymbologyScale::default(),
        &suppressed,
    );
    assert!(
        !sup_layers
            .iter()
            .any(|v| v.get("id").and_then(Value::as_str) == Some("aero-airport-detail-symbol"))
    );
}

#[test]
fn physical_beacons_preserve_star_icon_alongside_text_and_respect_perspective_density() {
    let layers =
        build_physical_beacon_style_layers("airport_beacons", false, MapSymbologyScale::default());
    let star_pos = layers
        .iter()
        .position(|v| v.get("id").and_then(Value::as_str) == Some("aero-airport-beacon-physical"))
        .expect("beacon star layer");
    let label_pos = layers
        .iter()
        .position(|v| v.get("id").and_then(Value::as_str) == Some("aero-airport-beacon-label"))
        .expect("beacon label layer");
    assert!(
        star_pos > label_pos,
        "beacon star layer must draw after BCN caption so text never suppresses star icon"
    );
    let star = &layers[star_pos];
    assert!(
        star["minzoom"].as_f64().is_some_and(|z| z >= 10.5),
        "beacon minzoom must be >= 10.5"
    );
    assert_eq!(star["metadata"]["maplibre-rs:perspective-density"], true);
    assert_eq!(star["layout"]["icon-allow-overlap"], true);
    assert_eq!(star["layout"]["icon-ignore-placement"], true);
    assert!(star["layout"].get("symbol-sort-key").is_some());
}

#[test]
fn airport_tiers_have_monotonic_minzoom_and_map_aligned_places_before_upright() {
    for on_paper in [false, true] {
        let layers = build_aero_nav_symbol_style_layers(
            "aero_nav_points",
            None,
            on_paper,
            MapSymbologyScale::default(),
        );
        let pos_of = |id: &str| -> (usize, f64) {
            let pos = layers
                .iter()
                .position(|v| v.get("id").and_then(Value::as_str) == Some(id))
                .unwrap_or_else(|| panic!("missing layer {id}"));
            let minz = layers[pos]["minzoom"].as_f64().unwrap_or(0.0);
            (pos, minz)
        };
        let (maj_lbl_p, maj_lbl_z) = pos_of("aero-airport-ident-major");
        let (loc_ico_p, loc_ico_z) = pos_of("aero-point-map-aligned-local");
        let (_loc_lbl_p, loc_lbl_z) = pos_of("aero-airport-ident-local");
        let (_min_ico_p, min_ico_z) = pos_of("aero-point-map-aligned-minor");
        assert!(maj_lbl_p > loc_ico_p);
        assert!(
            maj_lbl_z <= loc_ico_z,
            "higher-priority major ident label must activate before or with local icons ({maj_lbl_z} > {loc_ico_z})"
        );
        assert!(
            loc_lbl_z <= min_ico_z,
            "higher-priority local ident label must activate before or with minor icons ({loc_lbl_z} > {min_ico_z})"
        );
        for tier in ["major", "local", "minor"] {
            let (upr_p, _) = pos_of(&format!("aero-point-symbol-upright-{tier}"));
            let (map_p, _) = pos_of(&format!("aero-point-map-aligned-{tier}"));
            assert!(
                map_p > upr_p,
                "map-aligned must appear after upright for reverse-order placement in tier {tier}"
            );
        }
    }
}
