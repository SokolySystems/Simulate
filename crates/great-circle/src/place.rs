//! A place on a sphere, and the angles between two of them.

use glam::DVec3;
use libm::{atan2, cos, hypot, sin, sqrt};

/// A place on the surface of a sphere, in degrees, north and east positive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LatLon {
    /// Latitude, degrees north.
    pub lat_deg: f64,
    /// Longitude, degrees east.
    pub lon_deg: f64,
}

impl LatLon {
    /// The place at this latitude and longitude.
    #[must_use]
    pub const fn new(lat_deg: f64, lon_deg: f64) -> Self {
        Self { lat_deg, lon_deg }
    }

    /// The place of a `GeoJSON` position, which gives the longitude first.
    #[must_use]
    pub const fn from_lon_lat([lon_deg, lat_deg]: [f64; 2]) -> Self {
        Self { lat_deg, lon_deg }
    }

    /// This place as a `GeoJSON` position, which gives the longitude first.
    #[must_use]
    pub const fn lon_lat(self) -> [f64; 2] {
        [self.lon_deg, self.lat_deg]
    }

    /// Angle between the two places seen from the centre of the sphere, radians.
    ///
    /// The haversine keeps its precision for places next to each other as well as for opposite
    /// ones.
    #[must_use]
    pub fn central_angle_rad(self, to: Self) -> f64 {
        let (lat, to_lat) = (self.lat_deg.to_radians(), to.lat_deg.to_radians());
        let half_lat = sin((to_lat - lat) * 0.5);
        let half_lon = sin((to.lon_deg - self.lon_deg).to_radians() * 0.5);
        let haversine =
            (half_lat * half_lat + cos(lat) * cos(to_lat) * half_lon * half_lon).clamp(0.0, 1.0);
        2.0 * atan2(sqrt(haversine), sqrt(1.0 - haversine))
    }

    /// True course at this place of the shortest way to `to`, degrees in `0.0..360.0`. Zero when
    /// both are the same place.
    #[must_use]
    pub fn initial_bearing_deg(self, to: Self) -> f64 {
        let (lat, to_lat) = (self.lat_deg.to_radians(), to.lat_deg.to_radians());
        let lon = (to.lon_deg - self.lon_deg).to_radians();
        let east = sin(lon) * cos(to_lat);
        let north = cos(lat) * sin(to_lat) - sin(lat) * cos(to_lat) * cos(lon);
        let bearing_deg = atan2(east, north).to_degrees().rem_euclid(360.0);
        // `rem_euclid` rounds up to the modulus for a tiny negative input.
        if bearing_deg >= 360.0 {
            0.0
        } else {
            bearing_deg
        }
    }

    /// The place reached by leaving this one on true course `bearing_deg` and going `angle_rad`
    /// along the great circle, with its longitude in `-180.0..180.0`.
    #[must_use]
    pub fn beyond(self, bearing_deg: f64, angle_rad: f64) -> Self {
        Self::from_unit_vector(
            self.unit_vector() * cos(angle_rad) + self.ahead(bearing_deg) * sin(angle_rad),
        )
    }

    /// How far east `to` is by longitude, the shorter way round, in `-180.0..180.0` degrees.
    /// Negative to the west.
    #[must_use]
    pub fn degrees_east_to(self, to: Self) -> f64 {
        (to.lon_deg - self.lon_deg + 180.0).rem_euclid(360.0) - 180.0
    }

    /// Unit vector from the centre: `x` to 0° N 0° E, `y` to 0° N 90° E, `z` to the north pole.
    #[must_use]
    pub fn unit_vector(self) -> DVec3 {
        let (lat, lon) = (self.lat_deg.to_radians(), self.lon_deg.to_radians());
        DVec3::new(cos(lat) * cos(lon), cos(lat) * sin(lon), sin(lat))
    }

    /// The place under a vector from the centre, of any length.
    #[must_use]
    pub fn from_unit_vector(vector: DVec3) -> Self {
        let lon_deg = atan2(vector.y, vector.x).to_degrees();
        Self {
            // The arc sine would lose half of the digits near a pole.
            lat_deg: atan2(vector.z, hypot(vector.x, vector.y)).to_degrees(),
            lon_deg: if lon_deg >= 180.0 {
                lon_deg - 360.0
            } else {
                lon_deg
            },
        }
    }

    /// Unit vector along the surface at this place in the direction of true course `bearing_deg`.
    pub(crate) fn ahead(self, bearing_deg: f64) -> DVec3 {
        let (lat, lon) = (self.lat_deg.to_radians(), self.lon_deg.to_radians());
        let north = DVec3::new(-sin(lat) * cos(lon), -sin(lat) * sin(lon), cos(lat));
        let east = DVec3::new(-sin(lon), cos(lon), 0.0);
        let bearing = bearing_deg.to_radians();
        north * cos(bearing) + east * sin(bearing)
    }
}
