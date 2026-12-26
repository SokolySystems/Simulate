//! Places a point and a leg of known length where an overlay leaves the map free.

use core::f64::consts::{PI, TAU};

use great_circle::METRES_PER_NM;
use serde::{Deserialize, Serialize};

/// Map tiles are this many points wide at zoom 0.
const TILE_POINTS: f64 = 512.0;
/// Web Mercator ends here.
const MAX_LATITUDE_DEG: f64 = 85.051;
const MIN_ZOOM: f64 = 2.0;
const MAX_ZOOM: f64 = 14.0;

/// What to show, and where on the screen.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LegFraming {
    /// Latitude of the point in degrees.
    pub latitude_deg: f64,
    /// East-positive longitude of the point in degrees.
    pub longitude_deg: f64,
    /// Length of the leg to the point in nautical miles.
    pub leg_length_nm: f64,
    /// Length the leg gets on the screen, in points.
    pub leg_length_points: f64,
    /// How far right of the middle of the map the point goes, in points.
    pub right_points: f64,
    /// How far below the middle of the map the point goes, in points.
    pub down_points: f64,
    /// True bearing that points up on the screen, in degrees.
    pub map_bearing_deg: f64,
    /// Radius of the body in metres.
    pub body_radius_m: f64,
}

/// Where a flat map looks.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapView {
    /// Latitude of the middle of the map in degrees.
    pub latitude_deg: f64,
    /// East-positive longitude of the middle of the map in degrees.
    pub longitude_deg: f64,
    /// Zoom with 512-point tiles.
    pub zoom: f64,
}

/// The view that gives a leg its length on the screen and puts its point where asked.
///
/// `None` when a value is not finite, a length is not positive, or the point is too close to a pole
/// for the map projection.
#[must_use]
pub fn frame_leg(framing: &LegFraming) -> Option<MapView> {
    let values = [
        framing.latitude_deg,
        framing.longitude_deg,
        framing.leg_length_nm,
        framing.leg_length_points,
        framing.right_points,
        framing.down_points,
        framing.map_bearing_deg,
        framing.body_radius_m,
    ];
    let is_usable = values.iter().all(|value| value.is_finite())
        && framing.latitude_deg.abs() < MAX_LATITUDE_DEG
        && framing.leg_length_nm > 0.0
        && framing.leg_length_points > 0.0
        && framing.body_radius_m > 0.0;
    if !is_usable {
        return None;
    }
    let latitude = framing.latitude_deg.to_radians();
    let metres_per_point = framing.leg_length_nm * METRES_PER_NM / framing.leg_length_points;
    let parallel_m = TAU * framing.body_radius_m * latitude.cos();
    let zoom = (parallel_m / TILE_POINTS / metres_per_point)
        .log2()
        .clamp(MIN_ZOOM, MAX_ZOOM);

    // The world is `size` points wide, x to the east and y to the south.
    let size = TILE_POINTS * zoom.exp2();
    let x = (framing.longitude_deg + 180.0) / 360.0 * size;
    let y = (1.0 - latitude.tan().asinh() / PI) / 2.0 * size;
    let (sin, cos) = framing.map_bearing_deg.to_radians().sin_cos();
    let middle_x = x - (framing.right_points * cos - framing.down_points * sin);
    let middle_y = y - (framing.right_points * sin + framing.down_points * cos);
    let middle_latitude = ((1.0 - 2.0 * middle_y / size) * PI).sinh().atan();
    Some(MapView {
        latitude_deg: middle_latitude
            .to_degrees()
            .clamp(-MAX_LATITUDE_DEG, MAX_LATITUDE_DEG),
        longitude_deg: (middle_x / size * 360.0).rem_euclid(360.0) - 180.0,
        zoom,
    })
}

#[cfg(test)]
mod tests;
