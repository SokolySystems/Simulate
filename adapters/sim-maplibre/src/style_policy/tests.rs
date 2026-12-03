use serde_json::json;

use super::{
    KERCH_BORDER_LAYER_ID, KERCH_BORDER_SOURCE_ID, and_filter, apply_default_style_policy,
    disputed_boundary_filter_clauses, place_filter_clauses, regular_boundary_filter_clauses,
};

#[test]
fn and_filter_handles_empty_single_and_compound_all_without_duplication() {
    let extras = regular_boundary_filter_clauses();

    let single = and_filter(None, &extras[..1]).expect("single clause");
    assert_eq!(single, json!(["!=", ["get", "maritime"], 1]));

    let multi = and_filter(None, &extras).expect("multi clause");
    assert_eq!(multi[0], json!("all"));
    assert_eq!(multi.as_array().map(Vec::len), Some(4));

    let base_single = json!(["==", ["get", "admin_level"], 2]);
    let wrapped = and_filter(Some(&base_single), &extras).expect("wrapped");
    assert_eq!(wrapped[0], json!("all"));
    assert_eq!(wrapped[1], base_single);
    assert_eq!(wrapped.as_array().map(Vec::len), Some(5));

    let compound = json!([
        "all",
        ["==", ["get", "admin_level"], 2],
        ["!=", ["get", "maritime"], 1]
    ]);
    let flat = and_filter(Some(&compound), &extras).expect("flat compound");
    let flat_arr = flat.as_array().expect("flat array");
    assert_eq!(flat_arr.first(), Some(&json!("all")));
    assert_eq!(flat_arr.len(), 5);
    assert!(
        !flat_arr
            .get(1..)
            .expect("tail")
            .iter()
            .any(|c| c.get(0) == Some(&json!("all")))
    );
}

#[test]
fn apply_default_style_policy_covers_place_disputed_and_regular_boundaries_idempotently() {
    let mut style = json!({
        "version": 8,
        "layers": [
            { "id": "country-no-filter", "type": "symbol", "source": "openmaptiles", "source-layer": "place" },
            { "id": "state-single-filter", "type": "symbol", "source": "openmaptiles", "source-layer": "place", "filter": ["==", ["get", "class"], "state"] },
            { "id": "boundary_disputed", "type": "line", "source": "openmaptiles", "source-layer": "boundary" },
            { "id": "custom_disputed_via_filter", "type": "line", "source": "openmaptiles", "source-layer": "boundary", "filter": ["all", ["==", ["get", "admin_level"], 2], ["==", ["get", "disputed"], 1]] },
            { "id": "country-boundaries", "type": "line", "source": "openmaptiles", "source-layer": "boundary", "filter": ["all", ["==", ["get", "admin_level"], 2], ["!=", ["get", "maritime"], 1]] },
            { "id": "roads", "type": "line", "source": "openmaptiles", "source-layer": "transportation", "filter": ["==", ["get", "class"], "motorway"] }
        ]
    });

    apply_default_style_policy(&mut style);
    let after_first = style.clone();
    apply_default_style_policy(&mut style);
    assert_eq!(
        style, after_first,
        "policy application must be strictly idempotent"
    );

    let layers = style["layers"].as_array().expect("layers");
    for clause in place_filter_clauses() {
        assert!(
            layers[0]["filter"]
                .as_array()
                .expect("f0")
                .contains(&clause)
        );
        assert!(
            layers[1]["filter"]
                .as_array()
                .expect("f1")
                .contains(&clause)
        );
    }
    assert_eq!(layers[2]["filter"], disputed_boundary_filter_clauses()[0]);
    assert!(
        layers[3]["filter"]
            .as_array()
            .expect("f3")
            .contains(&disputed_boundary_filter_clauses()[0])
    );
    let regular = layers[4]["filter"].as_array().expect("f4");
    assert_eq!(regular.len(), 5);
    assert!(regular.contains(&json!(["!=", ["get", "disputed"], 1])));
    assert!(regular.contains(&json!(["!", ["has", "claimed_by"]])));

    assert_eq!(layers[5]["id"], json!(KERCH_BORDER_LAYER_ID));
    assert_eq!(layers[5]["type"], json!("line"));
    assert_eq!(layers[5]["source"], json!(KERCH_BORDER_SOURCE_ID));
    let src = style["sources"][KERCH_BORDER_SOURCE_ID]
        .as_object()
        .expect("kerch source");
    assert_eq!(src["type"], json!("geojson"));
    let feat = &src["data"]["features"].as_array().expect("features")[0];
    assert_eq!(feat["id"], json!(900001));
    assert_eq!(
        feat["geometry"]["coordinates"].as_array().map(Vec::len),
        Some(15)
    );

    assert_eq!(layers[6]["id"], json!("roads"));
    assert_eq!(
        layers[6]["filter"],
        json!(["==", ["get", "class"], "motorway"])
    );
}

#[test]
fn kerch_border_injection_respects_country_layers_and_split_zooms() {
    let mut no_country_style = json!({
        "version": 8,
        "sources": {},
        "layers": [
            {
                "id": "state-boundaries",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "boundary",
                "filter": ["==", ["get", "admin_level"], 4]
            },
            {
                "id": "boundary_disputed",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "boundary",
                "filter": ["==", ["get", "admin_level"], 2]
            }
        ]
    });
    apply_default_style_policy(&mut no_country_style);
    assert!(
        no_country_style["sources"]
            .get(KERCH_BORDER_SOURCE_ID)
            .is_none()
    );
    assert!(
        no_country_style["layers"]
            .as_array()
            .expect("layers")
            .iter()
            .all(|l| l.get("id").and_then(serde_json::Value::as_str) != Some(KERCH_BORDER_LAYER_ID))
    );

    let mut split_zoom_style = json!({
        "version": 8,
        "layers": [
            {
                "id": "boundary_country_z0-4",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "boundary",
                "maxzoom": 5,
                "filter": ["==", ["get", "admin_level"], 2],
                "paint": { "line-color": "#112233", "line-width": 0.6 }
            },
            {
                "id": "boundary_country_z5-",
                "type": "line",
                "source": "openmaptiles",
                "source-layer": "boundary",
                "minzoom": 5,
                "filter": ["==", ["get", "admin_level"], 2],
                "paint": { "line-color": "#445566", "line-width": 1.2 }
            }
        ]
    });
    apply_default_style_policy(&mut split_zoom_style);
    let after_first = split_zoom_style.clone();
    apply_default_style_policy(&mut split_zoom_style);
    assert_eq!(split_zoom_style, after_first);

    let injected = split_zoom_style["layers"]
        .as_array()
        .expect("layers")
        .last()
        .expect("injected layer");
    assert_eq!(injected["id"], json!(KERCH_BORDER_LAYER_ID));
    assert!(injected.get("minzoom").is_none());
    assert!(injected.get("maxzoom").is_none());
    assert_eq!(injected["paint"]["line-color"], json!("#445566"));
}
