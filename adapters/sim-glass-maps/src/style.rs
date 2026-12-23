//! The styles the maps are drawn in.

mod above;
mod ahead;
mod airport;
mod chart;

use serde_json::{Map, Value, json};
use sim_glass::{Chart, MapDetail};
use sim_maplibre::{MapAdapterError, MapStyle, style_from_json};

use crate::MapSources;

/// Name of the terrain heights in every style.
const TERRAIN: &str = "terrain";
/// Name of the vector tiles in every style.
const GROUND_PLAN: &str = "ground-plan";

/// What a map shows. A map is given a new style only when this changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Subject {
    /// The ground from above.
    Above(MapDetail),
    /// The terrain ahead.
    Ahead,
    /// A published chart.
    Chart {
        chart: Chart,
        night: bool,
        /// The screen has pixels to spare for finer tiles.
        fine: bool,
    },
}

impl Subject {
    /// Whether its style has a part drawn from vector tiles.
    pub(crate) const fn has_vectors(self) -> bool {
        matches!(self, Self::Above(_) | Self::Ahead)
    }
}

/// The style of `subject`, with the parts drawn from vector tiles when they are to be had.
pub(crate) fn style(
    subject: Subject,
    sources: &MapSources,
    vectors: bool,
) -> Result<MapStyle, MapAdapterError> {
    style_from_json(match subject {
        Subject::Above(detail) => above::document(detail, sources, vectors),
        Subject::Ahead => ahead::document(sources, vectors),
        Subject::Chart { chart, night, fine } => {
            chart::document(chart, night, fine, &sources.charts)
        }
    })
}

/// The sources every style draws from.
fn ground_sources(sources: &MapSources, vectors: bool) -> Map<String, Value> {
    let endpoints = &sources.endpoints;
    let mut all = Map::new();
    all.insert(
        TERRAIN.to_owned(),
        json!({
            "type": "raster-dem",
            "tiles": [endpoints.dem_tiles],
            "encoding": "terrarium",
            "tileSize": 256,
            "maxzoom": endpoints.dem_maxzoom
        }),
    );
    if let Some(url) = endpoints.vector_tilejson.as_ref().filter(|_| vectors) {
        all.insert(
            GROUND_PLAN.to_owned(),
            json!({ "type": "vector", "url": url }),
        );
    }
    all
}

/// A layer drawn from the vector tiles' `part`.
struct Layer {
    json: Value,
}

impl Layer {
    fn new(id: &str, kind: &str, part: &str, paint: Value) -> Self {
        Self {
            json: json!({
                "id": id,
                "type": kind,
                "source": GROUND_PLAN,
                "source-layer": part,
                "paint": paint
            }),
        }
    }

    /// Areas filled with `colour`.
    fn fill(id: &str, part: &str, colour: &str) -> Self {
        Self::new(id, "fill", part, json!({ "fill-color": colour }))
    }

    /// Lines of `colour`, as wide at each zoom as `widths` says.
    fn line(id: &str, part: &str, colour: &str, widths: &[(f64, f64)]) -> Self {
        Self::new(
            id,
            "line",
            part,
            json!({ "line-color": colour, "line-width": by_zoom(widths) }),
        )
    }

    fn set(mut self, key: &str, value: Value) -> Self {
        if let Some(layer) = self.json.as_object_mut() {
            layer.insert(key.to_owned(), value);
        }
        self
    }

    /// Only the features `filter` keeps.
    fn only(self, filter: Value) -> Self {
        self.set("filter", filter)
    }

    /// Only from zoom `zoom` in.
    fn past_zoom(self, zoom: f64) -> Self {
        self.set("minzoom", json!(zoom))
    }

    fn shown(self, shown: bool) -> Value {
        let mut layer = self.json;
        if !shown && let Some(layer) = layer.as_object_mut() {
            let layout = layer.entry("layout").or_insert_with(|| json!({}));
            if let Some(layout) = layout.as_object_mut() {
                layout.insert("visibility".to_owned(), json!("none"));
            }
        }
        layer
    }
}

/// A number that runs straight between `stops` of zoom and value.
fn by_zoom(stops: &[(f64, f64)]) -> Value {
    let mut expression = vec![json!("interpolate"), json!(["linear"]), json!(["zoom"])];
    for &(zoom, value) in stops {
        expression.extend([json!(zoom), json!(value)]);
    }
    Value::Array(expression)
}

/// Whether a feature's `class` is one of `classes`.
fn class_in(classes: &[&str]) -> Value {
    json!(["in", ["get", "class"], ["literal", classes]])
}
