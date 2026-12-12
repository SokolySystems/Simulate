use glam::DVec3;
use world_core::Ellipsoid;

use crate::{Geodetic, WGS84_A, WGS84_F, ecef_to_vec3, vec3_to_ecef};

#[cfg(test)]
mod tests;

/// A celestial body's reference ellipsoid and central gravity field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyEllipsoid {
    /// Equatorial radius, metres.
    pub semi_major_m: f64,
    /// Flattening; exactly `0.0` for a sphere.
    pub flattening: f64,
    /// Standard gravitational parameter, m³/s².
    pub mu_m3_s2: f64,
    /// Sidereal rotation rate, rad/s.
    pub omega_rad_s: f64,
    /// Unnormalised second zonal harmonic of the gravity field; `0.0` for a
    /// point mass. Matches `Navigate`'s `PlanetaryBody::j2` for each body,
    /// so the simulated world and the navigator share one gravity model.
    pub j2: f64,
}

impl BodyEllipsoid {
    /// Earth on the WGS84 ellipsoid.
    pub const WGS84: Self = Self {
        semi_major_m: WGS84_A,
        flattening: WGS84_F,
        mu_m3_s2: 3.986_004_418e14,
        omega_rad_s: 7.292_115e-5,
        j2: 1.082_626_68e-3,
    };

    /// The Moon as the IAU mean sphere (`1,737.4 km`, matching `Navigate`'s `MOON_ME` / `MOON_PA`),
    /// with the GRAIL GRGM1200A `μ` and `J2` that `Navigate` uses.
    pub const MOON_IAU: Self = Self {
        semi_major_m: 1_737_400.0,
        flattening: 0.0,
        mu_m3_s2: 4.902_800_122_445_3e12,
        omega_rad_s: 2.661_699_5e-6,
        j2: 2.033_639_490e-4,
    };

    /// Mars on the IAU reference spheroid (`a = 3,396,190 m`, `b = 3,376,200 m`), matching
    /// `Navigate`'s `Ellipsoid::MARS_IAU` and `PlanetaryBody::MARS_IAU`.
    pub const MARS_IAU: Self = Self {
        semi_major_m: 3_396_190.0,
        flattening: 1.0 / 169.894_447_223_611_8,
        mu_m3_s2: 4.282_837_2e13,
        omega_rad_s: 7.088_218_1e-5,
        j2: 1.960_45e-3,
    };

    /// Geometric ellipsoid representation shared with `world-core`.
    #[must_use]
    pub const fn as_world_ellipsoid(&self) -> Ellipsoid {
        Ellipsoid {
            semi_major_m: self.semi_major_m,
            flattening: self.flattening,
        }
    }

    /// Polar radius, metres.
    pub const fn semi_minor_m(&self) -> f64 {
        self.semi_major_m * (1.0 - self.flattening)
    }

    /// IUGG mean radius `(2a + b) / 3`, metres.
    pub const fn mean_radius_m(&self) -> f64 {
        (2.0 * self.semi_major_m + self.semi_minor_m()) / 3.0
    }

    /// First eccentricity squared.
    pub const fn eccentricity_squared(&self) -> f64 {
        self.flattening * (2.0 - self.flattening)
    }

    /// Meridian and prime-vertical radii of curvature `(meridian_m, prime_vertical_m)` at `lat_rad`.
    pub fn radii_of_curvature_m(&self, lat_rad: f64) -> (f64, f64) {
        let a = self.semi_major_m;
        let e2 = self.eccentricity_squared();
        let sin_lat = lat_rad.sin();
        let w2 = 1.0 - e2 * sin_lat * sin_lat;
        let w = w2.sqrt();
        (a * (1.0 - e2) / (w2 * w), a / w)
    }

    /// Converts a geodetic position to body-fixed metres, delegating oblate math to `world-core`.
    pub fn geodetic_to_fixed(&self, position: &Geodetic) -> DVec3 {
        ecef_to_vec3(self.as_world_ellipsoid().to_ecef(
            position.lat_deg(),
            position.lon_deg(),
            position.height_m,
        ))
    }

    /// Converts body-fixed metres to a geodetic position. Exact spheres are
    /// solved directly; oblate spheroids delegate to `world_core::Ellipsoid::from_ecef`
    /// (Heikkinen's closed form).
    pub fn fixed_to_geodetic(&self, fixed: DVec3) -> Geodetic {
        if self.flattening == 0.0 {
            let p = fixed.x.hypot(fixed.y);
            return Geodetic {
                lat_rad: fixed.z.atan2(p),
                lon_rad: fixed.y.atan2(fixed.x),
                height_m: fixed.length() - self.semi_major_m,
            };
        }
        let (lat_deg, lon_deg, height_m) = self.as_world_ellipsoid().from_ecef(vec3_to_ecef(fixed));
        Geodetic::from_degrees(lat_deg, lon_deg, height_m)
    }

    /// Mass attraction of the point mass and the [`Self::j2`] oblateness
    /// term, m/s², in the body-fixed frame. Excludes the centrifugal term of
    /// the rotating frame; the body's centre, where the field is singular,
    /// returns zero.
    pub fn gravity_fixed(&self, fixed: DVec3) -> DVec3 {
        let r2 = fixed.length_squared();
        if r2 == 0.0 {
            return DVec3::ZERO;
        }
        let central = fixed * (-self.mu_m3_s2 / (r2 * r2.sqrt()));
        let oblateness = 1.5 * self.j2 * self.semi_major_m * self.semi_major_m / r2;
        let sin2_lat = fixed.z * fixed.z / r2;
        let equatorial = 1.0 - oblateness * (5.0 * sin2_lat - 1.0);
        let axial = 1.0 - oblateness * (5.0 * sin2_lat - 3.0);
        central * DVec3::new(equatorial, equatorial, axial)
    }
}
