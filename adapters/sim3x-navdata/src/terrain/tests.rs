use super::{EllipsoidalTerrain, TerrainHeights};
use sim_geo::Geodetic;
use sim_scenery::{ElevationSource, SceneryError};
use sim3x_avionics::earth::LatLon;

const WILMINGTON: LatLon = LatLon::new(39.679, -75.607);

struct Slab(Option<f64>);

impl ElevationSource for Slab {
    fn ground_height_m(&self, _position: &Geodetic) -> Result<Option<f64>, SceneryError> {
        Ok(self.0)
    }
}

#[test]
fn an_ellipsoidal_height_is_taken_to_mean_sea_level() {
    // The geoid lies about 33.5 m below the ellipsoid at Wilmington, Delaware.
    let height = EllipsoidalTerrain(Slab(Some(0.0))).height_msl_ft(WILMINGTON);
    let height = height.expect("the slab is everywhere");
    assert!((height - 110.0).abs() < 5.0, "{height} ft");
}

#[test]
fn ground_that_is_not_loaded_is_unknown() {
    assert_eq!(
        EllipsoidalTerrain(Slab(None)).height_msl_ft(WILMINGTON),
        None
    );
}
