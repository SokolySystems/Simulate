//! Pre-crossover and high-zoom circular detail symbol layers synchronized with IAC runways.

use serde_json::{Value, json};

use super::super::symbology::{RWY_CROSSOVER_ZOOMS, RWY_DETAIL_ZOOM};
use super::symbols::LayerCtx;
use super::with_source_layer;

/// Appends mutually-exclusive pre-crossover paved airport icon layers `[2.0, Z_k)` per tier.
pub(super) fn append_pre_crossover_layers(ctx: &LayerCtx<'_>, out: &mut Vec<Value>) {
    for (tier_idx, &cross_z) in RWY_CROSSOVER_ZOOMS.iter().enumerate() {
        out.push(make_pre_crossover_layer(ctx, tier_idx, cross_z, false));
        out.push(make_pre_crossover_layer(ctx, tier_idx, cross_z, true));
    }
}

/// Builds the circular ARP airport icon layer shown once runway detail casing turns off (`>= Z_detail`).
pub(super) fn detail_symbol_layer(ctx: &LayerCtx<'_>) -> Value {
    with_source_layer(
        json!({
            "id": "aero-airport-detail-symbol",
            "type": "symbol",
            "source": ctx.source_name,
            "minzoom": RWY_DETAIL_ZOOM,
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
            "paint": { "icon-opacity": ctx.icon_alpha }
        }),
        ctx.source_layer,
    )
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
                "icon-padding": 1.0
            },
            "paint": { "icon-opacity": ["interpolate", ["linear"], ["zoom"], 2.5, 0.0, 3.2, ctx.icon_alpha] }
        }),
        ctx.source_layer,
    )
}
