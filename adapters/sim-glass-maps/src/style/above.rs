//! The moving map.

use serde_json::{Value, json};
use sim_glass::MapDetail;

use super::{GROUND_PLAN, Layer, TERRAIN, airport, by_zoom, class_in, ground_sources};
use crate::MapSources;
use crate::palette::{self, Paint};

/// The style of a map from above showing `detail`.
///
/// Every part of `detail` keeps its layers, hidden when switched off, so that a switch
/// thrown shows at once from the tiles already at hand.
pub(super) fn document(detail: MapDetail, sources: &MapSources, vectors: bool) -> Value {
    let vectors = vectors && sources.endpoints.vector_tilejson.is_some();
    let paint = palette::from_above(&detail);
    let mut layers = relief(paint, detail, vectors);
    if vectors {
        layers.extend(water(paint, detail.water));
        layers.extend(airport::ground(paint, detail.airport_surface));
        layers.extend(roads(paint, detail.roads));
        layers.extend(borders(paint, detail.borders));
        layers.extend(airport::runways(detail.airport_surface));
    }
    let mut style = json!({
        "version": 8,
        "name": "glass moving map",
        "projection": { "type": "mercator" },
        "sources": ground_sources(sources, vectors),
    });
    if let Some(style) = style.as_object_mut() {
        if let Some(glyphs) = sources.glyphs.as_ref().filter(|_| vectors) {
            style.insert("glyphs".to_owned(), json!(glyphs));
            layers.extend(airport::names(detail.airport_surface));
            layers.extend(towns(paint, detail.places));
        }
        style.insert("layers".to_owned(), Value::Array(layers));
    }
    style
}

fn relief(paint: &Paint, detail: MapDetail, vectors: bool) -> Vec<Value> {
    let visibility = if detail.topography { "visible" } else { "none" };
    let [sunlit, shaded] = paint.slopes;
    let by_height = palette::heights_from_above(paint, detail.water && !vectors);
    vec![
        json!({
            "id": "ground", "type": "background",
            "paint": { "background-color": paint.ground }
        }),
        json!({
            "id": "heights", "type": "color-relief", "source": TERRAIN,
            "layout": { "visibility": visibility },
            "paint": { "color-relief-color": by_height }
        }),
        json!({
            "id": "slopes", "type": "hillshade", "source": TERRAIN,
            "layout": { "visibility": visibility },
            "paint": {
                "hillshade-exaggeration": by_zoom(&[(5.0, 0.3), (9.0, 0.42), (13.0, 0.3)]),
                "hillshade-shadow-color": shaded,
                "hillshade-highlight-color": sunlit,
                "hillshade-accent-color": "#0c120c"
            }
        }),
    ]
}

fn water(paint: &Paint, shown: bool) -> [Value; 2] {
    [
        Layer::fill("water", "water", paint.water).shown(shown),
        Layer::line(
            "rivers",
            "waterway",
            paint.water,
            &[(8.0, 0.5), (12.0, 1.2), (16.0, 3.0)],
        )
        .only(class_in(&["river", "canal"]))
        .past_zoom(8.0)
        .shown(shown),
    ]
}

fn roads(paint: &Paint, shown: bool) -> [Value; 5] {
    let [railway, street, secondary, main, motorway] = paint.roads;
    let road = |id: &str, classes: &[&str], colour: &str, from: f64, widths: &[(f64, f64)]| {
        Layer::line(id, "transportation", colour, widths)
            .only(class_in(classes))
            .past_zoom(from)
            .shown(shown)
    };
    [
        road(
            "railways",
            &["rail"],
            railway,
            9.0,
            &[(9.0, 0.6), (14.0, 1.2)],
        ),
        road(
            "streets",
            &["minor", "tertiary"],
            street,
            12.0,
            &[(12.0, 0.4), (16.0, 2.0)],
        ),
        road(
            "secondary-roads",
            &["secondary"],
            secondary,
            10.0,
            &[(10.0, 0.5), (16.0, 2.4)],
        ),
        road(
            "main-roads",
            &["primary", "trunk"],
            main,
            8.0,
            &[(8.0, 0.5), (12.0, 1.0), (16.0, 2.8)],
        ),
        road(
            "motorways",
            &["motorway"],
            motorway,
            5.0,
            &[(5.0, 0.6), (9.0, 0.9), (12.0, 1.3), (16.0, 3.2)],
        ),
    ]
}

fn borders(paint: &Paint, shown: bool) -> [Value; 2] {
    let [state, nation] = paint.borders;
    let level = |id: &str, level: u8, colour: &str, widths: &[(f64, f64)]| {
        Layer::line(id, "boundary", colour, widths)
            .only(json!(["==", ["get", "admin_level"], level]))
            .shown(shown)
    };
    [
        level("state-borders", 4, state, &[(4.0, 0.7), (12.0, 1.4)]),
        level("national-borders", 2, nation, &[(2.0, 1.0), (12.0, 2.2)]),
    ]
}

fn towns(paint: &Paint, shown: bool) -> [Value; 3] {
    let [letters, halo] = paint.names;
    let kind = |id: &str, class: &str, from: f64, sizes: &[(f64, f64)]| {
        let layer = Layer {
            json: json!({
                "id": id,
                "type": "symbol",
                "source": GROUND_PLAN,
                "source-layer": "place",
                "layout": {
                    "text-field": ["coalesce", ["get", "name_en"], ["get", "name"]],
                    "text-font": ["Noto Sans Regular"],
                    "text-size": by_zoom(sizes),
                    "text-padding": 8,
                    "text-max-width": 8,
                    "symbol-sort-key": ["coalesce", ["get", "rank"], 99]
                },
                "paint": {
                    "text-color": letters,
                    "text-halo-color": halo,
                    "text-halo-width": 1.3
                }
            }),
        };
        layer.only(class_in(&[class])).past_zoom(from).shown(shown)
    };
    [
        kind("villages", "village", 10.5, &[(10.5, 11.0), (14.0, 13.0)]),
        kind("towns", "town", 8.5, &[(8.5, 11.0), (13.0, 14.0)]),
        kind(
            "cities",
            "city",
            4.5,
            &[(4.5, 11.0), (8.0, 13.0), (13.0, 16.0)],
        ),
    ]
}
