//! Canonical MapLibre aeronautical symbol, label, and IAC true-runway style layers shared
//! across `simulate-app` (desktop & Web/WASM) and `FlightDeck` EFBs.

use serde_json::{Value, json};

use super::scale::MapSymbologyScale;

/// Builds MapLibre vector/symbol layers for an aeronautical points/runways GeoJSON source
/// (`source_name`), matching `EarthStyleBuilder` on iPadOS.
#[must_use]
pub fn build_aero_nav_style_layers(
    source_name: &str,
    source_layer: Option<&str>,
    on_paper_chart: bool,
    scale: MapSymbologyScale,
) -> Vec<Value> {
    let mut layers = build_iac_runway_layers(source_name, source_layer, on_paper_chart);
    layers.extend(build_stratified_symbol_layers(
        source_name,
        source_layer,
        on_paper_chart,
        scale,
    ));
    layers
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

fn build_iac_runway_layers(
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

fn build_stratified_symbol_layers(
    source_name: &str,
    source_layer: Option<&str>,
    on_paper_chart: bool,
    scale: MapSymbologyScale,
) -> Vec<Value> {
    let adaptive = f64::from(scale.adaptive_scale);
    let icon_alpha = if on_paper_chart { 0.88 } else { 0.98 };
    let apt_ident_min = if on_paper_chart { 6.8 } else { 4.5 };
    let major_ident_fade_lo = (apt_ident_min - 1.5_f64).max(2.5);
    let airport_kinds = json!([
        "match",
        ["get", "kind"],
        ["airport", "heliport", "seaplane", "site"],
        true,
        false
    ]);
    let major_filter = json!([
        "any",
        ["==", ["get", "kind"], "site"],
        [
            "all",
            ["in", ["get", "kind"], ["literal", ["airport", "seaplane"]]],
            ["<=", ["coalesce", ["get", "tier"], 2], 2]
        ]
    ]);
    let local_filter = json!([
        "all",
        ["in", ["get", "kind"], ["literal", ["airport", "seaplane"]]],
        ["==", ["get", "tier"], 3]
    ]);
    let minor_filter = json!([
        "all",
        [
            "in",
            ["get", "kind"],
            ["literal", ["airport", "heliport", "seaplane"]]
        ],
        [">=", ["coalesce", ["get", "tier"], 4], 4]
    ]);
    let ctx = LayerCtx {
        source_name,
        source_layer,
        adaptive,
        icon_alpha,
        icon_size: icon_size_expr(scale),
        airport_kinds,
    };
    let mut out = vec![airport_name_layer(&ctx)];
    for (tier, id, min_z, lo, hi, filt, pad) in [
        (
            "minor",
            "aero-airport-ident-minor",
            apt_ident_min.max(8.2),
            6.7,
            7.2,
            &minor_filter,
            2.5,
        ),
        (
            "local",
            "aero-airport-ident-local",
            apt_ident_min.max(6.5),
            5.0,
            5.5,
            &local_filter,
            2.0,
        ),
        (
            "major",
            "aero-airport-ident-major",
            apt_ident_min,
            major_ident_fade_lo,
            major_ident_fade_lo + 0.5,
            &major_filter,
            2.0,
        ),
    ] {
        out.push(make_ident_label_layer(
            &ctx,
            id,
            min_z,
            (lo, hi),
            filt.clone(),
            pad,
        ));
        let aligned_id = format!("aero-point-map-aligned-{tier}");
        let upright_id = format!("aero-point-symbol-upright-{tier}");
        let icon_min = match tier {
            "minor" => 8.2,
            "local" => 6.5,
            _ => 2.0,
        };
        let icon_fade = match tier {
            "minor" => (6.7, 7.2),
            "local" => (5.0, 5.5),
            _ => (2.5, 3.2),
        };
        out.push(make_icon_layer(
            &ctx,
            &aligned_id,
            icon_min,
            icon_fade,
            filt.clone(),
            true,
            pad,
        ));
        out.push(make_icon_layer(
            &ctx,
            &upright_id,
            icon_min,
            icon_fade,
            filt.clone(),
            false,
            pad,
        ));
    }
    out.push(runway_end_label_layer(source_name, source_layer, adaptive));
    out
}

struct LayerCtx<'a> {
    source_name: &'a str,
    source_layer: Option<&'a str>,
    adaptive: f64,
    icon_alpha: f64,
    icon_size: Value,
    airport_kinds: Value,
}

fn icon_size_expr(scale: MapSymbologyScale) -> Value {
    json!([
        "interpolate",
        ["linear"],
        ["zoom"],
        4.0,
        f64::from(scale.aero_icon_z4),
        7.0,
        f64::from(scale.aero_icon_z7),
        10.0,
        f64::from(scale.aero_icon_z10),
        13.0,
        f64::from(scale.aero_icon_z13)
    ])
}

fn airport_name_layer(ctx: &LayerCtx<'_>) -> Value {
    with_source_layer(
        json!({
            "id": "aero-airport-name-label",
            "type": "symbol",
            "source": ctx.source_name,
            "minzoom": 9.2,
            "filter": ["all", ctx.airport_kinds, ["has", "display_name"]],
            "layout": {
                "symbol-sort-key": ["coalesce", ["get", "priority"], 500],
                "text-field": ["get", "display_name"],
                "text-font": ["Noto Sans Bold"],
                "text-size": ["interpolate", ["linear"], ["zoom"], 9.2, 9.4 * ctx.adaptive, 12.5, 11.2 * ctx.adaptive],
                "text-max-width": 9.5,
                "text-justify": "center",
                "text-anchor": "top",
                "text-offset": [0, 0.85],
                "text-padding": 2.5,
                "text-rotation-alignment": "viewport",
                "text-pitch-alignment": "viewport",
                "text-allow-overlap": false,
                "text-ignore-placement": false
            },
            "paint": { "text-color": "#eef4fc", "text-halo-color": "#000000", "text-halo-width": 2.0 }
        }),
        ctx.source_layer,
    )
}

fn make_icon_layer(
    ctx: &LayerCtx<'_>,
    id: &str,
    min_zoom: f64,
    (fade_lo, fade_hi): (f64, f64),
    extra_filter: Value,
    map_aligned: bool,
    padding: f64,
) -> Value {
    let aligned_filter = if map_aligned {
        json!(["==", ["get", "map_aligned"], true])
    } else {
        json!(["!=", ["get", "map_aligned"], true])
    };
    with_source_layer(
        json!({
            "id": id,
            "type": "symbol",
            "source": ctx.source_name,
            "minzoom": min_zoom,
            "metadata": { "maplibre-rs:perspective-density": true },
            "filter": ["all", ["has", "icon_id"], aligned_filter, ["!=", ["get", "use_true_runway"], true], extra_filter],
            "layout": {
                "symbol-sort-key": ["coalesce", ["get", "priority"], 500],
                "icon-image": ["get", "icon_id"],
                "icon-size": ctx.icon_size,
                "icon-rotation-alignment": if map_aligned { "map" } else { "viewport" },
                "icon-pitch-alignment": "viewport",
                "icon-allow-overlap": false,
                "icon-ignore-placement": false,
                "icon-padding": padding
            },
            "paint": { "icon-opacity": ["interpolate", ["linear"], ["zoom"], fade_lo, 0.0, fade_hi, ctx.icon_alpha] }
        }),
        ctx.source_layer,
    )
}

fn make_ident_label_layer(
    ctx: &LayerCtx<'_>,
    id: &str,
    min_zoom: f64,
    (fade_lo, fade_hi): (f64, f64),
    extra_filter: Value,
    padding: f64,
) -> Value {
    with_source_layer(
        json!({
            "id": id,
            "type": "symbol",
            "source": ctx.source_name,
            "minzoom": min_zoom,
            "metadata": { "maplibre-rs:perspective-density": true },
            "filter": ["all", ctx.airport_kinds, extra_filter],
            "layout": {
                "symbol-sort-key": ["coalesce", ["get", "priority"], 500],
                "text-field": ["get", "ident"],
                "text-font": ["Noto Sans Bold"],
                "text-size": ["interpolate", ["linear"], ["zoom"], 4.5, 10.2 * ctx.adaptive, 9.5, 12.0 * ctx.adaptive, 13.0, 13.5 * ctx.adaptive],
                "text-anchor": "bottom",
                "text-offset": [0, -0.95],
                "text-padding": padding,
                "text-rotation-alignment": "viewport",
                "text-pitch-alignment": "viewport",
                "text-allow-overlap": false,
                "text-ignore-placement": false
            },
            "paint": {
                "text-color": "#ffffff",
                "text-halo-color": "#000000",
                "text-halo-width": 2.0,
                "text-opacity": ["interpolate", ["linear"], ["zoom"], fade_lo, 0.0, fade_hi, 1.0]
            }
        }),
        ctx.source_layer,
    )
}

fn runway_end_label_layer(source_name: &str, source_layer: Option<&str>, adaptive: f64) -> Value {
    with_source_layer(
        json!({
            "id": "aero-runway-end-label",
            "type": "symbol",
            "source": source_name,
            "minzoom": 12.0,
            "filter": ["==", ["get", "kind"], "iac_runway_end"],
            "layout": {
                "text-field": ["get", "desig"],
                "text-font": ["Noto Sans Bold"],
                "text-size": ["interpolate", ["linear"], ["zoom"], 12.0, 10.5 * adaptive, 14.0, 12.5 * adaptive],
                "text-anchor": "center",
                "text-rotation-alignment": "viewport",
                "text-pitch-alignment": "viewport",
                "text-allow-overlap": true,
                "text-ignore-placement": true
            },
            "paint": { "text-color": "#ffffff", "text-halo-color": "#000000", "text-halo-width": 2.0 }
        }),
        source_layer,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_iac_runways_and_stratified_airport_layers() {
        let layers = build_aero_nav_style_layers(
            "efb-aero-points",
            None,
            false,
            MapSymbologyScale::default(),
        );
        let ids: Vec<&str> = layers
            .iter()
            .filter_map(|v| v.get("id").and_then(Value::as_str))
            .collect();
        assert!(ids.contains(&"aero-iac-runway-casing"));
        assert!(ids.contains(&"aero-iac-runway-line"));
        assert!(ids.contains(&"aero-point-map-aligned-major"));
        assert!(ids.contains(&"aero-airport-ident-major"));
        assert!(ids.contains(&"aero-runway-end-label"));
    }
}
