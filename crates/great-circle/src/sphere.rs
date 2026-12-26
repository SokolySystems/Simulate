//! A sphere of a given radius, on which angles become metres.

use libm::{asin, atan2, cos, hypot, sin, sincos};

use crate::{Arc, LatLon};

/// Mean radius of the Earth, metres (`(2a + b) / 3` of WGS 84).
pub const EARTH_MEAN_RADIUS_M: f64 = 6_371_008.8;

/// Metres in an international nautical mile.
pub const METRES_PER_NM: f64 = 1_852.0;

/// The way from one place to another.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Leg {
    /// Length of the great circle, metres.
    pub distance_m: f64,
    /// True course at the start, degrees in `0.0..360.0`.
    pub initial_bearing_deg: f64,
}

impl Leg {
    /// Length of the great circle, nautical miles.
    #[must_use]
    pub fn distance_nm(self) -> f64 {
        self.distance_m / METRES_PER_NM
    }

    /// The parts of the way to the north and to the east at the start, metres. The opposite of
    /// [`Sphere::moved`].
    #[must_use]
    pub fn north_east_m(self) -> (f64, f64) {
        let (sin, cos) = sincos(self.initial_bearing_deg.to_radians());
        (self.distance_m * cos, self.distance_m * sin)
    }
}

/// A box of latitudes and longitudes, degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    /// Lowest latitude.
    pub south_deg: f64,
    /// Longitude of the western side, which can be below -180.
    pub west_deg: f64,
    /// Highest latitude.
    pub north_deg: f64,
    /// Longitude of the eastern side, which can be above 180.
    pub east_deg: f64,
}

impl Bounds {
    /// The western and the eastern side in `-180.0..180.0`, or `-180.0` and `180.0` for all
    /// longitudes. The first is the greater one when the box crosses the 180° meridian.
    #[must_use]
    pub fn wrapped_sides_deg(self) -> (f64, f64) {
        if self.east_deg - self.west_deg >= 360.0 {
            return (-180.0, 180.0);
        }
        let wrapped = |lon_deg: f64| (lon_deg + 180.0).rem_euclid(360.0) - 180.0;
        (wrapped(self.west_deg), wrapped(self.east_deg))
    }
}

/// A body taken as a sphere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sphere {
    radius_m: f64,
}

impl Sphere {
    /// The Earth with its mean radius.
    pub const EARTH: Self = Self {
        radius_m: EARTH_MEAN_RADIUS_M,
    };

    /// A sphere of `radius_m`, or [`Self::EARTH`] when that is not a radius.
    #[must_use]
    pub fn new(radius_m: f64) -> Self {
        if radius_m.is_finite() && radius_m > 0.0 {
            Self { radius_m }
        } else {
            Self::EARTH
        }
    }

    /// Radius, metres.
    #[must_use]
    pub const fn radius_m(self) -> f64 {
        self.radius_m
    }

    /// Length of an angle at the centre, metres along the surface.
    #[must_use]
    pub fn metres(self, angle_rad: f64) -> f64 {
        angle_rad * self.radius_m
    }

    /// Length of an angle at the centre, nautical miles along the surface.
    #[must_use]
    pub fn nautical_miles(self, angle_rad: f64) -> f64 {
        self.metres(angle_rad) / METRES_PER_NM
    }

    /// Angle at the centre of `distance_m` along the surface, radians.
    #[must_use]
    pub fn angle_rad(self, distance_m: f64) -> f64 {
        distance_m / self.radius_m
    }

    /// Length of the great circle between two places, metres.
    #[must_use]
    pub fn distance_m(self, from: LatLon, to: LatLon) -> f64 {
        self.metres(from.central_angle_rad(to))
    }

    /// Length of the great circle between two places, nautical miles.
    #[must_use]
    pub fn distance_nm(self, from: LatLon, to: LatLon) -> f64 {
        self.distance_m(from, to) / METRES_PER_NM
    }

    /// Length and first course of the way from one place to another.
    #[must_use]
    pub fn leg(self, from: LatLon, to: LatLon) -> Leg {
        Leg {
            distance_m: self.distance_m(from, to),
            initial_bearing_deg: from.initial_bearing_deg(to),
        }
    }

    /// The place `distance_m` from `from` on true course `bearing_deg`.
    #[must_use]
    pub fn destination(self, from: LatLon, bearing_deg: f64, distance_m: f64) -> LatLon {
        from.beyond(bearing_deg, self.angle_rad(distance_m))
    }

    /// The place reached from `from` by a move of so many metres north and east there.
    #[must_use]
    pub fn moved(self, from: LatLon, north_m: f64, east_m: f64) -> LatLon {
        self.destination(
            from,
            atan2(east_m, north_m).to_degrees(),
            hypot(north_m, east_m),
        )
    }

    /// The outline of everything within `radius_m` of `centre`, as a closed ring of `corners`
    /// corners in the `[longitude, latitude]` order of GeoJSON, clockwise from the north.
    ///
    /// Longitudes go past ±180° where the ring crosses that meridian, so that it stays one piece.
    #[must_use]
    pub fn circle(self, centre: LatLon, radius_m: f64, corners: usize) -> Vec<[f64; 2]> {
        let corners = corners.max(3);
        let mut ring: Vec<[f64; 2]> = (0..corners)
            .map(|corner| {
                let bearing_deg = 360.0 * corner as f64 / corners as f64;
                let place = self.destination(centre, bearing_deg, radius_m);
                [
                    centre.lon_deg + centre.degrees_east_to(place),
                    place.lat_deg,
                ]
            })
            .collect();
        ring.extend(ring.first().copied());
        ring
    }

    /// The smallest box of latitudes and longitudes that holds everything within `radius_m` of
    /// `centre`.
    ///
    /// Longitudes go past ±180° where the box crosses that meridian. The box holds all longitudes
    /// when a pole is within the radius.
    #[must_use]
    pub fn bounds(self, centre: LatLon, radius_m: f64) -> Bounds {
        let radius_rad = self.angle_rad(radius_m).abs();
        let radius_deg = radius_rad.to_degrees();
        let (south, north) = (centre.lat_deg - radius_deg, centre.lat_deg + radius_deg);
        let half_width_deg = if south <= -90.0 || north >= 90.0 {
            180.0
        } else {
            asin(sin(radius_rad) / cos(centre.lat_deg.to_radians())).to_degrees()
        };
        Bounds {
            south_deg: south.max(-90.0),
            west_deg: centre.lon_deg - half_width_deg,
            north_deg: north.min(90.0),
            east_deg: centre.lon_deg + half_width_deg,
        }
    }

    /// How far `place` is to the right of the great circle through `from` and `to`, metres.
    /// Negative to its left. Zero when `from` and `to` are the same place.
    #[must_use]
    pub fn cross_track_m(self, from: LatLon, to: LatLon, place: LatLon) -> f64 {
        self.metres(Arc::between(from, to).offset(place).right_rad)
    }
}
