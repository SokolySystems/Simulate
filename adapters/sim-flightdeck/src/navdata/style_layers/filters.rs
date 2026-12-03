//! Shared MapLibre filter and scale expressions for stratified aeronautical layers.

use serde_json::{Value, json};

use super::super::scale::MapSymbologyScale;

pub(super) fn airport_kinds_filter() -> Value {
    json!([
        "match",
        ["get", "kind"],
        ["airport", "heliport", "seaplane", "site"],
        true,
        false
    ])
}

pub(super) fn major_airport_filter() -> Value {
    json!([
        "any",
        ["==", ["get", "kind"], "site"],
        [
            "all",
            ["in", ["get", "kind"], ["literal", ["airport", "seaplane"]]],
            ["<=", ["coalesce", ["get", "tier"], 2], 2]
        ]
    ])
}

pub(super) fn local_airport_filter() -> Value {
    json!([
        "all",
        ["in", ["get", "kind"], ["literal", ["airport", "seaplane"]]],
        ["==", ["get", "tier"], 3]
    ])
}

pub(super) fn minor_airport_filter() -> Value {
    json!([
        "all",
        [
            "in",
            ["get", "kind"],
            ["literal", ["airport", "heliport", "seaplane"]]
        ],
        [">=", ["coalesce", ["get", "tier"], 4], 4]
    ])
}

pub(super) fn icon_size_expr(scale: MapSymbologyScale) -> Value {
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
