//! Pictures of the air above a grid of the ground.

use sim_geo::Geodetic;
use sim3x_avionics::earth::{FEET_PER_METRE, LatLon};
use sim3x_avionics::sensed::{Weather, WeatherGrid};

use super::Air;

/// Height the radars look at, feet above mean sea level.
const RADAR_FT: f64 = 5_000.0;
/// The forecast tells tops apart by this much, feet, up to the highest.
const TOPS_STEP_FT: f64 = 1_500.0;
const HIGHEST_TOP_FT: f64 = 24_000.0;
/// Cloud water that hides the sky, kilograms per cubic metre.
pub(super) const CLOUD_KG_M3: f64 = 2.0e-5;

/// What a picture is of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Subject {
    /// Echoes of the radars.
    Echoes,
    /// Heights of the clouds.
    Tops,
}

/// A picture partly received.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Scan {
    pub(super) picture: WeatherGrid,
    cells: usize,
    /// Cells in a piece.
    piece: usize,
    of: Subject,
}

impl Scan {
    /// The fine picture of the radars nearby.
    pub(super) fn regional_radar(at: LatLon) -> Self {
        Self::around(at, 48, 0.05, 48, Subject::Echoes)
    }

    /// The coarse picture of all radars.
    pub(super) fn national_radar(at: LatLon) -> Self {
        Self::around(at, 48, 0.2, 48, Subject::Echoes)
    }

    /// The heights of the clouds.
    pub(super) fn cloud_tops(at: LatLon) -> Self {
        Self::around(at, 30, 0.15, 4, Subject::Tops)
    }

    fn around(at: LatLon, columns: u16, cell_deg: f64, piece: usize, of: Subject) -> Self {
        // Cells lie on a grid fixed to the ground, so a new picture covers the old one.
        let corner = |deg: f64| (deg / cell_deg).floor() * cell_deg;
        let half = f64::from(columns) * cell_deg / 2.0;
        let cells = usize::from(columns) * usize::from(columns);
        Self {
            picture: WeatherGrid {
                south_west: LatLon::new(corner(at.lat_deg - half), corner(at.lon_deg - half)),
                cell_lon_deg: cell_deg,
                cell_lat_deg: cell_deg,
                columns,
                levels: Vec::with_capacity(cells),
                age_min: 0.0,
            },
            cells,
            piece,
            of,
        }
    }

    /// Receives one piece, and says whether it was the last.
    pub(super) fn receive(&mut self, air: Air<'_>) -> bool {
        let from = self.picture.south_west;
        let columns = usize::from(self.picture.columns);
        let start = self.picture.levels.len();
        let end = (start + self.piece).min(self.cells);
        let middle = |index: usize, deg: f64| (index as f64 + 0.5) * deg;
        let (tall, wide) = (self.picture.cell_lat_deg, self.picture.cell_lon_deg);
        let values = (start..end).map(|index| {
            let at = LatLon::new(
                from.lat_deg + middle(index / columns, tall),
                from.lon_deg + middle(index % columns, wide),
            );
            match self.of {
                Subject::Echoes => echo(at, air),
                Subject::Tops => top(at, air),
            }
        });
        self.picture.levels.extend(values);
        end == self.cells
    }
}

/// The level of what a radar sees over a place.
fn echo(at: LatLon, air: Air<'_>) -> u8 {
    let at = Geodetic::from_degrees(at.lat_deg, at.lon_deg, RADAR_FT / FEET_PER_METRE);
    let sample = air.field.sample(&at, air.utc);
    sample.map_or(WeatherGrid::NOT_COVERED, |sample| {
        WeatherGrid::radar_level(sample.weather.radar_reflectivity_dbz)
    })
}

/// The height of the highest cloud over a place, in the steps the product is sent in.
fn top(at: LatLon, air: Air<'_>) -> u8 {
    let steps = (HIGHEST_TOP_FT / TOPS_STEP_FT) as u32;
    let cloudy = |height_ft: &f64| {
        let at = Geodetic::from_degrees(at.lat_deg, at.lon_deg, height_ft / FEET_PER_METRE);
        let sample = air.field.sample(&at, air.utc);
        sample.is_ok_and(|s| s.weather.liquid_water_content_kg_m3 > CLOUD_KG_M3)
    };
    let heights = (1..=steps).rev().map(|step| f64::from(step) * TOPS_STEP_FT);
    let highest = heights.into_iter().find(cloudy);
    highest.map_or(0, |ft| (ft / Weather::TOPS_STEP_FT) as u8)
}
