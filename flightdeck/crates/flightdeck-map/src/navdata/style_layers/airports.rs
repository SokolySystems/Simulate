//! Pre-crossover and high-zoom circular detail symbol layers synchronized with IAC runways.

use serde_json::{Value, json};

use super::super::style_preset::AirportSymbologyStyle;
use super::symbols::LayerCtx;
use super::with_source_layer;

/// Appends mutually-exclusive pre-crossover paved airport icon layers `[2.0, Z_k)` per tier.
pub(super) fn append_pre_crossover_layers(
    ctx: &LayerCtx<'_>,
    crossover_zooms: &[f64; 5],
    out: &mut Vec<Value>,
) {
    for (tier_idx, &cross_z) in crossover_zooms.iter().enumerate() {
        out.push(make_pre_crossover_layer(ctx, tier_idx, cross_z, false));
        out.push(make_pre_crossover_layer(ctx, tier_idx, cross_z, true));
    }
}

/// Builds the horizon distant-fallback layer for non-tiered true-runway airports (`maxzoom = Z_0`).
pub(super) fn distant_fallback_layer(
    ctx: &LayerCtx<'_>,
    airport_style: &AirportSymbologyStyle,
) -> Value {
    let cutoff = airport_style.crossover_zooms.first().copied().unwrap_or(8.5);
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
                "icon-padding": 0.5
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

/// Builds the circular ARP airport icon layer fading in smoothly alongside terminals (`[fade_start, ∞)`).
pub(super) fn detail_symbol_layer(
    ctx: &LayerCtx<'_>,
    airport_style: &AirportSymbologyStyle,
) -> Option<Value> {
    if !airport_style.show_detail_arp_circle {
        return None;
    }
    let fade_lo = airport_style.terminal_circle_fade_start;
    let fade_hi = airport_style.terminal_circle_fade_end;
    Some(with_source_layer(
        json!({
            "id": "aero-airport-detail-symbol",
            "type": "symbol",
            "source": ctx.source_name,
            "minzoom": fade_lo,
            "filter": ["all", ["has", "detail_icon_id"], ["has", "rwy_tier"]],
            "layout": {
                "symbol-sort-key": ["coalesce", ["get", "priority"], 500],
                "icon-image": ["get", "detail_icon_id"],
                "icon-size": ctx.icon_size,
                "icon-rotation-alignment": "viewport",
                "icon-pitch-alignment": "viewport",
                "icon-allow-overlap": true,
                "icon-ignore-placement": false,
                "icon-padding": 1.0
            },
            "paint": {
                "icon-opacity": [
                    "interpolate", ["linear"], ["zoom"],
                    fade_lo, 0.0,
                    fade_hi, ctx.icon_alpha
                ]
            }
        }),
        ctx.source_layer,
    ))
}

fn make_pre_crossover_layer(
    ctx: &LayerCtx<'_>,
    tier_idx: usize,
    cross_z: f64,
    map_aligned: bool,
) -> Value {
    let aligned_filter = if map_aligned {
        json!(["==", ["get", "map_aligned"], true])
    } else {
        json!(["!=", ["get", "map_aligned"], true])
    };
    let kind_slug = if map_aligned { "aligned" } else { "upright" };
    with_source_layer(
        json!({
            "id": format!("aero-airport-pre-{kind_slug}-t{tier_idx}"),
            "type": "symbol",
            "source": ctx.source_name,
            "minzoom": 2.0,
            "maxzoom": cross_z,
            "filter": ["all", ["has", "icon_id"], aligned_filter, ["==", ["get", "rwy_tier"], tier_idx]],
            "layout": {
                "symbol-sort-key": ["coalesce", ["get", "priority"], 500],
                "icon-image": ["get", "icon_id"],
                "icon-size": ctx.icon_size,
                "icon-rotation-alignment": if map_aligned { "map" } else { "viewport" },
                "icon-pitch-alignment": "viewport",
                "icon-allow-overlap": false,
                "icon-ignore-placement": false,
                "icon-padding": 0.5
            },
            "paint": { "icon-opacity": ["interpolate", ["linear"], ["zoom"], 2.5, 0.0, 3.2, ctx.icon_alpha] }
        }),
        ctx.source_layer,
    )
}
