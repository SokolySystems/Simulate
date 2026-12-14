//! Canonical MapLibre aeronautical symbol, label, beacon, and IAC true-runway style layers
//! shared across `simulate-app` (desktop & Web/WASM) and `FlightDeck` EFBs.

mod airports;
mod filters;
mod symbols;

use serde_json::Value;

use super::scale::MapSymbologyScale;
use super::style_preset::{MapStyleOverrides, MapStylePresetId, ResolvedMapStyleConfig};

/// Returns empty vector: legacy low-zoom `iac_runway_line` overlay strokes are retired in
/// favor of true-to-scale draped `airport_runways` polygons, while retaining the FFI builder entry.
#[must_use]
pub fn build_iac_runway_style_layers(
    _source_name: &str,
    _source_layer: Option<&str>,
    _on_paper_chart: bool,
) -> Vec<Value> {
    Vec::new()
}

/// Builds MapLibre stratified aeronautical symbol, navaid, magnetic rose, and label layers
/// using the default VFR Sectional preset.
#[must_use]
pub fn build_aero_nav_symbol_style_layers(
    source_name: &str,
    source_layer: Option<&str>,
    on_paper_chart: bool,
    scale: MapSymbologyScale,
) -> Vec<Value> {
    let config = ResolvedMapStyleConfig::resolve(MapStylePresetId::Vfr, &MapStyleOverrides::default());
    symbols::build_stratified_symbol_layers_for_preset(
        source_name,
        source_layer,
        on_paper_chart,
        scale,
        &config,
    )
}

/// Builds stratified aeronautical symbol layers configured by `config` (`Vfr`/`Ifr`/`Briefing` + overrides).
#[must_use]
pub fn build_aero_nav_symbol_style_layers_for_preset(
    source_name: &str,
    source_layer: Option<&str>,
    on_paper_chart: bool,
    scale: MapSymbologyScale,
    config: &ResolvedMapStyleConfig,
) -> Vec<Value> {
    symbols::build_stratified_symbol_layers_for_preset(
        source_name,
        source_layer,
        on_paper_chart,
        scale,
        config,
    )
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
