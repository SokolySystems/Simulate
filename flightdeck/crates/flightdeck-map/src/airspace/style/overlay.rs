//! The selected sector and inline EFB overlays share the same faces and limits.

use super::volumes::{
    Shell, base, base_datum, class, closed_top, floating, min_agl, open_top, top, top_datum,
};
use serde_json::{Value, json};

/// Draw a selected FlightDeck sector, keeping lateral-only boundaries on the ground.
#[must_use]
pub fn inspected_airspace_layers(source: &str) -> Vec<Value> {
    let color = json!([
        "match",
        class(),
        "B",
        "#0088ff",
        "C",
        "#c026d3",
        "D",
        "#0ea5e9",
        "E",
        "#22c55e",
        ["P", "R", "TFR"],
        "#ef4444",
        "ADIZ",
        "#d946ef",
        ["SFRA", "FRZ"],
        "#f43f5e",
        ["FIR", "ARTCC"],
        "#14b8a6",
        "UIR",
        "#818cf8",
        ["MOA", "W", "A"],
        "#f97316",
        "#38bdf8"
    ]);
    let mut layers = vec![
        json!({"id":"inspected-airspace-fill","type":"fill","source":source,
            "paint":{"fill-color":color,"fill-opacity":0.16}}),
        outline(
            "inspected-airspace-outline-casing",
            source,
            &json!("#070d16"),
            6.0,
            0.65,
        ),
        outline("inspected-airspace-outline", source, &color, 3.4, 0.92),
    ];
    layers.extend(overlay_shell(source, "inspected-airspace", &color, true));
    layers
}

/// Briefing TFRs and UAS areas share sector geometry and open-wall fading in synthetic vision.
#[must_use]
pub fn briefing_volume_layers(source: &str) -> Vec<Value> {
    let selected = json!(["==", ["get", "selected"], true]);
    let shell = Shell {
        id: "briefing-volume",
        source,
        tiled: false,
        filter: json!([
            "all",
            ["==", ["geometry-type"], "Polygon"],
            ["==", ["get", "volume"], true]
        ]),
        color: json!([
            "case",
            selected,
            "#00ffff",
            [
                "match",
                ["get", "severity"],
                "warning",
                "#ff453a",
                "caution",
                "#ffb020",
                "#8c99ad"
            ]
        ]),
        opacity: json!(["case", selected, 0.45, 0.32]),
    };
    let mut layers = shell.layers(false, true);
    for layer in &mut layers {
        if let Some(obj) = layer.as_object_mut() {
            obj.insert("layout".into(), json!({"visibility":"none"}));
        }
    }
    layers
}

/// Simulator EFB GeoJSON may contain either altitude-tagged polygons or outlines only.
#[must_use]
pub fn airspace_geojson_layers(source: &str) -> Vec<Value> {
    let mut layers = vec![outline(
        "efb-airspace-line",
        source,
        &json!("#60a5fa"),
        1.6,
        0.85,
    )];
    layers.extend(overlay_shell(
        source,
        "efb-airspace",
        &super::volume_color(),
        false,
    ));
    layers
}

fn outline(id: &str, source: &str, color: &Value, width: f64, opacity: f64) -> Value {
    json!({
        "id":id,"type":"line","source":source,
        "metadata":{"maplibre-rs:terrain-structure":"overlay"},
        "layout":{"line-cap":"round","line-join":"round"},
        "paint":{"line-color":color,"line-width":width,"line-opacity":opacity}
    })
}

fn overlay_shell(source: &str, prefix: &str, color: &Value, selected: bool) -> Vec<Value> {
    let filter = json!([
        "all",
        ["any", open_top(), [">", top(), 0]],
        [
            "!",
            [
                "match",
                class(),
                ["ADIZ", "FIR", "UIR", "ARTCC"],
                true,
                false
            ]
        ]
    ]);
    let shell = Shell {
        id: &format!("{prefix}-volume"),
        source,
        tiled: false,
        color: color.clone(),
        filter: filter.clone(),
        opacity: if selected {
            json!(0.36)
        } else {
            super::volume_opacity(false, false)
        },
    };
    let mut layers = shell.layers(true, true);
    for floor in [true, false] {
        let (role, predicate, elevation, datum, width, opacity) = if floor {
            (
                "floor",
                json!(["coalesce", ["get", "has_floor_rim"], floating()]),
                base(),
                base_datum(),
                3.6,
                0.96,
            )
        } else {
            ("ceiling", closed_top(), top(), top_datum(), 4.0, 0.98)
        };
        layers.push(json!({
            "id":format!("{prefix}-rim-{role}"),"type":"line","source":source,
            "filter":["all",filter,predicate],
            "layout":{"line-cap":"round","line-join":"round"},
            "paint":{"line-elevation":elevation,"line-elevation-datum":datum,
                "line-elevation-min-agl":min_agl(!floor),
                "line-color":color,"line-width":if selected {width} else {2.15},
                "line-opacity":if selected {opacity} else {0.9}}
        }));
    }
    layers
}
