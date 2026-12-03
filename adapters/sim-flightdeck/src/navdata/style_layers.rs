//! Canonical MapLibre aeronautical symbol, label, beacon, and IAC true-runway style layers
//! shared across `simulate-app` (desktop & Web/WASM) and `FlightDeck` EFBs.

mod filters;
mod symbols;

use serde_json::{Value, json};

use super::scale::MapSymbologyScale;

/// Builds MapLibre IAC true-to-scale vector runway casing and interior line layers.
#[must_use]
pub fn build_iac_runway_style_layers(
    source_name: &str,
    source_layer: Option<&str>,
    on_paper_chart: bool,
) -> Vec<Value> {
    let overlay_meta = json!({ "maplibre-rs:terrain-structure": "overlay" });
    let ink_color = json!([
        "case",
        ["==", ["get", "towered"], true],
        if on_paper_chart { "#1868c6" } else { "#3898f8" },
        if on_paper_chart { "#b02078" } else { "#e84aa8" }
    ]);
    let casing = json!({
        "id": "aero-iac-runway-casing",
        "type": "line",
        "source": source_name,
        "minzoom": 8.0,
        "filter": ["==", ["get", "kind"], "iac_runway_line"],
        "metadata": overlay_meta.clone(),
        "layout": { "line-join": "miter", "line-cap": "square" },
        "paint": {
            "line-color": ink_color,
            "line-width": [
                "interpolate", ["exponential", 2], ["zoom"],
                8.0, 5.4, 10.5, 6.6, 12.0, 7.8, 13.0, 9.8,
                14.0, 15.6, 15.0, 25.8, 16.0, 40.0, 17.0, 52.0
            ],
            "line-opacity": if on_paper_chart { 0.90 } else { 0.98 }
        }
    });
    let interior = json!({
        "id": "aero-iac-runway-line",
        "type": "line",
        "source": source_name,
        "minzoom": 8.0,
        "filter": ["==", ["get", "kind"], "iac_runway_line"],
        "metadata": overlay_meta,
        "layout": { "line-join": "miter", "line-cap": "square" },
        "paint": {
            "line-color": "#f8fbff",
            "line-width": [
                "interpolate", ["exponential", 2], ["zoom"],
                8.0, 2.6, 10.5, 3.4, 12.0, 4.4, 13.0, 6.2,
                14.0, 11.8, 15.0, 21.8, 16.0, 35.8, 17.0, 47.6
            ],
            "line-opacity": 0.99
        }
    });
    vec![
        with_source_layer(casing, source_layer),
        with_source_layer(interior, source_layer),
    ]
}

/// Builds MapLibre stratified aeronautical symbol, navaid, magnetic rose, and label layers.
#[must_use]
pub fn build_aero_nav_symbol_style_layers(
    source_name: &str,
    source_layer: Option<&str>,
    on_paper_chart: bool,
    scale: MapSymbologyScale,
) -> Vec<Value> {
    symbols::build_stratified_symbol_layers(source_name, source_layer, on_paper_chart, scale)
}

/// Builds MapLibre physical airport rotating beacon star and `BCN` label layers.
#[must_use]
pub fn build_physical_beacon_style_layers(
    source_name: &str,
    on_paper_chart: bool,
    scale: MapSymbologyScale,
) -> Vec<Value> {
    symbols::build_beacon_layers(source_name, on_paper_chart, scale)
}

/// Builds MapLibre vector/symbol layers (IAC runways + stratified aeronautical symbols) for
/// `source_name`, matching iPadOS EFB symbology.
#[must_use]
pub fn build_aero_nav_style_layers(
    source_name: &str,
    source_layer: Option<&str>,
    on_paper_chart: bool,
    scale: MapSymbologyScale,
) -> Vec<Value> {
    let mut layers = build_iac_runway_style_layers(source_name, source_layer, on_paper_chart);
    layers.extend(build_aero_nav_symbol_style_layers(
        source_name,
        source_layer,
        on_paper_chart,
        scale,
    ));
    layers
}

/// Serializes canonical aeronautical style layers (`kind`: `0 = iac_runways`,
/// `1 = aero_nav_symbols`, `2 = physical_beacons`) as a JSON array string for FFI hosts.
#[must_use]
pub fn build_aero_style_layers_json(
    kind: u8,
    source_name: &str,
    source_layer: Option<&str>,
    on_paper_chart: bool,
    scale: MapSymbologyScale,
) -> String {
    let layers = match kind {
        0 => build_iac_runway_style_layers(source_name, source_layer, on_paper_chart),
        1 => build_aero_nav_symbol_style_layers(source_name, source_layer, on_paper_chart, scale),
        2 => build_physical_beacon_style_layers(source_name, on_paper_chart, scale),
        _ => Vec::new(),
    };
    serde_json::to_string(&layers).unwrap_or_else(|_| "[]".to_owned())
}

fn with_source_layer(mut layer: Value, source_layer: Option<&str>) -> Value {
    if let (Some(sl), Some(obj)) = (
        source_layer.filter(|s| !s.is_empty()),
        layer.as_object_mut(),
    ) {
        obj.insert("source-layer".to_owned(), Value::String(sl.to_owned()));
    }
    layer
}

#[cfg(test)]
mod tests;
