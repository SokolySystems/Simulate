//! Pure `f64` `SO(3)` quaternion strapdown attitude math, Gram-Schmidt mount caging, and
//! GNSS centripetal-acceleration-compensated gravity erection (zero indexing, zero `unsafe`).

/// 3D vector in ENU (`East, North, Up`) or Aircraft Body (`Right, Forward, Up`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    /// X component (`East` in ENU, `Right` in body).
    pub x: f64,
    /// Y component (`North` in ENU, `Forward` in body).
    pub y: f64,
    /// Z component (`Up` in ENU, `Up` in body).
    pub z: f64,
}

impl Vec3 {
    /// Constructs a new [`Vec3`].
    #[must_use]
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    /// Euclidean norm.
    #[must_use]
    pub fn length(self) -> f64 {
        (self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }

    /// Unit vector, or `None` if degenerate or non-finite.
    #[must_use]
    pub fn normalized(self) -> Option<Self> {
        let len = self.length();
        if !len.is_finite() || len < 1e-9 {
            return None;
        }
        Some(Self::new(self.x / len, self.y / len, self.z / len))
    }

    /// Dot product `self · rhs`.
    #[must_use]
    pub const fn dot(self, rhs: Self) -> f64 {
        self.x * rhs.x + self.y * rhs.y + self.z * rhs.z
    }

    /// Cross product `self × rhs`.
    #[must_use]
    pub const fn cross(self, rhs: Self) -> Self {
        Self::new(
            self.y * rhs.z - self.z * rhs.y,
            self.z * rhs.x - self.x * rhs.z,
            self.x * rhs.y - self.y * rhs.x,
        )
    }

    /// Component-wise addition.
    #[must_use]
    pub const fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }

    /// Scalar multiplication.
    #[must_use]
    pub const fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }
}

/// Orthonormal `3x3` mount rotation matrix mapping device screen coordinates (`+X` right edge,
/// `+Y` top edge, `+Z` out of screen) into Aircraft Body (`+X` right wing, `+Y` nose, `+Z` cabin up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MountMatrix {
    /// Row 0: Aircraft Right expressed in device screen coordinates.
    pub row_x: Vec3,
    /// Row 1: Aircraft Forward expressed in device screen coordinates.
    pub row_y: Vec3,
    /// Row 2: Aircraft Up expressed in device screen coordinates.
    pub row_z: Vec3,
}

impl Default for MountMatrix {
    fn default() -> Self {
        // Default 70° panel/yoke tilt facing the pilot (`Up` mostly `+Y_s`, `Forward` mostly `-Z_s`).
        Self::from_wings_level_specific_force(Vec3::new(0.0, 0.939_692_6, 0.342_020_1)).unwrap_or(
            Self {
                row_x: Vec3::new(1.0, 0.0, 0.0),
                row_y: Vec3::new(0.0, 1.0, 0.0),
                row_z: Vec3::new(0.0, 0.0, 1.0),
            },
        )
    }
}

impl MountMatrix {
    /// Builds a gimbal-lock-free `SO(3)` mount matrix from a wings-level specific-force vector
    /// measured in device screen coordinates (`0°` flat kneeboard through `90°` vertical panel).
    #[must_use]
    pub fn from_wings_level_specific_force(f_screen: Vec3) -> Option<Self> {
        let up = f_screen.normalized()?;
        // `+X_screen` points toward the right wing across all panel/yoke/lap tilt angles;
        // fallback to `(0, -1, 0)` only if someone mounts the iPad sideways on a side window (`|up.x| > 0.95`).
        let ref_right = if up.x.abs() < 0.95 {
            Vec3::new(1.0, 0.0, 0.0)
        } else {
            Vec3::new(0.0, -1.0, 0.0)
        };
        let forward = up.cross(ref_right).normalized()?;
        let right = forward.cross(up).normalized()?;
        Some(Self {
            row_x: right,
            row_y: forward,
            row_z: up,
        })
    }

    /// Rotates a vector from device screen coordinates into Aircraft Body coordinates.
    #[must_use]
    pub const fn apply(self, v_screen: Vec3) -> Vec3 {
        Vec3::new(
            self.row_x.dot(v_screen),
            self.row_y.dot(v_screen),
            self.row_z.dot(v_screen),
        )
    }
}

/// Unit quaternion rotating Aircraft Body `(Right, Forward, Up)` into Local ENU `(East, North, Up)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat64 {
    /// Scalar part.
    pub w: f64,
    /// Vector X.
    pub x: f64,
    /// Vector Y.
    pub y: f64,
    /// Vector Z.
    pub z: f64,
}

impl Default for Quat64 {
    fn default() -> Self {
        Self {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }
}

impl Quat64 {
    /// Constructs `q_enu_from_body` from aviation Euler angles (`heading_true_deg` clockwise from North,
    /// `pitch_deg` nose-up, `roll_deg` right-wing-down).
    #[must_use]
    pub fn from_aviation_euler(heading_true_deg: f64, pitch_deg: f64, roll_deg: f64) -> Self {
        let psi = heading_true_deg.to_radians();
        let theta = pitch_deg.to_radians();
        let phi = roll_deg.to_radians();
        // Rotate ENU <- Yaw(-psi around +Z) <- Pitch(+theta around +X) <- Roll(+phi around +Y).
        let q_yaw = Self::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), -psi);
        let q_pitch = Self::from_axis_angle(Vec3::new(1.0, 0.0, 0.0), theta);
        let q_roll = Self::from_axis_angle(Vec3::new(0.0, 1.0, 0.0), phi);
        q_yaw.mul(q_pitch).mul(q_roll).normalized()
    }

    /// Extracts aviation `(heading_true_deg, pitch_deg, roll_deg)` from `q_enu_from_body`.
    #[must_use]
    pub fn to_aviation_euler(self) -> (f64, f64, f64) {
        let fwd_enu = self.rotate_body_to_enu(Vec3::new(0.0, 1.0, 0.0));
        let right_enu = self.rotate_body_to_enu(Vec3::new(1.0, 0.0, 0.0));
        let up_enu = self.rotate_body_to_enu(Vec3::new(0.0, 0.0, 1.0));

        let pitch_rad = fwd_enu.z.clamp(-1.0, 1.0).asin();
        let heading_rad = fwd_enu.x.atan2(fwd_enu.y);
        let heading_deg = heading_rad.to_degrees().rem_euclid(360.0);

        // Project `right_enu` and `up_enu` onto the vertical plane normal to `fwd_enu` for roll.
        let horiz_right = Vec3::new(heading_rad.cos(), -heading_rad.sin(), 0.0);
        let level_up = horiz_right
            .cross(fwd_enu)
            .normalized()
            .unwrap_or(Vec3::new(0.0, 0.0, 1.0));
        let sin_roll = -right_enu.dot(level_up);
        let cos_roll = up_enu.dot(level_up);
        let roll_deg = sin_roll.atan2(cos_roll).to_degrees();
        (heading_deg, pitch_rad.to_degrees(), roll_deg)
    }

    /// Axis-angle unit quaternion.
    #[must_use]
    pub fn from_axis_angle(axis: Vec3, angle_rad: f64) -> Self {
        let half = 0.5 * angle_rad;
        let s = half.sin();
        Self {
            w: half.cos(),
            x: axis.x * s,
            y: axis.y * s,
            z: axis.z * s,
        }
    }

    /// Hamilton product `self * rhs`.
    #[must_use]
    pub const fn mul(self, rhs: Self) -> Self {
        Self {
            w: self.w * rhs.w - self.x * rhs.x - self.y * rhs.y - self.z * rhs.z,
            x: self.w * rhs.x + self.x * rhs.w + self.y * rhs.z - self.z * rhs.y,
            y: self.w * rhs.y - self.x * rhs.z + self.y * rhs.w + self.z * rhs.x,
            z: self.w * rhs.z + self.x * rhs.y - self.y * rhs.x + self.z * rhs.w,
        }
    }

    /// Unit conjugate (`q_body_from_enu`).
    #[must_use]
    pub const fn conjugate(self) -> Self {
        Self {
            w: self.w,
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    /// Normalizes to unit length.
    #[must_use]
    pub fn normalized(self) -> Self {
        let n = (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        if !n.is_finite() || n < 1e-12 {
            return Self::default();
        }
        Self {
            w: self.w / n,
            x: self.x / n,
            y: self.y / n,
            z: self.z / n,
        }
    }

    /// Rotates a vector from Aircraft Body to Local ENU.
    #[must_use]
    pub fn rotate_body_to_enu(self, v: Vec3) -> Vec3 {
        let qv = Self {
            w: 0.0,
            x: v.x,
            y: v.y,
            z: v.z,
        };
        let out = self.mul(qv).mul(self.conjugate());
        Vec3::new(out.x, out.y, out.z)
    }

    /// Rotates a vector from Local ENU into Aircraft Body.
    #[must_use]
    pub fn rotate_enu_to_body(self, v: Vec3) -> Vec3 {
        self.conjugate().rotate_body_to_enu(v)
    }

    /// Normalized linear / spherical blend toward `target` with weight `alpha` in `0.0..=1.0`.
    #[must_use]
    pub fn nlerp(self, target: Self, alpha: f64) -> Self {
        let t = alpha.clamp(0.0, 1.0);
        let dot = self.w * target.w + self.x * target.x + self.y * target.y + self.z * target.z;
        let sign = if dot < 0.0 { -1.0 } else { 1.0 };
        Self {
            w: self.w * (1.0 - t) + target.w * sign * t,
            x: self.x * (1.0 - t) + target.x * sign * t,
            y: self.y * (1.0 - t) + target.y * sign * t,
            z: self.z * (1.0 - t) + target.z * sign * t,
        }
        .normalized()
    }

    /// Advances `q_enu_from_body` by body angular rate `omega_body_rps` over `dt_s` on `SO(3)`.
    #[must_use]
    pub fn integrate_body_rate(self, omega_body_rps: Vec3, dt_s: f64) -> Self {
        let mag = omega_body_rps.length();
        if !mag.is_finite() || !dt_s.is_finite() || dt_s <= 0.0 || mag < 1e-9 {
            return self;
        }
        let axis = Vec3::new(
            omega_body_rps.x / mag,
            omega_body_rps.y / mag,
            omega_body_rps.z / mag,
        );
        let dq = Self::from_axis_angle(axis, mag * dt_s);
        self.mul(dq).normalized()
    }
}
