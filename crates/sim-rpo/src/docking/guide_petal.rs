//! Contact between a point of one body and a guide petal of another, and the
//! force law of any contact point of the docking interface.

use glam::DVec3;

use super::mechanism_spec::{ContactLaw, PetalSpec};

/// One guide petal in its ring's frame, whose `z` axis is the ring axis and
/// whose origin is the centre of the mating plane.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GuidePetal {
    /// Azimuth of the petal mid-plane about `z`, rad.
    pub azimuth_rad: f64,
    /// `+1.0` when the petal rises toward `+z`, `-1.0` toward `-z`.
    pub direction: f64,
}

/// A point found inside a petal's contact shell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PetalHit {
    /// Penetration below the nearest petal surface, m.
    pub depth_m: f64,
    /// Unit normal of that surface in the ring frame, out of the petal.
    pub normal: DVec3,
}

fn wrap_pi(angle: f64) -> f64 {
    libm::atan2(libm::sin(angle), libm::cos(angle))
}

impl PetalSpec {
    /// Half azimuth span of a petal at height `h` above its root.
    #[must_use]
    pub fn half_angle_at(&self, height_m: f64) -> f64 {
        let s = (height_m / self.height_m).clamp(0.0, 1.0);
        self.root_half_angle_rad + (self.tip_half_angle_rad - self.root_half_angle_rad) * s
    }

    /// Cone radius at height `h` above the mating plane.
    #[must_use]
    pub fn radius_at(&self, height_m: f64) -> f64 {
        self.base_radius_m - height_m * self.cone_tan
    }

    /// Point of a petal's side edge (`side = +-1`) at height `h`, ring frame.
    #[must_use]
    pub fn edge_point(&self, petal: &GuidePetal, side: f64, height_m: f64) -> DVec3 {
        let az = petal.azimuth_rad + side * self.half_angle_at(height_m);
        let r = self.radius_at(height_m);
        DVec3::new(
            r * libm::cos(az),
            r * libm::sin(az),
            petal.direction * height_m,
        )
    }

    /// Tests `point` (ring frame) against `petal`.
    #[must_use]
    pub fn hit(&self, petal: &GuidePetal, point: DVec3) -> Option<PetalHit> {
        let h = petal.direction * point.z;
        if h <= 0.0 || h >= self.height_m {
            return None;
        }
        let rho = libm::hypot(point.x, point.y);
        if rho <= 1.0e-9 {
            return None;
        }
        let az = libm::atan2(point.y, point.x);
        let d_az = wrap_pi(az - petal.azimuth_rad);
        let lean = rho * (self.root_half_angle_rad - self.tip_half_angle_rad) / self.height_m;
        let side_norm = libm::sqrt(1.0 + lean * lean);
        let side_depth = (self.half_angle_at(h) - d_az.abs()) * rho / side_norm;
        let cone_norm = libm::sqrt(1.0 + self.cone_tan * self.cone_tan);
        let face_depth = (self.radius_at(h) - rho) / cone_norm;
        if side_depth <= 0.0 || face_depth <= 0.0 || face_depth >= self.shell_depth_m {
            return None;
        }
        let radial = DVec3::new(point.x / rho, point.y / rho, 0.0);
        if face_depth <= side_depth {
            let normal = (radial + DVec3::Z * (petal.direction * self.cone_tan)) / cone_norm;
            Some(PetalHit {
                depth_m: face_depth,
                normal,
            })
        } else {
            let tangent = DVec3::new(-radial.y, radial.x, 0.0);
            let normal =
                (tangent * d_az.signum() + DVec3::Z * (petal.direction * lean)) / side_norm;
            Some(PetalHit {
                depth_m: side_depth,
                normal,
            })
        }
    }
}

impl ContactLaw {
    /// Hunt-Crossley normal force plus smoothed Coulomb friction on the intruding point.
    #[must_use]
    pub fn force(&self, depth_m: f64, normal: DVec3, relative_velocity: DVec3) -> DVec3 {
        if depth_m <= 0.0 {
            return DVec3::ZERO;
        }
        let closing = -relative_velocity.dot(normal);
        let elastic = self.stiffness * libm::pow(depth_m, self.exponent);
        let normal_force = (elastic * (1.0 + self.damping_s_m * closing)).max(0.0);
        let sliding = relative_velocity + normal * closing;
        let speed = libm::sqrt(
            sliding.length_squared() + self.friction_speed_m_s * self.friction_speed_m_s,
        );
        normal * normal_force - sliding * (self.friction * normal_force / speed)
    }
}
