//! Winds and temperatures aloft, over places a fixed way apart.

use sim_geo::{Geodetic, egm96_undulation_m};
use sim3x_avionics::earth::{FEET_PER_METRE, LatLon};
use sim3x_avionics::sensed::{Aloft, AloftStation};

use super::Air;
use super::report::{FREEZING_K, MAST_M, wind_of};

/// Places in a row, and rows.
const PLACES: u8 = 5;
/// How far the places are apart, degrees.
const APART_DEG: f64 = 0.8;
/// How far the altitudes are apart, feet, and how many there are above the surface.
const LEVEL_FT: f64 = 3_000.0;
const LEVELS: u8 = 14;

/// The winds aloft partly received.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Sounding {
    pub(super) of: Vec<AloftStation>,
    places: Vec<LatLon>,
}

impl Sounding {
    /// The places around `at`. They are fixed to the ground.
    pub(super) fn around(at: LatLon) -> Self {
        let nearest = |deg: f64| (deg / APART_DEG).round();
        let along = |deg: f64| {
            let middle = nearest(deg);
            (0..PLACES)
                .map(move |index| (middle + f64::from(index) - f64::from(PLACES / 2)) * APART_DEG)
        };
        let places = along(at.lat_deg)
            .flat_map(|lat_deg| along(at.lon_deg).map(move |lon| LatLon::new(lat_deg, lon)));
        Self {
            of: Vec::new(),
            places: places.collect(),
        }
    }

    /// Receives one piece, and says whether it was the last.
    pub(super) fn receive(&mut self, air: Air<'_>) -> bool {
        if let Some(at) = self.places.pop() {
            self.of.push(over(at, air));
        }
        self.places.is_empty()
    }
}

/// What the air is like over `at`, from the ground up.
fn over(at: LatLon, air: Air<'_>) -> AloftStation {
    let ground_ft = air.db.terrain_ft(at).unwrap_or(0.0);
    let place = Geodetic::from_degrees(at.lat_deg, at.lon_deg, 0.0);
    let geoid_m = egm96_undulation_m(place.lat_rad, place.lon_rad);
    let forecast = |altitude_ft: f64, height_ft: f64| {
        let height_m = geoid_m + height_ft / FEET_PER_METRE;
        let sample = air.field.sample(&Geodetic { height_m, ..place }, air.utc);
        let sample = sample.ok()?;
        let (from_deg, speed_kt) = wind_of(&sample);
        Some(Aloft {
            altitude_ft,
            from_deg,
            speed_kt,
            temperature_c: sample.temperature_k - FREEZING_K,
        })
    };
    let surface = forecast(0.0, ground_ft + MAST_M * FEET_PER_METRE);
    let above = (1..=LEVELS)
        .map(|level| f64::from(level) * LEVEL_FT)
        .filter(|ft| *ft > ground_ft)
        .filter_map(|ft| forecast(ft, ft));
    AloftStation {
        at,
        levels: surface.into_iter().chain(above).collect(),
    }
}
