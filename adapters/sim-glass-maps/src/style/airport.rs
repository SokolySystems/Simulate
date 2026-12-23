//! Pavement and buildings of airports.

use serde_json::{Value, json};

use super::{GROUND_PLAN, Layer, by_zoom, class_in};

const APRON: &str = "#4b5058";
const TAXIWAY: &str = "#6a7079";
const RUNWAY: &str = "#c9ccd0";
const RUNWAY_AHEAD: &str = "#6d7075";
const RUNWAY_EDGE_AHEAD: &str = "#f2f2f2";

/// Width in pixels at each zoom of a strip `metres` wide in the middle latitudes, where the
/// tiles hold only its centreline.
fn strip(metres: f64) -> Value {
    // A pixel spans 60 km at zoom 0 there; doubling with each zoom, so must the width.
    let at = |zoom: f64| (metres * zoom.exp2() / 60_000.0).max(0.8);
    json!([
        "interpolate",
        ["exponential", 2],
        ["zoom"],
        10,
        at(10.0),
        12,
        at(12.0),
        14,
        at(14.0),
        18,
        at(18.0)
    ])
}

fn areas(classes: &[&str]) -> Value {
    json!([
        "all",
        ["==", ["geometry-type"], "Polygon"],
        class_in(classes)
    ])
}

fn lines(classes: &[&str]) -> Value {
    json!([
        "all",
        ["==", ["geometry-type"], "LineString"],
        class_in(classes)
    ])
}

fn strips(id: &str, class: &str, colour: &str, metres: f64) -> Layer {
    Layer::new(
        id,
        "line",
        "aeroway",
        json!({ "line-color": colour, "line-width": strip(metres) }),
    )
    .only(lines(&[class]))
}

/// The airport's ground, aprons, taxiways and buildings, from above.
pub(super) fn ground(shown: bool) -> [Value; 5] {
    [
        Layer::fill("airport-ground", "aeroway", "#26301f")
            .only(areas(&["aerodrome"]))
            .past_zoom(10.0)
            .shown(shown),
        Layer::fill("aprons", "aeroway", APRON)
            .only(areas(&["apron", "helipad"]))
            .past_zoom(11.0)
            .shown(shown),
        Layer::fill("taxiway-areas", "aeroway", TAXIWAY)
            .only(areas(&["taxiway"]))
            .past_zoom(11.0)
            .shown(shown),
        strips("taxiways", "taxiway", TAXIWAY, 20.0)
            .past_zoom(11.5)
            .shown(shown),
        Layer::fill("buildings", "building", "#3a3f45")
            .past_zoom(13.5)
            .shown(shown),
    ]
}

/// The runways, over the roads that pass beneath them, from above.
pub(super) fn runways(shown: bool) -> [Value; 2] {
    [
        Layer::fill("runway-areas", "aeroway", RUNWAY)
            .only(areas(&["runway"]))
            .past_zoom(10.0)
            .shown(shown),
        strips("runways", "runway", RUNWAY, 45.0)
            .past_zoom(10.0)
            .shown(shown),
    ]
}

/// The letters of the taxiways, from above.
pub(super) fn names(shown: bool) -> [Value; 1] {
    [Layer {
        json: json!({
            "id": "taxiway-names",
            "type": "symbol",
            "source": GROUND_PLAN,
            "source-layer": "aeroway",
            "layout": {
                "symbol-placement": "line-center",
                "text-rotation-alignment": "viewport",
                "text-field": ["get", "ref"],
                "text-font": ["Noto Sans Bold"],
                "text-size": by_zoom(&[(14.0, 10.0), (17.0, 14.0)]),
                "text-padding": 12
            },
            "paint": {
                "text-color": "#f3d64a",
                "text-halo-color": "#0b0f0b",
                "text-halo-width": 1.5
            }
        }),
    }
    .only(lines(&["taxiway"]))
    .past_zoom(14.0)
    .shown(shown)]
}

/// The pavement seen through the windscreen: runways edged in white, so that they stand out
/// from far, and the taxiways between them.
pub(super) fn ahead() -> [Value; 5] {
    [
        Layer::fill("aprons", "aeroway", APRON)
            .only(areas(&["apron", "taxiway"]))
            .past_zoom(12.0)
            .shown(true),
        strips("taxiways", "taxiway", APRON, 20.0)
            .past_zoom(12.0)
            .shown(true),
        Layer::fill("runway-areas", "aeroway", RUNWAY_AHEAD)
            .only(areas(&["runway"]))
            .shown(true),
        strips("runway-edges", "runway", RUNWAY_EDGE_AHEAD, 60.0).shown(true),
        strips("runways", "runway", RUNWAY_AHEAD, 45.0).shown(true),
    ]
}
