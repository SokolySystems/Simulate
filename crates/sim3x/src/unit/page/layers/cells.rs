//! Coloured patches of the ground.

use sim_glass::{MapProjection, Point, Rgba8};

use sim3x_avionics::earth::LatLon;

use super::may_show;

/// Coloured patches of the ground, as they lie on the screen.
pub(crate) type Shading = Vec<([Point; 4], Rgba8)>;

/// A grid of coloured cells on the ground.
pub(crate) struct Cells {
    /// Its south-west corner.
    pub(crate) corner: LatLon,
    /// Height and width of a cell, degrees.
    pub(crate) cell_deg: [f64; 2],
    /// Cells of a row.
    pub(crate) columns: usize,
    pub(crate) count: usize,
}

/// Each run of cells of one colour along a row as one patch.
pub(crate) fn cells(
    map: &MapProjection,
    grid: &Cells,
    colour: impl Fn(usize) -> Option<Rgba8>,
) -> Shading {
    let [tall, wide] = grid.cell_deg;
    let columns = grid.columns.max(1);
    let mut runs: Vec<(usize, usize, usize, Rgba8)> = Vec::new();
    for index in 0..grid.count {
        let Some(paint) = colour(index) else { continue };
        let (row, column) = (index / columns, index % columns);
        // A cell like the one before it only makes that one's strip longer.
        if let Some((of, _, end, painted)) = runs.last_mut()
            && (*of, *end, *painted) == (row, column, paint)
        {
            *end = column + 1;
        } else {
            runs.push((row, column, column + 1, paint));
        }
    }
    let shown = |(row, start, end, paint): &(usize, usize, usize, Rgba8)| {
        let south = grid.corner.lat_deg + *row as f64 * tall;
        let edge = |column: usize| grid.corner.lon_deg + column as f64 * wide;
        let corners = [
            map.project(south, edge(*start)),
            map.project(south, edge(*end)),
            map.project(south + tall, edge(*end)),
            map.project(south + tall, edge(*start)),
        ];
        may_show(&corners, map.rect).then_some((corners, *paint))
    };
    runs.iter().filter_map(shown).collect()
}
