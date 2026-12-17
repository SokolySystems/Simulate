//! Geographic shell placement shared by tiled volumes and picked GeoJSON.

use serde_json::{Value, json};

/// Transparent end of an open wall, in metres. Never a sector limit or a rim.
const OPEN_WALL_END_M: f64 = 100_000.0;

pub(super) fn class() -> Value {
    json!(["coalesce", ["get", "class"], ["get", "class_code"], ""])
}

pub(super) fn source_datum(upper: bool) -> Value {
    let side = if upper { "upper" } else { "lower" };
    json!([
        "coalesce",
        ["get", format!("source_{side}_datum")],
        ["get", format!("{side}_datum")],
        "msl"
    ])
}

pub(super) fn open_top() -> Value {
    json!([
        "any",
        [
            "match",
            source_datum(true),
            ["unl", "unlimited", "unltd", "UNL", "UNLIMITED", "UNLTD"],
            true,
            false
        ],
        ["==", ["get", "upper_unlimited"], true]
    ])
}

pub(super) fn base() -> Value {
    json!([
        "coalesce",
        ["get", "lower_m"],
        ["*", ["get", "lower_ft"], 0.3048],
        0
    ])
}

pub(super) fn clearance_ft(upper: bool) -> &'static str {
    if upper {
        "upper_min_agl_ft"
    } else {
        "lower_min_agl_ft"
    }
}

pub(super) fn min_agl(upper: bool) -> Value {
    let key = clearance_ft(upper);
    json!(["case", ["has", key], ["*", ["get", key], 0.3048], -1])
}

pub(super) fn base_datum() -> Value {
    placement(source_datum(false))
}

fn placement(datum: Value) -> Value {
    json!(["match", datum, ["sfc", "agl"], "agl", "msl"])
}

fn transition() -> Value {
    json!([
        "all",
        ["==", class(), "E"],
        ["==", ["get", "display_upper_datum"], "agl"],
        ["has", "display_upper_m"]
    ])
}

/// A Class E transition has an intentional chart step. Outside such a step
/// neither "and above" nor an absent limit justifies a roof at a nominal height.
fn floor_only() -> Value {
    let descriptor = json!([
        "coalesce",
        ["get", "sector_upper_descriptor"],
        source_datum(true)
    ]);
    json!([
        "any",
        ["==", descriptor, "unspecified"],
        [
            "all",
            ["match", descriptor, ["AA", "aa"], true, false],
            ["!", transition()]
        ]
    ])
}

pub(super) fn closed_top() -> Value {
    json!([
        "all",
        ["!", open_top()],
        ["!", floor_only()],
        ["any", ["has", "upper_m"], ["has", "upper_ft"], transition()]
    ])
}

pub(super) fn top() -> Value {
    // An AGL transition step is an intentional chart surface. Only the top of
    // this slab can place its walls. A sector may span many more slabs.
    json!([
        "case",
        transition(),
        ["get", "display_upper_m"],
        [
            "coalesce",
            ["get", "upper_m"],
            ["*", ["get", "upper_ft"], 0.3048]
        ]
    ])
}

pub(super) fn top_datum() -> Value {
    json!(["case", transition(), "agl", placement(source_datum(true))])
}

pub(super) fn floating() -> Value {
    json!(["all", ["!=", source_datum(false), "sfc"], [">", base(), 0]])
}

pub(super) fn part() -> Value {
    json!(["coalesce", ["get", "part"], "full"])
}

pub(super) struct Shell<'a> {
    pub(super) id: &'a str,
    pub(super) source: &'a str,
    pub(super) tiled: bool,
    pub(super) filter: Value,
    pub(super) color: Value,
    pub(super) opacity: Value,
}

impl Shell<'_> {
    fn layer(&self, suffix: &str, predicate: Value, part: Value, profile: Option<&str>) -> Value {
        let fade = profile == Some("fade-top");
        let height = if fade { json!(OPEN_WALL_END_M) } else { top() };
        let datum = if fade { json!("msl") } else { top_datum() };
        let mut paint = json!({
            "fill-extrusion-translucent":true, "fill-extrusion-vertical-gradient":true,
            "fill-extrusion-part":part, "fill-extrusion-base":base(), "fill-extrusion-height":height,
            "fill-extrusion-base-datum":base_datum(),"fill-extrusion-height-datum":datum,
            "fill-extrusion-base-min-agl":min_agl(false),"fill-extrusion-height-min-agl":min_agl(true),
            "fill-extrusion-color":self.color,"fill-extrusion-opacity":self.opacity,
        });
        if let Some(mode) = profile
            && let Some(obj) = paint.as_object_mut()
        {
            obj.insert("fill-extrusion-translucent-profile".into(), json!(mode));
        }
        let mut layer = json!({
            "id":format!("{}{suffix}",self.id),"source":self.source,"type":"fill-extrusion",
            "filter":["all",self.filter,predicate],"paint":paint,
        });
        if self.tiled
            && let Some(obj) = layer.as_object_mut()
        {
            obj.insert("source-layer".into(), json!("airspace"));
        }
        layer
    }

    pub(super) fn layers(&self, include_b: bool, include_open: bool) -> Vec<Value> {
        let finite = closed_top();
        let b = json!(["==", class(), "B"]);
        let floor = json!([
            "all",
            floor_only(),
            ["match", part(), ["floor", "full"], true, false]
        ]);
        let mut layers = vec![self.layer(
            "",
            json!(["all", ["any", finite, floor], ["!", b]]),
            json!(["case", floor_only(), "floor", part()]),
            None,
        )];
        if include_b {
            layers.push(self.layer(
                "-shelves",
                json!(["all", finite, b]),
                part(),
                Some("underside-grid"),
            ));
        }
        if include_open {
            let open_walls = json!([
                "all",
                open_top(),
                ["match", part(), ["walls", "full"], true, false]
            ]);
            layers.push(self.layer("-open", open_walls, json!("walls"), Some("fade-top")));
            let floor = json!([
                "all",
                open_top(),
                floating(),
                ["match", part(), ["floor", "full"], true, false]
            ]);
            layers.push(self.layer("-open-floor", floor, json!("floor"), None));
        }
        layers
    }
}
