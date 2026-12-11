//! Multi-body ellipsoid/spheroid geometry, tangent-plane frames, gravity, and
//! `Flightbag` EGM96 geoid undulation helpers without simulator dependencies.

use flightbag_core::egm96_undulation_m;
use glam::{DMat3, DVec3};

/// WGS84 semi-major axis, metres.
pub const WGS84_A: f64 = 6_378_137.0;
/// WGS84 flattening.
pub const WGS84_F: f64 = 1.0 / 298.257_223_563;

const POLAR_AXIS_EPSILON_M: f64 = 1e-6;

/// Vertical height datum selector across planetary bodies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VerticalDatumKind {
    /// Earth EGM96 mean sea level geoid.
    OrthometricMslEgm96,
    /// Geometric height above the declared reference ellipsoid.
    EllipsoidWgs84,
    /// Height above the IAU 1,737.4 km lunar reference sphere.
    LunarSphereIau,
}

/// Geodetic coordinates `(lat_rad, lon_rad, height_m)` relative to a body's reference ellipsoid.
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
    #[must_use]
    pub fn from_degrees(lat_deg: f64, lon_deg: f64, height_m: f64) -> Self {
        Self {
            lat_rad: lat_deg.to_radians(),
            lon_rad: lon_deg.to_radians(),
            height_m,
        }
    }

    /// Latitude in degrees.
    #[must_use]
    pub fn lat_deg(&self) -> f64 {
        self.lat_rad.to_degrees()
    }

    /// Longitude in degrees.
    #[must_use]
    pub fn lon_deg(&self) -> f64 {
        self.lon_rad.to_degrees()
    }
}

/// A celestial body's reference ellipsoid and central gravity field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BodyEllipsoid {
    /// Equatorial radius, metres.
    pub semi_major_m: f64,
    /// Flattening; `0.0` for a sphere.
    pub flattening: f64,
    /// Standard gravitational parameter, m³/s².
    pub mu_m3_s2: f64,
    /// Sidereal rotation rate, rad/s.
    pub omega_rad_s: f64,
    /// Unnormalised second zonal harmonic `J2`.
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

    /// The Moon as the IAU mean sphere (`1,737.4 km`).
    pub const MOON_IAU: Self = Self {
        semi_major_m: 1_737_400.0,
        flattening: 0.0,
        mu_m3_s2: 4.902_800_122_445_3e12,
        omega_rad_s: 2.661_699_5e-6,
        j2: 2.033_639_490e-4,
    };

    /// Mars on the IAU reference spheroid.
    pub const MARS_IAU: Self = Self {
        semi_major_m: 3_396_190.0,
        flattening: 1.0 / 169.894_447_223_611_8,
        mu_m3_s2: 4.282_837_2e13,
        omega_rad_s: 7.088_218_1e-5,
        j2: 1.960_45e-3,
    };

    /// Polar radius, metres.
    #[must_use]
    pub const fn semi_minor_m(&self) -> f64 {
        self.semi_major_m * (1.0 - self.flattening)
    }

    /// IUGG mean radius `(2a + b) / 3`, metres.
    #[must_use]
    pub const fn mean_radius_m(&self) -> f64 {
        (2.0 * self.semi_major_m + self.semi_minor_m()) / 3.0
    }

    /// First eccentricity squared.
    #[must_use]
    pub const fn eccentricity_squared(&self) -> f64 {
        self.flattening * (2.0 - self.flattening)
    }

    /// Converts a geodetic position to body-fixed metres.
    #[must_use]
    pub fn geodetic_to_fixed(&self, position: &Geodetic) -> DVec3 {
        let e2 = self.eccentricity_squared();
        let (sin_lat, cos_lat) = position.lat_rad.sin_cos();
        let (sin_lon, cos_lon) = position.lon_rad.sin_cos();
        let prime_vertical = self.semi_major_m / (1.0 - e2 * sin_lat * sin_lat).sqrt();
        let horizontal = (prime_vertical + position.height_m) * cos_lat;
        DVec3::new(
            horizontal * cos_lon,
            horizontal * sin_lon,
            (prime_vertical * (1.0 - e2) + position.height_m) * sin_lat,
        )
    }

    /// Converts body-fixed metres to a geodetic position (Heikkinen closed form).
    #[must_use]
    pub fn fixed_to_geodetic(&self, fixed: DVec3) -> Geodetic {
        let p = fixed.x.hypot(fixed.y);
        if self.flattening == 0.0 {
            return Geodetic {
                lat_rad: fixed.z.atan2(p),
                lon_rad: fixed.y.atan2(fixed.x),
                height_m: fixed.length() - self.semi_major_m,
            };
        }
        if p < POLAR_AXIS_EPSILON_M {
            let lat_rad = if fixed.z >= 0.0 {
                std::f64::consts::FRAC_PI_2
            } else {
                -std::f64::consts::FRAC_PI_2
            };
            return Geodetic {
                lat_rad,
                lon_rad: 0.0,
                height_m: fixed.z.abs() - self.semi_minor_m(),
            };
        }
        self.heikkinen(fixed, p)
    }

    fn heikkinen(&self, fixed: DVec3, p: f64) -> Geodetic {
        let a = self.semi_major_m;
        let b = self.semi_minor_m();
        let z = fixed.z;
        let a2 = a * a;
        let b2 = b * b;
        let e2 = self.eccentricity_squared();
        let ep2 = (a2 - b2) / b2;
        let z2 = z * z;
        let p2 = p * p;

        let f = 54.0 * b2 * z2;
        let g = p2 + (1.0 - e2) * z2 - e2 * (a2 - b2);
        let c = e2 * e2 * f * p2 / (g * g * g);
        let s = (1.0 + c + (c * c + 2.0 * c).sqrt()).cbrt();
        let k = s + 1.0 + 1.0 / s;
        let big_p = f / (3.0 * k * k * g * g);
        let q = (1.0 + 2.0 * e2 * e2 * big_p).sqrt();
        let r0_radicand = 0.5 * a2 * (1.0 + 1.0 / q)
            - big_p * (1.0 - e2) * z2 / (q * (1.0 + q))
            - 0.5 * big_p * p2;
        let r0 = -(big_p * e2 * p) / (1.0 + q) + r0_radicand.max(0.0).sqrt();
        let dp = p - e2 * r0;
        let u = (dp * dp + z2).sqrt();
        let v = (dp * dp + (1.0 - e2) * z2).sqrt();
        let z0 = b2 * z / (a * v);

        Geodetic {
            lat_rad: (z + ep2 * z0).atan2(p),
            lon_rad: fixed.y.atan2(fixed.x),
            height_m: u * (1.0 - b2 / (a * v)),
        }
    }

    /// Gravitational mass attraction including `J2` oblateness, m/s², in the body-fixed frame.
    #[must_use]
    pub fn attraction_fixed(&self, fixed: DVec3) -> DVec3 {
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

/// Converts a WGS84 geodetic position to ECEF metres.
#[must_use]
pub fn geodetic_to_ecef(position: &Geodetic) -> DVec3 {
    BodyEllipsoid::WGS84.geodetic_to_fixed(position)
}

/// Converts ECEF metres to a geodetic position on WGS84.
#[must_use]
pub fn ecef_to_geodetic(ecef: DVec3) -> Geodetic {
    BodyEllipsoid::WGS84.fixed_to_geodetic(ecef)
}

/// An East-North-Up tangent frame at a geodetic position, expressed in body-fixed axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalFrame {
    enu_to_ecef: DMat3,
}

impl LocalFrame {
    /// Tangent frame at `position`.
    #[must_use]
    pub fn at(position: &Geodetic) -> Self {
        let (sin_lat, cos_lat) = position.lat_rad.sin_cos();
        let (sin_lon, cos_lon) = position.lon_rad.sin_cos();
        let east = DVec3::new(-sin_lon, cos_lon, 0.0);
        let north = DVec3::new(-sin_lat * cos_lon, -sin_lat * sin_lon, cos_lat);
        let up = DVec3::new(cos_lat * cos_lon, cos_lat * sin_lon, sin_lat);
        Self {
            enu_to_ecef: DMat3::from_cols(east, north, up),
        }
    }

    /// Up (ellipsoid normal) axis in body-fixed coordinates.
    #[must_use]
    pub fn up(&self) -> DVec3 {
        self.enu_to_ecef.z_axis
    }

    /// Rotation taking ENU components to body-fixed components.
    #[must_use]
    pub fn enu_to_ecef(&self) -> DMat3 {
        self.enu_to_ecef
    }

    /// Expresses a body-fixed vector in ENU components.
    #[must_use]
    pub fn ecef_to_enu_vector(&self, ecef: DVec3) -> DVec3 {
        self.enu_to_ecef.transpose() * ecef
    }
}

/// EGM96 geoid undulation at `(lat_rad, lon_rad)` in metres (`h = H + N`).
#[must_use]
pub fn undulation_m(lat_rad: f64, lon_rad: f64) -> f64 {
    egm96_undulation_m(lat_rad, lon_rad)
}
