//! The colours of the ground.
//!
//! From above the ground is dark, so that white, magenta and cyan symbols stand out over
//! any height of it. Through the windscreen it is lighter: it stands in for the outside.

use serde_json::{Value, json};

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
pub(crate) fn heights_from_above(sea_by_height: bool) -> Value {
    ramp(&FROM_ABOVE, sea_by_height.then_some(WATER))
}

/// Colour by height for the terrain ahead. Ground not yet known stands there at sea level,
/// so the sea is not told by its height: all would be water until the tiles came.
pub(crate) fn heights_ahead() -> Value {
    ramp(&AHEAD, None)
}
