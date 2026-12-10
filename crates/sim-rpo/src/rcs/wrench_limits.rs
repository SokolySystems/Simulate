//! Attitude and translation actuator envelopes derived from pure six-axis
//! RCS authority, reaction-wheel torque/momentum limits, and slew profiles.

use glam::{DMat3, DVec3};
use serde::Serialize;
use sim_orbital::STANDARD_GRAVITY_G0_M_S2;

use super::{AxisAuthority, RcsAuthority};

/// Share of available angular acceleration a slew profile plans on.
pub const SLEW_ACCEL_SHARE: f64 = 0.5;

/// Share of wheel momentum capacity a slew may use.
pub const SLEW_MOMENTUM_SHARE: f64 = 0.6;

/// Rate ceiling for thruster-couple slews, `rad/s` (`0.5 deg/s`).
pub const ASSUMED_THRUSTER_SLEW_RATE_RAD_S: f64 = 0.008_726_646_259_971_648;

/// Pure reaction-control force and torque limits along `[+X, -X, +Y, -Y, +Z, -Z]`
/// and the summed jet thrust fired to reach each.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RcsWrenchLimits {
    /// Largest torque-free force along each signed body axis, N.
    pub force_n: [f64; 6],
    /// Summed jet thrust fired at each force limit, N.
    pub force_fired_n: [f64; 6],
    /// Largest force-free torque about each signed body axis, `N m`.
    pub torque_nm: [f64; 6],
    /// Summed jet thrust fired at each torque limit, N.
    pub torque_fired_n: [f64; 6],
    /// Thruster exhaust velocity, `m/s`.
    pub exhaust_velocity_m_s: f64,
}

fn blend(wet: &[AxisAuthority; 6], dry: &[AxisAuthority; 6], f: f64) -> ([f64; 6], [f64; 6]) {
    let mut limit = [0.0; 6];
    let mut fired = [0.0; 6];
    for (((l, fi), w), d) in limit.iter_mut().zip(fired.iter_mut()).zip(wet).zip(dry) {
        *l = d.pure_n_or_nm + f * (w.pure_n_or_nm - d.pure_n_or_nm);
        *fi = d.fired_thrust_n + f * (w.fired_thrust_n - d.fired_thrust_n);
    }
    (limit, fired)
}

fn signed_components(v: DVec3) -> [(usize, f64); 3] {
    let slot = |axis: usize, c: f64| (2 * axis + usize::from(c < 0.0), c.abs());
    [slot(0, v.x), slot(1, v.y), slot(2, v.z)]
}

fn polytope_sum(v: DVec3, limit: &[f64; 6], weight: Option<&[f64; 6]>) -> f64 {
    signed_components(v)
        .into_iter()
        .map(|(slot, mag)| {
            let lim = limit.get(slot).copied().unwrap_or(0.0);
            let w = weight.map_or(1.0, |wt| wt.get(slot).copied().unwrap_or(0.0));
            if mag <= 0.0 {
                0.0
            } else if lim <= 1.0e-12 {
                f64::INFINITY
            } else {
                mag * w / lim
            }
        })
        .sum()
}

impl RcsWrenchLimits {
    /// Converts a six-axis [`RcsAuthority`] into wrench limits.
    #[must_use]
    pub fn from_authority(auth: &RcsAuthority, rcs_isp_s: f64) -> Self {
        let extract = |axes: &[AxisAuthority; 6]| {
            let mut limit = [0.0; 6];
            let mut fired = [0.0; 6];
            for ((l, fi), a) in limit.iter_mut().zip(fired.iter_mut()).zip(axes) {
                *l = a.pure_n_or_nm;
                *fi = a.fired_thrust_n;
            }
            (limit, fired)
        };
        let (force_n, force_fired_n) = extract(&auth.translation);
        let (torque_nm, torque_fired_n) = extract(&auth.rotation);
        Self {
            force_n,
            force_fired_n,
            torque_nm,
            torque_fired_n,
            exhaust_velocity_m_s: rcs_isp_s * STANDARD_GRAVITY_G0_M_S2,
        }
    }

    /// Interpolates limits between `wet` (`propellant_fraction = 1.0`) and `dry` (`0.0`).
    #[must_use]
    pub fn interpolate(
        wet: &RcsAuthority,
        dry: &RcsAuthority,
        propellant_fraction: f64,
        rcs_isp_s: f64,
    ) -> Self {
        let f = propellant_fraction.clamp(0.0, 1.0);
        let (force_n, force_fired_n) = blend(&wet.translation, &dry.translation, f);
        let (torque_nm, torque_fired_n) = blend(&wet.rotation, &dry.rotation, f);
        Self {
            force_n,
            force_fired_n,
            torque_nm,
            torque_fired_n,
            exhaust_velocity_m_s: rcs_isp_s * STANDARD_GRAVITY_G0_M_S2,
        }
    }

    /// Scales `force_body_n` back, keeping direction, until deliverable torque-free.
    #[must_use]
    pub fn achievable_force(&self, force_body_n: DVec3) -> DVec3 {
        let load = polytope_sum(force_body_n, &self.force_n, None);
        if load.is_finite() {
            force_body_n / load.max(1.0)
        } else {
            DVec3::ZERO
        }
    }

    /// Scales `torque_body_nm` back, keeping direction, until deliverable force-free.
    #[must_use]
    pub fn achievable_torque(&self, torque_body_nm: DVec3) -> DVec3 {
        let load = polytope_sum(torque_body_nm, &self.torque_nm, None);
        if load.is_finite() {
            torque_body_nm / load.max(1.0)
        } else {
            DVec3::ZERO
        }
    }

    /// Largest torque-free force along unit direction `dir_body`, N.
    #[must_use]
    pub fn force_limit_along(&self, dir_body: DVec3) -> f64 {
        let load = polytope_sum(dir_body, &self.force_n, None);
        if load.is_finite() && load > 0.0 {
            1.0 / load
        } else {
            0.0
        }
    }

    /// Smallest torque-free force over the six signed body directions, N.
    #[must_use]
    pub fn min_force_n(&self) -> f64 {
        self.force_n.iter().copied().fold(f64::INFINITY, f64::min)
    }

    /// Smallest force-free torque over the six signed body directions, `N m`.
    #[must_use]
    pub fn min_torque_nm(&self) -> f64 {
        self.torque_nm.iter().copied().fold(f64::INFINITY, f64::min)
    }

    /// Summed jet thrust fired to deliver an achievable `force_body_n`, N.
    #[must_use]
    pub fn fired_for_force(&self, force_body_n: DVec3) -> f64 {
        let fired = polytope_sum(force_body_n, &self.force_n, Some(&self.force_fired_n));
        if fired.is_finite() { fired } else { 0.0 }
    }

    /// Summed jet thrust fired to deliver an achievable `torque_body_nm`, N.
    #[must_use]
    pub fn fired_for_torque(&self, torque_body_nm: DVec3) -> f64 {
        let fired = polytope_sum(torque_body_nm, &self.torque_nm, Some(&self.torque_fired_n));
        if fired.is_finite() { fired } else { 0.0 }
    }

    /// Effective exhaust velocity accounting for canted/opposing jets, `m/s`.
    #[must_use]
    pub fn effective_exhaust_velocity_m_s(&self, force_body_n: DVec3) -> f64 {
        let fired = self.fired_for_force(force_body_n);
        let net = force_body_n.length();
        if fired <= 1.0e-12 || net <= 1.0e-12 {
            self.exhaust_velocity_m_s
        } else {
            self.exhaust_velocity_m_s * (net / fired).min(1.0)
        }
    }
}

/// Angular acceleration and rate limits for a slew profile about one axis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SlewLimits {
    /// Planned angular acceleration, `rad/s^2`.
    pub accel_rad_s2: f64,
    /// Rate ceiling, `rad/s`.
    pub rate_rad_s: f64,
}

impl SlewLimits {
    /// Reaction-wheel slew limits about an axis of inertia `inertia_kg_m2`.
    #[must_use]
    pub fn wheels(torque_nm: f64, momentum_nms: f64, inertia_kg_m2: f64) -> Self {
        let i = inertia_kg_m2.max(1.0e-9);
        Self {
            accel_rad_s2: SLEW_ACCEL_SHARE * torque_nm / i,
            rate_rad_s: SLEW_MOMENTUM_SHARE * momentum_nms / i,
        }
    }

    /// Thruster-couple slew limits about an axis of inertia `inertia_kg_m2`.
    #[must_use]
    pub fn thrusters(torque_nm: f64, inertia_kg_m2: f64) -> Self {
        Self {
            accel_rad_s2: SLEW_ACCEL_SHARE * torque_nm / inertia_kg_m2.max(1.0e-9),
            rate_rad_s: ASSUMED_THRUSTER_SLEW_RATE_RAD_S,
        }
    }

    /// Commanded rate for `angle_rad` remaining to stop smoothly on target.
    #[must_use]
    pub fn rate_for_remaining(&self, angle_rad: f64) -> f64 {
        libm::sqrt(2.0 * self.accel_rad_s2 * angle_rad.max(0.0)).min(self.rate_rad_s)
    }

    /// Duration of a rest-to-rest slew through `angle_rad`, s.
    #[must_use]
    pub fn duration_s(&self, angle_rad: f64) -> f64 {
        let (a, w) = (self.accel_rad_s2.max(1.0e-12), self.rate_rad_s.max(1.0e-12));
        let angle = angle_rad.abs();
        if angle <= w * w / a {
            2.0 * libm::sqrt(angle / a)
        } else {
            angle / w + w / a
        }
    }
}

/// Scalar moment of inertia about unit axis `axis`, `kg m^2`.
#[must_use]
pub fn inertia_about(inertia: DMat3, axis: DVec3) -> f64 {
    axis.dot(inertia * axis)
}

/// Propellant consumed by a rest-to-rest thruster slew through `angle_rad`, kg.
#[must_use]
pub fn thruster_slew_propellant_kg(
    limits: &RcsWrenchLimits,
    inertia_kg_m2: f64,
    angle_rad: f64,
) -> f64 {
    let torque = limits.min_torque_nm();
    if torque <= 0.0 || limits.exhaust_velocity_m_s <= 0.0 {
        return f64::INFINITY;
    }
    let slew = SlewLimits::thrusters(torque, inertia_kg_m2);
    let peak_rate = slew
        .rate_rad_s
        .min(libm::sqrt(slew.accel_rad_s2 * angle_rad.abs()));
    let fired_per_torque = limits
        .torque_fired_n
        .iter()
        .zip(&limits.torque_nm)
        .map(|(fired, torque)| fired / torque.max(1.0e-12))
        .fold(0.0, f64::max);
    2.0 * inertia_kg_m2 * peak_rate * fired_per_torque / limits.exhaust_velocity_m_s
}
