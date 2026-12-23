//! A published chart from above.

use serde_json::{Map, Value, json};
use sim_glass::Chart;

use crate::{Charts, palette};

/// Name of the chart's tiles.
const SHEET: &str = "chart";
/// Brightness of the ink and of the paper by night. Short of white and black, so that the
/// symbols laid over the chart stay the brightest on the screen and the sheet still shows
/// against the bare ground around it.
const NIGHT_INK: f64 = 0.86;
const NIGHT_PAPER: f64 = 0.05;

/// The style of `chart` out of `charts`, over plain dark ground that shows where the chart
/// has nothing. `fine` takes tiles one zoom deeper, for a screen of finer pixels.
pub(super) fn document(chart: Chart, night: bool, fine: bool, charts: &Charts) -> Value {
    let mut sources = Map::new();
    let mut layers = vec![json!({
        "id": "ground", "type": "background",
        "paint": { "background-color": palette::GROUND }
    })];
    if let Some(archive) = charts.get(chart) {
        let [coarsest, finest] = archive.zooms;
        sources.insert(
            SHEET.to_owned(),
            json!({
                "type": "raster",
                "tiles": [archive.tiles],
                "tileSize": if fine { 128 } else { 256 },
                "minzoom": coarsest,
                "maxzoom": finest,
                "bounds": archive.bounds_e7.map(|edge| f64::from(edge) / 1e7),
            }),
        );
        layers.push(json!({
            "id": "sheet", "type": "raster", "source": SHEET,
            "paint": paint(night)
        }));
    }
    json!({
        "version": 8,
        "name": "glass chart",
        "projection": { "type": "mercator" },
        "sources": sources,
        "layers": layers,
    })
}

/// How the sheet is coloured. Swapping light and dark also turns every hue to its opposite;
/// turning the hues half round first leaves blue airways blue and magenta ones magenta.
fn paint(night: bool) -> Value {
    if night {
        json!({
            "raster-fade-duration": 0,
            "raster-hue-rotate": 180,
            "raster-brightness-min": NIGHT_INK,
            "raster-brightness-max": NIGHT_PAPER
        })
    } else {
        json!({ "raster-fade-duration": 0 })
    }
}
