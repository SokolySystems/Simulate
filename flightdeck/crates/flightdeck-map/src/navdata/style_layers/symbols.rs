//! Stratified aeronautical symbol, navaid, magnetic rose, beacon, and label layers.

use serde_json::{Value, json};

use super::super::scale::MapSymbologyScale;
use super::super::symbology::RWY_CROSSOVER_ZOOMS;
use super::filters::{
    airport_kinds_filter, icon_size_expr, local_airport_filter, major_airport_filter,
    minor_airport_filter,
};
use super::{airports, with_source_layer};

pub(super) struct LayerCtx<'a> {
    pub(super) source_name: &'a str,
    pub(super) source_layer: Option<&'a str>,
    pub(super) adaptive: f64,
    pub(super) icon_alpha: f64,
    pub(super) icon_size: Value,
    pub(super) airport_kinds: Value,
}

/// Builds stratified aeronautical symbol, navaid, magnetic rose, fix, and label layers.
pub(super) fn build_stratified_symbol_layers(
    source_name: &str,
    source_layer: Option<&str>,
    on_paper_chart: bool,
    scale: MapSymbologyScale,
) -> Vec<Value> {
    let adaptive = f64::from(scale.adaptive_scale);
    let icon_alpha = if on_paper_chart { 0.88 } else { 0.98 };
    let apt_ident_min = if on_paper_chart { 6.2 } else { 4.5 };
    let major_ident_fade_lo = (apt_ident_min - 1.5_f64).max(2.5);
    let local_min = if on_paper_chart { 6.8 } else { 6.5 };
    let minor_min = 8.2;
    let ctx = LayerCtx {
        source_name,
        source_layer,
        adaptive,
        icon_alpha,
        icon_size: icon_size_expr(scale),
        airport_kinds: airport_kinds_filter(),
    };
    let mut out = Vec::new();
    if !on_paper_chart {
        out.push(mag_rose_layer(source_name, source_layer, adaptive));
    }
    out.push(airport_name_layer(&ctx));
    out.push(navaid_fix_label_layer(&ctx, on_paper_chart));
    out.push(point_fixes_layer(&ctx));
    out.push(point_navaids_layer(&ctx));
    out.push(distant_fallback_layer(&ctx));
    out.push(airports::detail_symbol_layer(&ctx));
    airports::append_pre_crossover_layers(&ctx, &mut out);
    append_airport_tier_layers(
        &ctx,
        apt_ident_min,
        major_ident_fade_lo,
        local_min,
        minor_min,
        &mut out,
    );
    out.push(runway_end_label_layer(source_name, source_layer, adaptive));
    out
}

/// Builds rotating airport beacon star and `BCN` label layers (`minzoom: 10.5`).
/// Places the star icon after the `BCN` label with overlap enabled so surrounding text
/// or the `BCN` caption never hides the beacon star symbol.
pub(super) fn build_beacon_layers(
    source_name: &str,
    on_paper_chart: bool,
    scale: MapSymbologyScale,
) -> Vec<Value> {
    let adaptive = f64::from(scale.adaptive_scale);
    let min_scale = adaptive.max(1.0);
    let mid_scale = (1.08 * adaptive).max(1.08);
    let max_scale = (1.24 * adaptive).max(1.24);
    let max_alpha = if on_paper_chart { 0.92 } else { 0.98 };
    vec![
        json!({
            "id": "aero-airport-beacon-label",
            "type": "symbol",
            "source": source_name,
            "minzoom": 13.0,
            "metadata": { "maplibre-rs:perspective-density": true },
            "layout": {
                "symbol-sort-key": ["coalesce", ["get", "priority"], 500],
                "text-field": "BCN",
                "text-font": ["Noto Sans Bold"],
                "text-size": 9.5 * adaptive,
                "text-anchor": "top",
                "text-offset": [0, 0.85],
                "text-rotation-alignment": "viewport",
                "text-pitch-alignment": "viewport",
                "text-allow-overlap": false,
                "text-ignore-placement": true
            },
            "paint": {
                "text-color": "#7cc4ff",
                "text-halo-color": "#000000",
                "text-halo-width": 1.8
            }
        }),
        json!({
            "id": "aero-airport-beacon-physical",
            "type": "symbol",
            "source": source_name,
            "minzoom": 10.5,
            "metadata": { "maplibre-rs:perspective-density": true },
            "layout": {
                "symbol-sort-key": ["coalesce", ["get", "priority"], 500],
                "icon-image": ["get", "icon_id"],
                "icon-size": [
                    "interpolate", ["linear"], ["zoom"],
                    10.5, min_scale,
                    13.0, mid_scale,
                    15.0, max_scale
                ],
                "icon-rotation-alignment": "viewport",
                "icon-pitch-alignment": "viewport",
                "icon-allow-overlap": true,
                "icon-ignore-placement": true,
                "icon-padding": 2.0
            },
            "paint": {
                "icon-opacity": [
                    "interpolate", ["linear"], ["zoom"],
                    9.5, 0.0,
                    10.6, max_alpha
                ]
            }
        }),
    ]
}

fn append_airport_tier_layers(
    ctx: &LayerCtx<'_>,
    apt_ident_min: f64,
    major_ident_fade_lo: f64,
    local_min: f64,
    minor_min: f64,
    out: &mut Vec<Value>,
) {
    let major = major_airport_filter();
    let local = local_airport_filter();
    let minor = minor_airport_filter();
    let tiers = [
        (
            "minor",
            "aero-airport-ident-minor",
            minor_min,
            (6.7, 7.2),
            &minor,
            2.5,
            minor_min,
            (6.7, 7.2),
        ),
        (
            "local",
            "aero-airport-ident-local",
            local_min,
            (5.0, 5.5),
            &local,
            2.0,
            local_min,
            (5.0, 5.5),
        ),
        (
            "major",
            "aero-airport-ident-major",
            apt_ident_min,
            (major_ident_fade_lo, major_ident_fade_lo + 0.5),
            &major,
            2.0,
            2.0,
            (2.5, 3.2),
        ),
    ];
    for (tier, ident_id, ident_min, ident_fade, filt, pad, icon_min, icon_fade) in tiers {
        out.push(make_ident_label_layer(
            ctx,
            ident_id,
            ident_min,
            ident_fade,
            filt.clone(),
            pad,
        ));
        out.push(make_icon_layer(
            ctx,
            &format!("aero-point-symbol-upright-{tier}"),
            icon_min,
            icon_fade,
            filt.clone(),
            false,
            1.0,
        ));
        out.push(make_icon_layer(
            ctx,
            &format!("aero-point-map-aligned-{tier}"),
            icon_min,
            icon_fade,
            filt.clone(),
            true,
            1.0,
        ));
    }
}

fn mag_rose_layer(source_name: &str, source_layer: Option<&str>, adaptive: f64) -> Value {
    with_source_layer(
        json!({
            "id": "aero-navaid-mag-rose",
            "type": "symbol",
            "source": source_name,
            "minzoom": 8.0,
            "metadata": { "maplibre-rs:perspective-density": true },
            "filter": ["==", ["get", "has_mag_rose"], true],
            "layout": {
                "icon-image": "aero:nav_mag_rose",
                "icon-rotate": ["get", "mag_var_deg"],
                "icon-rotation-alignment": "map",
                "icon-pitch-alignment": "map",
                "icon-size": [
                    "interpolate", ["linear"], ["zoom"],
                    7.5, 0.72 * adaptive,
                    10.5, 0.95 * adaptive,
                    13.0, 1.10 * adaptive
                ],
                "icon-allow-overlap": true,
                "icon-ignore-placement": true
            },
            "paint": {
                "icon-opacity": ["interpolate", ["linear"], ["zoom"], 7.5, 0.0, 8.2, 0.48]
            }
        }),
        source_layer,
    )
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

fn navaid_fix_label_layer(ctx: &LayerCtx<'_>, on_paper_chart: bool) -> Value {
    let non_label_kinds = json!([
        "match",
        ["get", "kind"],
        [
            "airport",
            "heliport",
            "seaplane",
            "iac_runway_line",
            "iac_runway_poly",
            "iac_runway_end"
        ],
        true,
        false
    ]);
    let color = json!([
        "match",
        ["get", "kind"],
        ["vor", "vortac", "vor_dme", "tacan", "dme"],
        "#7cc4ff",
        ["ndb", "ndb_dme", "vfr"],
        "#ff8cd4",
        "site",
        "#ffffff",
        "#e8f1fa"
    ]);
    with_source_layer(
        json!({
            "id": "aero-navaid-fix-label",
            "type": "symbol",
            "source": ctx.source_name,
            "minzoom": if on_paper_chart { 8.0 } else { 5.8 },
            "filter": ["all", ["has", "ident"], ["!", non_label_kinds]],
            "layout": {
                "symbol-sort-key": ["coalesce", ["get", "priority"], 500],
                "text-field": ["coalesce", ["get", "tag_label"], ["get", "ident"]],
                "text-font": ["Noto Sans Bold"],
                "text-size": 10.2 * ctx.adaptive,
                "text-anchor": "top",
                "text-offset": [0, 0.9],
                "text-padding": 2.0,
                "text-rotation-alignment": "viewport",
                "text-pitch-alignment": "viewport",
                "text-allow-overlap": false,
                "text-ignore-placement": false
            },
            "paint": { "text-color": color, "text-halo-color": "#000000", "text-halo-width": 1.8 }
        }),
        ctx.source_layer,
    )
}

fn point_fixes_layer(ctx: &LayerCtx<'_>) -> Value {
    let fix_filter = json!(["in", ["get", "kind"], ["literal", ["fix", "vfr"]]]);
    make_icon_layer(
        ctx,
        "aero-point-fixes",
        8.0,
        (6.5, 7.0),
        fix_filter,
        false,
        2.0,
    )
}

fn point_navaids_layer(ctx: &LayerCtx<'_>) -> Value {
    let nav_filter = json!([
        "in",
        ["get", "kind"],
        [
            "literal",
            ["vor", "vortac", "vor_dme", "tacan", "dme", "ndb", "ndb_dme"]
        ]
    ]);
    make_icon_layer(
        ctx,
        "aero-point-navaids",
        5.5,
        (4.0, 4.5),
        nav_filter,
        false,
        2.5,
    )
}

fn distant_fallback_layer(ctx: &LayerCtx<'_>) -> Value {
    let cutoff = RWY_CROSSOVER_ZOOMS.first().copied().unwrap_or(8.5);
    with_source_layer(
        json!({
            "id": "aero-point-distant-fallback",
            "type": "symbol",
            "source": ctx.source_name,
            "minzoom": 2.0,
            "maxzoom": cutoff,
            "metadata": { "maplibre-rs:perspective-density": true },
            "filter": ["all", ["has", "icon_id"], ["==", ["get", "use_true_runway"], true], ["!", ["has", "rwy_tier"]]],
            "layout": {
                "symbol-sort-key": ["coalesce", ["get", "priority"], 500],
                "icon-image": ["get", "icon_id"],
                "icon-size": ctx.icon_size,
                "icon-rotation-alignment": "map",
                "icon-pitch-alignment": "viewport",
                "icon-allow-overlap": false,
                "icon-ignore-placement": false,
                "icon-padding": 1.0
            },
            "paint": {
                "icon-opacity": [
                    "interpolate", ["linear"], ["zoom"],
                    8.1, ctx.icon_alpha,
                    cutoff, 0.0
                ]
            }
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
            "filter": ["all", ["has", "icon_id"], aligned_filter, ["!", ["has", "rwy_tier"]], extra_filter],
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
            "maxzoom": 14.5,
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
            "paint": {
                "text-color": "#ffffff",
                "text-halo-color": "#000000",
                "text-halo-width": 2.0,
                "text-opacity": ["interpolate", ["linear"], ["zoom"], 12.0, 0.95, 13.6, 0.95, 14.3, 0.0]
            }
        }),
        source_layer,
    )
}
