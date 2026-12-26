//! C-ABI entry points for [`great_circle`], so that native code has no geometry of its own.

use great_circle::{LatLon, METRES_PER_NM, Sphere, courses_meet};

/// Zero-allocation C-ABI spherical leg metrics returned by [`flightdeck_route_leg_metrics`].
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightDeckRouteLegMetrics {
    /// Great-circle surface distance in metres.
    pub distance_meters: f64,
    /// Initial true course in `[0, 360)` degrees.
    pub initial_bearing_true_deg: f64,
}

/// A surface point. Neither coordinate is a number when there is no such point.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightDeckLatLon {
    /// Latitude in degrees, north positive.
    pub latitude_deg: f64,
    /// Longitude in degrees, east positive.
    pub longitude_deg: f64,
}

impl From<LatLon> for FlightDeckLatLon {
    fn from(place: LatLon) -> Self {
        Self {
            latitude_deg: place.lat_deg,
            longitude_deg: place.lon_deg,
        }
    }
}

/// Great-circle distance and initial true course between two surface points.
// SAFETY: Pure value function with no pointers.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_route_leg_metrics(
    lat1_deg: f64,
    lon1_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
    radius_meters: f64,
) -> FlightDeckRouteLegMetrics {
    let leg = Sphere::new(radius_meters).leg(
        LatLon::new(lat1_deg, lon1_deg),
        LatLon::new(lat2_deg, lon2_deg),
    );
    FlightDeckRouteLegMetrics {
        distance_meters: leg.distance_m,
        initial_bearing_true_deg: leg.initial_bearing_deg,
    }
}

/// Computes signed spherical cross-track error in NM (positive = right, negative = left).
// SAFETY: Pure value function with no pointers.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_compute_cross_track_nm(
    from_lat_deg: f64,
    from_lon_deg: f64,
    to_lat_deg: f64,
    to_lon_deg: f64,
    own_lat_deg: f64,
    own_lon_deg: f64,
    radius_meters: f64,
) -> f64 {
    Sphere::new(radius_meters).cross_track_m(
        LatLon::new(from_lat_deg, from_lon_deg),
        LatLon::new(to_lat_deg, to_lon_deg),
        LatLon::new(own_lat_deg, own_lon_deg),
    ) / METRES_PER_NM
}

/// The point reached from a place along a great circle.
// SAFETY: Pure value function with no pointers.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_great_circle_destination(
    from_lat_deg: f64,
    from_lon_deg: f64,
    initial_bearing_true_deg: f64,
    distance_meters: f64,
    radius_meters: f64,
) -> FlightDeckLatLon {
    Sphere::new(radius_meters)
        .destination(
            LatLon::new(from_lat_deg, from_lon_deg),
            initial_bearing_true_deg,
            distance_meters,
        )
        .into()
}

/// The point ahead of two places where the true courses flown from them meet, no further than
/// `within_deg` of arc from either.
// SAFETY: Pure value function with no pointers.
#[unsafe(no_mangle)]
pub extern "C" fn flightdeck_courses_meet(
    lat1_deg: f64,
    lon1_deg: f64,
    bearing1_true_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
    bearing2_true_deg: f64,
    within_deg: f64,
) -> FlightDeckLatLon {
    courses_meet(
        LatLon::new(lat1_deg, lon1_deg),
        bearing1_true_deg,
        LatLon::new(lat2_deg, lon2_deg),
        bearing2_true_deg,
        within_deg.to_radians(),
    )
    .unwrap_or(LatLon::new(f64::NAN, f64::NAN))
    .into()
}
