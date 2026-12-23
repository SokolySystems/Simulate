//! The colours of the ground.
//!
//! From above the ground is dark, so that white, magenta and cyan symbols stand out over
//! any height of it. At night it is darker still, and what is drawn on it brighter. A chart
//! for flight by instruments has a white ground, with little on it but what is flown by.
//! Through the windscreen it is lighter: it stands in for the outside.

use serde_json::{Value, json};
use sim_glass::MapDetail;

/// Land with nothing known about it.
pub(crate) const GROUND: &str = "#0e120f";
/// Lakes, rivers and the sea.
pub(crate) const WATER: &str = "#12305f";
/// The same through the windscreen.
pub(crate) const WATER_AHEAD: &str = "#2b5fa8";
/// Low land through the windscreen, and what stands in for land until its height is known.
pub(crate) const LOWLAND_AHEAD: &str = "#4a6b34";

/// Heights, metres, and the colour of the ground there, for a map from above.
pub(crate) const FROM_ABOVE: [(f64, &str); 10] = [
    (-100.0, "#16301f"),
    (0.0, "#1b3d22"),
    (100.0, "#2a4f27"),
    (250.0, "#43602a"),
    (500.0, "#5b5f2a"),
    (1000.0, "#6d5726"),
    (1800.0, "#744722"),
    (2800.0, "#5c3420"),
    (3800.0, "#6a5a52"),
    (5000.0, "#8e8c8a"),
];

/// What a map from above is painted with.
pub(crate) struct Paint {
    pub(crate) ground: &'static str,
    pub(crate) water: &'static str,
    /// Heights, metres, and the colour of the ground there.
    pub(crate) heights: [(f64, &'static str); 10],
    /// The sunlit and the shaded side of a slope.
    pub(crate) slopes: [&'static str; 2],
    /// Railways and roads, the smallest road first.
    pub(crate) roads: [&'static str; 5],
    /// The borders of states and of nations.
    pub(crate) borders: [&'static str; 2],
    /// The names of towns, and what sets them off from the ground.
    pub(crate) names: [&'static str; 2],
    /// The ground of an airport, and the buildings on it.
    pub(crate) airport: [&'static str; 2],
}

/// All colours, for the day.
const DAY: Paint = Paint {
    ground: GROUND,
    water: WATER,
    heights: FROM_ABOVE,
    slopes: ["#8f7650", "#050805"],
    roads: ["#5c5f63", "#4b4a42", "#5b574a", "#6e6855", "#8c8269"],
    borders: ["#a9aca6", "#cfd2cb"],
    names: ["#d6d8d0", "#0b0f0b"],
    airport: ["#26301f", "#3a3f45"],
};

/// High contrast, for the night: the ground gives little light, and the marks on it more.
const NIGHT: Paint = Paint {
    ground: "#000000",
    water: "#0a2468",
    heights: [
        (-100.0, "#09130c"),
        (0.0, "#0b180e"),
        (100.0, "#112010"),
        (250.0, "#1b2611"),
        (500.0, "#242611"),
        (1000.0, "#2c230f"),
        (1800.0, "#2e1c0e"),
        (2800.0, "#25150d"),
        (3800.0, "#2a2421"),
        (5000.0, "#393837"),
    ],
    slopes: ["#39301f", "#000000"],
    roads: ["#878b90", "#77766c", "#8f8a78", "#ada58a", "#d1c49e"],
    borders: ["#d8dbd4", "#ffffff"],
    names: ["#ffffff", "#0b0f0b"],
    airport: ["#141a10", "#2b2f34"],
};

/// Over a white ground.
const WHITE: Paint = Paint {
    ground: "#ffffff",
    water: "#c3cbe8",
    heights: FROM_ABOVE,
    slopes: ["#8f7650", "#050805"],
    roads: ["#d3d6d8", "#e6e8e8", "#dfe2e2", "#d6dada", "#c9cfce"],
    borders: ["#a7abb0", "#7d8288"],
    names: ["#33383d", "#ffffff"],
    airport: ["#eef0ea", "#cfd3d8"],
};

/// What a map from above that shows `detail` is painted with. A white chart stays white at
/// night.
pub(crate) const fn from_above(detail: &MapDetail) -> &'static Paint {
    if detail.white {
        &WHITE
    } else if detail.night {
        &NIGHT
    } else {
        &DAY
    }
}

/// The same for the terrain ahead.
const AHEAD: [(f64, &str); 10] = [
    (-100.0, "#40603a"),
    (0.0, "#4a6b34"),
    (100.0, "#587a38"),
    (250.0, "#76893f"),
    (500.0, "#978f48"),
    (1000.0, "#a47f42"),
    (1800.0, "#966035"),
    (2800.0, "#7f4d33"),
    (3800.0, "#93847b"),
    (5000.0, "#d5d5d6"),
];

/// Highest ground taken for sea where no map of the water is at hand: the terrain tiles
/// give the sea a height of zero.
const SEA_M: f64 = 0.0;
/// Lowest ground taken for land there.
const SHORE_M: f64 = 1.0;

fn ramp(stops: &[(f64, &str)], sea: Option<&str>) -> Value {
    let mut expression = vec![
        json!("interpolate"),
        json!(["linear"]),
        json!(["elevation"]),
    ];
    if let Some(sea) = sea {
        expression.extend([json!(SEA_M), json!(sea)]);
    }
    for &(height_m, colour) in stops {
        // With the sea told by its height the lowest land colour starts at the shore.
        let height_m = match sea {
            Some(_) if height_m < SEA_M => continue,
            Some(_) => height_m.max(SHORE_M),
            None => height_m,
        };
        expression.extend([json!(height_m), json!(colour)]);
    }
    Value::Array(expression)
}

/// Colour by height for a map from above; `sea_by_height` draws ground at sea level as
/// water.
pub(crate) fn heights_from_above(paint: &Paint, sea_by_height: bool) -> Value {
    ramp(&paint.heights, sea_by_height.then_some(paint.water))
}

/// Colour by height for the terrain ahead. Ground not yet known stands there at sea level,
/// so the sea is not told by its height: all would be water until the tiles came.
pub(crate) fn heights_ahead() -> Value {
    ramp(&AHEAD, None)
}
