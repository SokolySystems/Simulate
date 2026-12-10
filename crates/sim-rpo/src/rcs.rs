//! Reaction-control thruster placement, six-axis pure force/torque authority
//! about a vehicle's centre of gravity, and actuator slew/wrench envelopes.

mod wrench_limits;

use glam::DVec3;
use serde::Serialize;

pub use wrench_limits::{
    ASSUMED_THRUSTER_SLEW_RATE_RAD_S, RcsWrenchLimits, SLEW_ACCEL_SHARE, SLEW_MOMENTUM_SHARE,
    SlewLimits, inertia_about, thruster_slew_propellant_kg,
};

/// Vehicle mass properties evaluated by [`rcs_authority`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RcsMassProperties {
    /// Total spacecraft mass (`kg`).
    pub mass_kg: f64,
    /// Centre of gravity in the body frame (`m`).
    #[serde(with = "sim_orbital::serde_dvec3")]
    pub cg_m: DVec3,
    /// Principal or diagonal moments of inertia `[Ixx, Iyy, Izz]` about `cg_m` (`kg*m^2`).
    pub inertia_diagonal_kg_m2: [f64; 3],
}

/// One reaction-control thruster.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RcsThruster {
    /// Nozzle exit position in the body frame (`m`).
    #[serde(with = "sim_orbital::serde_dvec3")]
    pub position_m: DVec3,
    /// Unit direction of the force the thruster applies to the vehicle.
    #[serde(with = "sim_orbital::serde_dvec3")]
    pub force_direction: DVec3,
    /// Steady-state vacuum thrust (`N`).
    pub thrust_n: f64,
}

/// Corner of the bus a four-thruster pod sits on.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RcsPod {
    /// Pod name used for USD prims.
    pub name: &'static str,
    /// Pod origin in the body frame (`m`).
    #[serde(with = "sim_orbital::serde_dvec3")]
    pub position_m: DVec3,
    /// Turn of the roll jet's nozzle axis away from tangent toward the pod's
    /// own `Z` side, about body `Y` (`deg`).
    pub roll_jet_cant_deg: f64,
    /// Turn of the `Z` jet's nozzle axis toward the pod's own `X` side, about
    /// body `Y` (`deg`).
    pub z_jet_cant_deg: f64,
}

impl RcsPod {
    /// Nozzle (plume) axes of the pod's four thrusters on a bus whose
    /// mid-length is at `bus_mid_y_m`.
    #[must_use]
    pub fn nozzle_axes(&self, bus_mid_y_m: f64) -> [DVec3; 4] {
        let [x, y, z, roll] = pod_nozzle_axes(
            self.position_m.x.signum(),
            pod_y_sign(self, bus_mid_y_m),
            self.position_m.z.signum(),
        );
        let from_z = libm::atan2(roll.x.abs(), roll.z.abs());
        let turned = from_z - self.roll_jet_cant_deg.to_radians();
        let (s, c) = libm::sincos(turned);
        let roll = DVec3::new(roll.x.signum() * s, 0.0, roll.z.signum() * c);
        let (s, c) = libm::sincos(self.z_jet_cant_deg.to_radians());
        let z = DVec3::new(self.position_m.x.signum() * s, 0.0, z.z * c);
        [x, y, z, roll]
    }
}

/// Nozzle (plume) axes of four thrusters in a pod at outward corner signs `(sx, sy, sz)`.
///
/// Forward `+Y` thrusters cant 24 deg outward to clear the target bulkhead;
/// the fourth thruster is a canted tangential roll jet about body `Y`.
#[must_use]
pub fn pod_nozzle_axes(sx: f64, sy: f64, sz: f64) -> [DVec3; 4] {
    [
        DVec3::new(sx, 0.0, 0.0),
        if sy > 0.0 {
            DVec3::new(sx * 0.28, sy * 0.92, sz * 0.28).normalize()
        } else {
            DVec3::new(0.0, sy, 0.0)
        },
        DVec3::new(0.0, 0.0, sz),
        DVec3::new(-sx * 0.35, 0.0, sz * 0.94).normalize(),
    ]
}

/// Sign of the pod's `Y`-facing thruster (`+1.0` if forward of `bus_mid_y_m`).
#[must_use]
pub fn pod_y_sign(pod: &RcsPod, bus_mid_y_m: f64) -> f64 {
    if pod.position_m.y > bus_mid_y_m {
        1.0
    } else {
        -1.0
    }
}

const NOZZLE_EXIT_OFFSET_M: f64 = 0.14;

/// Expands pods into individual thrusters of `thrust_n` each.
#[must_use]
pub fn pod_thrusters(pods: &[RcsPod], bus_mid_y_m: f64, thrust_n: f64) -> Vec<RcsThruster> {
    let mut out = Vec::with_capacity(pods.len() * 4);
    for pod in pods {
        for nozzle in pod.nozzle_axes(bus_mid_y_m) {
            out.push(RcsThruster {
                position_m: pod.position_m + nozzle * NOZZLE_EXIT_OFFSET_M,
                force_direction: -nozzle,
                thrust_n,
            });
        }
    }
    out
}

/// Authority along one signed body axis.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct AxisAuthority {
    /// Largest pure force or torque with zero cross-axis wrench (`N` or `N m`).
    pub pure_n_or_nm: f64,
    /// Resulting acceleration (`m/s^2` or `rad/s^2`).
    pub accel: f64,
    /// Cross-axis force (`N`) plus torque (`N m`) residual left by the solver.
    pub residual: f64,
    /// Duty-weighted summed thrust fired across active jets (`N`).
    pub fired_thrust_n: f64,
}

impl AxisAuthority {
    const NONE: Self = Self {
        pure_n_or_nm: 0.0,
        accel: 0.0,
        residual: 0.0,
        fired_thrust_n: 0.0,
    };
}

/// Six-axis control authority of a thruster set about a given centre of gravity.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct RcsAuthority {
    /// Mass the accelerations are quoted for (`kg`).
    pub mass_kg: f64,
    /// Pure translation authority along `[+X, -X, +Y, -Y, +Z, -Z]`.
    pub translation: [AxisAuthority; 6],
    /// Pure torque authority about `[+X, -X, +Y, -Y, +Z, -Z]`.
    pub rotation: [AxisAuthority; 6],
}

impl RcsAuthority {
    /// No thrusters: every authority zero.
    pub const NONE: Self = Self {
        mass_kg: 0.0,
        translation: [AxisAuthority::NONE; 6],
        rotation: [AxisAuthority::NONE; 6],
    };

    /// Smallest pure-translation acceleration over the six directions (`m/s^2`).
    #[must_use]
    pub fn min_translation_accel_m_s2(&self) -> f64 {
        self.translation
            .iter()
            .fold(f64::INFINITY, |m, a| m.min(a.accel))
    }

    /// Smallest pure-translation acceleration along the docking axis (`+Y`/`-Y`, `m/s^2`).
    #[must_use]
    pub fn min_axial_accel_m_s2(&self) -> f64 {
        let [_, _, fwd, aft, _, _] = self.translation;
        fwd.accel.min(aft.accel)
    }

    /// Smallest pure angular acceleration over the six directions (`rad/s^2`).
    #[must_use]
    pub fn min_angular_accel_rad_s2(&self) -> f64 {
        self.rotation
            .iter()
            .fold(f64::INFINITY, |m, a| m.min(a.accel))
    }
}

const SIGNED_AXES: [DVec3; 6] = [
    DVec3::X,
    DVec3::NEG_X,
    DVec3::Y,
    DVec3::NEG_Y,
    DVec3::Z,
    DVec3::NEG_Z,
];

/// Computes pure-force and pure-torque authority of `thrusters` about `props`.
#[must_use]
pub fn rcs_authority(thrusters: &[RcsThruster], props: &RcsMassProperties) -> RcsAuthority {
    let wrenches: Vec<(DVec3, DVec3)> = thrusters
        .iter()
        .map(|t| {
            let f = t.force_direction * t.thrust_n;
            (f, (t.position_m - props.cg_m).cross(f))
        })
        .collect();
    let inertia = props.inertia_diagonal_kg_m2;
    let mut translation = [AxisAuthority::NONE; 6];
    let mut rotation = translation;
    for ((axis, t_out), (r_out, i_axis)) in SIGNED_AXES
        .iter()
        .zip(translation.iter_mut())
        .zip(rotation.iter_mut().zip(inertia.iter().flat_map(|i| [i, i])))
    {
        let (force, residual, fired_thrust_n) = max_pure_wrench(&wrenches, *axis, true);
        *t_out = AxisAuthority {
            pure_n_or_nm: force,
            accel: force / props.mass_kg.max(1.0e-9),
            residual,
            fired_thrust_n,
        };
        let (torque, residual, fired_thrust_n) = max_pure_wrench(&wrenches, *axis, false);
        *r_out = AxisAuthority {
            pure_n_or_nm: torque,
            accel: torque / i_axis.max(1.0e-9),
            residual,
            fired_thrust_n,
        };
    }
    RcsAuthority {
        mass_kg: props.mass_kg,
        translation,
        rotation,
    }
}

fn max_pure_wrench(wrenches: &[(DVec3, DVec3)], axis: DVec3, force_mode: bool) -> (f64, f64, f64) {
    let n = wrenches.len();
    let gain: Vec<f64> = wrenches
        .iter()
        .map(|(f, t)| if force_mode { f.dot(axis) } else { t.dot(axis) })
        .collect();
    let residual = |u: &[f64]| -> (DVec3, DVec3) {
        let mut f_sum = DVec3::ZERO;
        let mut t_sum = DVec3::ZERO;
        for ((f, t), ui) in wrenches.iter().zip(u) {
            f_sum += *f * *ui;
            t_sum += *t * *ui;
        }
        if force_mode {
            (f_sum - axis * f_sum.dot(axis), t_sum)
        } else {
            (f_sum, t_sum - axis * t_sum.dot(axis))
        }
    };
    let lipschitz: f64 = wrenches
        .iter()
        .map(|(f, t)| f.length_squared() + t.length_squared())
        .sum::<f64>()
        .max(1.0e-9);
    let rho = 1.0_f64;
    let step = 1.0 / (rho * lipschitz);
    let mut u = vec![0.0_f64; n];
    let (mut y_f, mut y_t) = (DVec3::ZERO, DVec3::ZERO);
    let mut previous = f64::NEG_INFINITY;
    for _ in 0..400_u32 {
        for _ in 0..60_u32 {
            let (rf, rt) = residual(&u);
            let (gf, gt) = (y_f + rf * rho, y_t + rt * rho);
            for ((ui, (f, t)), g) in u.iter_mut().zip(wrenches).zip(&gain) {
                let (cf, ct) = if force_mode {
                    (*f - axis * f.dot(axis), *t)
                } else {
                    (*f, *t - axis * t.dot(axis))
                };
                let grad = -*g + cf.dot(gf) + ct.dot(gt);
                *ui = (*ui - step * grad).clamp(0.0, 1.0);
            }
        }
        let (rf, rt) = residual(&u);
        y_f += rf * rho;
        y_t += rt * rho;
        let objective: f64 = gain.iter().zip(&u).map(|(g, ui)| g * ui).sum();
        if (objective - previous).abs() < 1.0e-7 && rf.length() + rt.length() < 1.0e-6 {
            break;
        }
        previous = objective;
    }
    let (rf, rt) = residual(&u);
    let value = gain.iter().zip(&u).map(|(g, ui)| g * ui).sum::<f64>();
    let fired: f64 = wrenches
        .iter()
        .zip(&u)
        .map(|((f, _), ui)| f.length() * ui)
        .sum();
    (value.max(0.0), rf.length() + rt.length(), fired)
}
