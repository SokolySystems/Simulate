//! Where terrain heights come from.

#[cfg(test)]
mod tests;

use flightbag_core::egm96_undulation_deg;
use sim_geo::Geodetic;
use sim_scenery::ElevationSource;
use sim3x_avionics::earth::{FEET_PER_METRE, LatLon};

/// Terrain heights above mean sea level. A closure is one, so a host can pass whatever it
/// already draws and flies over:
///
/// ```
/// use sim3x_avionics::earth::LatLon;
/// use sim3x_navdata::{Parts, Sim3xNavDb};
///
/// let plateau = |_: LatLon| Some(5_280.0);
/// let db = Sim3xNavDb::new(Parts::default().with_terrain(plateau))?;
/// # Ok::<(), sim3x_navdata::NavDataError>(())
/// ```
pub trait TerrainHeights: Send + Sync {
    /// Height of the ground at `at` above mean sea level, feet, or `None` where it is not
    /// known. Unknown ground is never sea level: a terrain alert would go quiet over it.
    fn height_msl_ft(&self, at: LatLon) -> Option<f64>;
}

impl<F: Fn(LatLon) -> Option<f64> + Send + Sync> TerrainHeights for F {
    fn height_msl_ft(&self, at: LatLon) -> Option<f64> {
        self(at)
    }
}

/// The heights of a scenery source that measures from the WGS84 ellipsoid, taken to mean
/// sea level with the EGM96 geoid.
#[derive(Debug, Clone)]
pub struct EllipsoidalTerrain<E>(
    /// The scenery source.
    pub E,
);

impl<E: ElevationSource + Send + Sync> TerrainHeights for EllipsoidalTerrain<E> {
    fn height_msl_ft(&self, at: LatLon) -> Option<f64> {
        let position = Geodetic::from_degrees(at.lat_deg, at.lon_deg, 0.0);
        let ellipsoidal_m = match self.0.ground_height_m(&position) {
            Ok(height) => height?,
            Err(error) => {
                tracing::debug!(%error, at.lat_deg, at.lon_deg, "no terrain height");
                return None;
            }
        };
        let geoid_m = egm96_undulation_deg(at.lat_deg, at.lon_deg);
        Some((ellipsoidal_m - geoid_m) * FEET_PER_METRE)
    }
}
