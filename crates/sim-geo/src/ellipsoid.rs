use glam::DVec3;
use world_core::{Ecef, GeodeticPosition, WGS84};

use crate::BodyEllipsoid;

#[cfg(test)]
mod tests;

/// WGS84 semi-major axis, metres.
pub const WGS84_A: f64 = WGS84.semi_major_m;
/// WGS84 flattening.
pub const WGS84_F: f64 = WGS84.flattening;
/// WGS84 semi-minor axis, metres.
pub const WGS84_B: f64 = WGS84_A * (1.0 - WGS84_F);
/// WGS84 first eccentricity squared.
pub const WGS84_E2: f64 = WGS84_F * (2.0 - WGS84_F);

/// A geodetic position with height above the body's reference ellipsoid (not
/// MSL): WGS84 unless a [`BodyEllipsoid`] says otherwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geodetic {
    /// Geodetic latitude, radians, positive north.
    pub lat_rad: f64,
    /// Longitude, radians, positive east.
    pub lon_rad: f64,
    /// Height above the reference ellipsoid, metres.
    pub height_m: f64,
}

impl Geodetic {
    /// Builds a position from degrees and ellipsoidal height in metres.
    pub fn from_degrees(lat_deg: f64, lon_deg: f64, height_m: f64) -> Self {
        Self {
            lat_rad: lat_deg.to_radians(),
            lon_rad: lon_deg.to_radians(),
            height_m,
        }
    }

    /// Latitude in degrees.
    pub fn lat_deg(&self) -> f64 {
        self.lat_rad.to_degrees()
    }

    /// Longitude in degrees.
    pub fn lon_deg(&self) -> f64 {
        self.lon_rad.to_degrees()
    }

    /// Converts this coordinate to a WGS84 [`GeodeticPosition`].
    #[must_use]
    pub fn to_world_position(&self) -> GeodeticPosition {
        GeodeticPosition::wgs84(self.lat_deg(), self.lon_deg(), self.height_m)
    }

    /// Builds a [`Geodetic`] coordinate from a `world-core` [`GeodeticPosition`].
    #[must_use]
    pub fn from_world_position(position: GeodeticPosition) -> Self {
        Self::from_degrees(
            position.latitude_deg,
            position.longitude_deg,
            position.ellipsoidal_height_m,
        )
    }
}

impl From<GeodeticPosition> for Geodetic {
    fn from(position: GeodeticPosition) -> Self {
        Self::from_world_position(position)
    }
}

impl From<Geodetic> for GeodeticPosition {
    fn from(position: Geodetic) -> Self {
        position.to_world_position()
    }
}

/// Converts a `glam::DVec3` in ECEF metres to `world_core::Ecef`.
#[must_use]
pub const fn vec3_to_ecef(v: DVec3) -> Ecef {
    Ecef {
        x_m: v.x,
        y_m: v.y,
        z_m: v.z,
    }
}

/// Converts a `world_core::Ecef` coordinate in metres to `glam::DVec3`.
#[must_use]
pub const fn ecef_to_vec3(e: Ecef) -> DVec3 {
    DVec3::new(e.x_m, e.y_m, e.z_m)
}

/// Converts a geodetic position to ECEF metres.
pub fn geodetic_to_ecef(position: &Geodetic) -> DVec3 {
    BodyEllipsoid::WGS84.geodetic_to_fixed(position)
}

/// Converts ECEF metres to a geodetic position on WGS84.
pub fn ecef_to_geodetic(ecef: DVec3) -> Geodetic {
    BodyEllipsoid::WGS84.fixed_to_geodetic(ecef)
}
