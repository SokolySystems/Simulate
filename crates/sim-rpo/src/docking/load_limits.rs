//! Interface load margin checks against SCM capture and latched fixity limits.

use glam::{DMat3, DVec3};
use serde::Serialize;

use super::mechanism_sources::{
    ASSUMED_FIXITY_RADIUS_M, FIXITY_COUNT, HOOK_COUNT, IN_LBF_TO_N_M, IN_TO_M, LBF_TO_N,
    MAGNET_HOLD_FORCE_N,
};
use super::mechanism_spec::HardCaptureSpec;
use super::telemetry::Peaks;
use super::vehicle::DockingBody;

/// Height of the SCM between its mating plane and the passive bulkhead where
/// its jaws hold the berthing pins (NASA Facts FS-2007-08-088-GSFC: 2 ft).
pub const SCM_HEIGHT_M: f64 = 24.0 * IN_TO_M;

/// Soft-capture in-plane lateral load limit (`1,000 lbf`).
pub const SCM_CAPTURE_LATERAL_LOAD_N: f64 = 1_000.0 * LBF_TO_N;

/// Soft-capture central-axis torsion limit (`15,000 in-lbf`).
pub const SCM_CAPTURE_TORSION_NM: f64 = 15_000.0 * IN_LBF_TO_N_M;

/// Controlled deorbit simultaneous fixity radial load per trunnion (`858 lbf`).
pub const SCM_DEORBIT_FIXITY_RADIAL_N: f64 = 858.0 * LBF_TO_N;

/// Controlled deorbit simultaneous fixity tangential load per trunnion (`407 lbf`).
pub const SCM_DEORBIT_FIXITY_TANGENTIAL_N: f64 = 407.0 * LBF_TO_N;

/// Controlled deorbit simultaneous fixity normal load per trunnion (`1,011 lbf`).
pub const SCM_DEORBIT_FIXITY_NORMAL_N: f64 = 1_011.0 * LBF_TO_N;

const CLOCKING_STEPS: usize = 24;

/// Margin reported when nothing loads the limit; finite so reports serialise.
pub const UNLOADED_MARGIN: f64 = 1.0e9;

fn margin(limit: f64, load: f64) -> f64 {
    if load > 0.0 {
        limit / load - 1.0
    } else {
        UNLOADED_MARGIN
    }
}

/// Peak soft-capture loads against SCM capture load cases (`200 lbf`, `1,000 lbf`, `15,000 in-lbf`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct CaptureLoadCheck {
    /// Largest normal load at any striker plate, pull or push, N.
    pub striker_normal_n: f64,
    /// Largest in-plane load, N.
    pub lateral_n: f64,
    /// Largest moment about the docking axis, `N m`.
    pub torsion_nm: f64,
    /// Largest moment about the in-plane axes, `N m`.
    pub bending_nm: f64,
    /// Margin of striker normal case (`200 lbf`).
    pub striker_margin: f64,
    /// Margin of in-plane lateral case (`1,000 lbf`).
    pub lateral_margin: f64,
    /// Margin of torsion case (`15,000 in-lbf` about docking axis).
    pub torsion_margin: f64,
    /// Margin of in-plane bending case (`15,000 in-lbf` about central in-plane axes).
    pub bending_margin: f64,
}

impl CaptureLoadCheck {
    /// Checks the soft-capture part of `peaks`.
    #[must_use]
    pub fn of(peaks: &Peaks) -> Self {
        let striker_normal_n = peaks
            .striker_tension_n
            .iter()
            .chain(&peaks.striker_compression_n)
            .copied()
            .fold(0.0, f64::max);
        let soft = &peaks.soft_capture;
        Self {
            striker_normal_n,
            lateral_n: soft.shear_n,
            torsion_nm: soft.torsion_nm,
            bending_nm: soft.bending_nm,
            striker_margin: margin(MAGNET_HOLD_FORCE_N, striker_normal_n),
            lateral_margin: margin(SCM_CAPTURE_LATERAL_LOAD_N, soft.shear_n),
            torsion_margin: margin(SCM_CAPTURE_TORSION_NM, soft.torsion_nm),
            bending_margin: margin(SCM_CAPTURE_TORSION_NM, soft.bending_nm),
        }
    }

    /// Smallest of the four margins.
    #[must_use]
    pub fn least_margin(&self) -> f64 {
        self.striker_margin
            .min(self.lateral_margin)
            .min(self.torsion_margin)
            .min(self.bending_margin)
    }
}

/// Force and moment the latched interface puts on the passive client at the SCM mating plane centre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InterfaceWrench {
    /// Force on client, N.
    pub force_n: DVec3,
    /// Moment on client about the plane centre, `N m`.
    pub moment_nm: DVec3,
}

/// Interface wrench of the rigidly mated stack under thrust on the servicer.
#[must_use]
pub fn mated_interface_wrench(
    servicer: &DockingBody,
    client: &DockingBody,
    thrust_body_n: DVec3,
    thrust_point_m: DVec3,
) -> InterfaceWrench {
    let scm_from_client = (DMat3::from_quat(client.port_rot)
        * DMat3::from_rotation_x(core::f64::consts::PI))
    .transpose();
    let scm_from_serv = DMat3::from_quat(servicer.port_rot).transpose();
    let client_cg = scm_from_client * (-client.port_m);
    let serv_cg = scm_from_serv * (-servicer.port_m);
    let shift = |x: DVec3| {
        DMat3::from_diagonal(DVec3::splat(x.length_squared()))
            - DMat3::from_cols(x * x.x, x * x.y, x * x.z)
    };
    let total = servicer.mass_kg + client.mass_kg;
    let cg = (client_cg * client.mass_kg + serv_cg * servicer.mass_kg) / total;
    let client_inertia = scm_from_client * client.inertia_kg_m2 * scm_from_client.transpose();
    let serv_inertia = scm_from_serv * servicer.inertia_kg_m2 * scm_from_serv.transpose();
    let inertia = client_inertia
        + shift(client_cg - cg) * client.mass_kg
        + serv_inertia
        + shift(serv_cg - cg) * servicer.mass_kg;
    let thrust = scm_from_serv * thrust_body_n;
    let at = serv_cg + scm_from_serv * thrust_point_m;
    let alpha = inertia.inverse() * (at - cg).cross(thrust);
    let client_accel = thrust / total + alpha.cross(client_cg - cg);
    let force_n = client_accel * client.mass_kg;
    InterfaceWrench {
        force_n,
        moment_nm: client_inertia * alpha + client_cg.cross(force_n),
    }
}

/// Largest fixity reactions and hook-preload reserve under one interface wrench.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FixityLoadCheck {
    /// Largest radial reaction at a fixity, N.
    pub radial_n: f64,
    /// Largest tangential reaction at a fixity, N.
    pub tangential_n: f64,
    /// Largest normal reaction at a fixity, N.
    pub normal_n: f64,
    /// Margin against `858 lbf`.
    pub radial_margin: f64,
    /// Margin against `407 lbf`.
    pub tangential_margin: f64,
    /// Margin against `1011 lbf`.
    pub normal_margin: f64,
    /// Least flange compression left at any hook station, N.
    pub flange_reserve_n: f64,
}

impl FixityLoadCheck {
    /// Resolves `wrench` into reactions at the three SCM fixities and checks margins.
    #[must_use]
    pub fn of(wrench: &InterfaceWrench, hard: &HardCaptureSpec) -> Self {
        let n = FIXITY_COUNT as f64;
        let radius = ASSUMED_FIXITY_RADIUS_M;
        let moment = wrench.moment_nm - (DVec3::Z * SCM_HEIGHT_M).cross(wrench.force_n);
        let (mut radial, mut tangential, mut normal) = (0.0_f64, 0.0_f64, 0.0_f64);
        for step in 0..CLOCKING_STEPS {
            let clock = core::f64::consts::TAU / n * (step as f64) / (CLOCKING_STEPS as f64);
            for k in 0..FIXITY_COUNT {
                let az = clock + core::f64::consts::TAU * (k as f64) / n;
                let (sin, cos) = libm::sincos(az);
                let (out, along) = (DVec3::new(cos, sin, 0.0), DVec3::new(-sin, cos, 0.0));
                let shear = DVec3::new(wrench.force_n.x, wrench.force_n.y, 0.0) / n;
                radial = radial.max(shear.dot(out).abs());
                tangential = tangential.max((shear.dot(along) + moment.z / (n * radius)).abs());
                let bending = 2.0 * (moment.x * sin - moment.y * cos) / (n * radius);
                normal = normal.max((wrench.force_n.z / n + bending).abs());
            }
        }
        let hooks = HOOK_COUNT as f64;
        let prying = 2.0 * libm::hypot(wrench.moment_nm.x, wrench.moment_nm.y)
            / (hooks * hard.hook_radius_m);
        Self {
            radial_n: radial,
            tangential_n: tangential,
            normal_n: normal,
            radial_margin: margin(SCM_DEORBIT_FIXITY_RADIAL_N, radial),
            tangential_margin: margin(SCM_DEORBIT_FIXITY_TANGENTIAL_N, tangential),
            normal_margin: margin(SCM_DEORBIT_FIXITY_NORMAL_N, normal),
            flange_reserve_n: hard.preload_n + wrench.force_n.z.min(0.0) / hooks - prying,
        }
    }

    /// Smallest of the three fixity margins.
    #[must_use]
    pub fn least_margin(&self) -> f64 {
        self.radial_margin
            .min(self.tangential_margin)
            .min(self.normal_margin)
    }
}
