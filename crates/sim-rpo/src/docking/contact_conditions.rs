//! Initial contact conditions of the `54" LIDS` / SCM capture envelope
//! (`0.05..=0.15 ft/s` closing, `0.15 ft/s` lateral, `0.15 deg/s` per axis,
//! `3.2 in` radial, `3.0 deg` roll and XY RSS tilt) and the vehicle states
//! that realise them.

use glam::{DMat3, DQuat, DVec3};
use serde::Serialize;

use super::frames::{Frame, MechanismFrames};
use super::interface_forces::{ContactLayout, MechanismInputs};
use super::mechanism_sources::{FT_TO_M, IN_TO_M};
use super::mechanism_spec::MechanismSpec;
use super::sequence::DockingPhase;
use super::telemetry::measure;
use super::vehicle::{BodyState, DockingBody};

const START_CLEARANCE_M: f64 = 0.0005;
const SEARCH_STEP_M: f64 = 0.0005;

const LIDS_CLOSING_RATE_MIN_M_S: f64 = 0.05 * FT_TO_M;
const LIDS_CLOSING_RATE_MAX_M_S: f64 = 0.15 * FT_TO_M;
const LIDS_LATERAL_RATE_MAX_M_S: f64 = 0.15 * FT_TO_M;
const LIDS_ANGULAR_RATE_MAX_DEG_S: f64 = 0.15;
const LIDS_RADIAL_MISALIGNMENT_MAX_M: f64 = 3.2 * IN_TO_M;
const LIDS_ANGULAR_Z_MAX_DEG: f64 = 3.0;
const LIDS_ANGULAR_XY_RSS_MAX_DEG: f64 = 3.0;

/// Six-axis soft-capture initial contact envelope limits.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ContactEnvelope {
    /// Lowest closing rate, `m/s`.
    pub closing_min_m_s: f64,
    /// Highest closing rate, `m/s`.
    pub closing_max_m_s: f64,
    /// Highest lateral rate at the interface, `m/s`.
    pub lateral_rate_max_m_s: f64,
    /// Highest angular rate about each axis, `deg/s`.
    pub angular_rate_max_deg_s: f64,
    /// Largest lateral misalignment, m.
    pub lateral_max_m: f64,
    /// Largest misalignment about the docking axis, deg.
    pub roll_max_deg: f64,
    /// Largest vector sum of misalignments about the in-plane axes, deg.
    pub tilt_max_deg: f64,
}

impl ContactEnvelope {
    /// Standard `54" LIDS` / SCM initial contact design-to limits (`Tab 1-1`).
    pub const TAB_1_1: Self = Self {
        closing_min_m_s: LIDS_CLOSING_RATE_MIN_M_S,
        closing_max_m_s: LIDS_CLOSING_RATE_MAX_M_S,
        lateral_rate_max_m_s: LIDS_LATERAL_RATE_MAX_M_S,
        angular_rate_max_deg_s: LIDS_ANGULAR_RATE_MAX_DEG_S,
        lateral_max_m: LIDS_RADIAL_MISALIGNMENT_MAX_M,
        roll_max_deg: LIDS_ANGULAR_Z_MAX_DEG,
        tilt_max_deg: LIDS_ANGULAR_XY_RSS_MAX_DEG,
    };

    /// Whether `case` lies inside the limits.
    #[must_use]
    pub fn contains(&self, case: &ContactCase) -> bool {
        let tol = 1.0 + 1.0e-9;
        (self.closing_min_m_s / tol..=self.closing_max_m_s * tol).contains(&case.closing_m_s)
            && case.lateral_rate_m_s.length() <= self.lateral_rate_max_m_s * tol
            && case.angular_rate_deg_s.abs().max_element() <= self.angular_rate_max_deg_s * tol
            && case.lateral_m.length() <= self.lateral_max_m * tol
            && case.roll_deg.abs() <= self.roll_max_deg * tol
            && case.tilt_deg.length() <= self.tilt_max_deg * tol
    }

    /// Generates a contact case with each parameter scaled by `fraction`.
    #[must_use]
    pub fn case(&self, fraction: f64, signs: &CaseDirections) -> ContactCase {
        let polar = |r: f64, az: f64| glam::DVec2::new(r * libm::cos(az), r * libm::sin(az));
        ContactCase {
            closing_m_s: self.closing_min_m_s
                + (self.closing_max_m_s - self.closing_min_m_s) * signs.closing,
            lateral_rate_m_s: polar(
                fraction * self.lateral_rate_max_m_s,
                signs.lateral_rate_azimuth_rad,
            ),
            angular_rate_deg_s: signs.angular_rate_signs * (fraction * self.angular_rate_max_deg_s),
            lateral_m: polar(fraction * self.lateral_max_m, signs.lateral_azimuth_rad),
            roll_deg: fraction * self.roll_max_deg * signs.roll_sign,
            tilt_deg: polar(fraction * self.tilt_max_deg, signs.tilt_azimuth_rad),
        }
    }
}

/// Directions that turn scalar limits into one contact case.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaseDirections {
    /// Position of the closing rate between its bounds, `0..=1`.
    pub closing: f64,
    /// Azimuth of lateral misalignment, rad.
    pub lateral_azimuth_rad: f64,
    /// Azimuth of lateral rate, rad.
    pub lateral_rate_azimuth_rad: f64,
    /// Azimuth of tilt axis, rad.
    pub tilt_azimuth_rad: f64,
    /// Sign of roll misalignment.
    pub roll_sign: f64,
    /// Sign or fraction of angular rate on each axis.
    pub angular_rate_signs: DVec3,
}

/// One set of initial contact conditions in the SCM frame.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct ContactCase {
    /// Closing rate of the ring centre toward the passive interface, `m/s`.
    pub closing_m_s: f64,
    /// Lateral rate of the ring centre, `m/s`.
    #[serde(skip)]
    pub lateral_rate_m_s: glam::DVec2,
    /// Angular rate of servicer relative to target, `deg/s`.
    #[serde(skip)]
    pub angular_rate_deg_s: DVec3,
    /// Lateral misalignment of the ring centre, m.
    #[serde(skip)]
    pub lateral_m: glam::DVec2,
    /// Misalignment about the docking axis, deg.
    pub roll_deg: f64,
    /// Misalignment about the in-plane axes, deg.
    #[serde(skip)]
    pub tilt_deg: glam::DVec2,
}

impl ContactCase {
    /// Perfectly aligned approach at `closing_m_s`.
    #[must_use]
    pub fn aligned(closing_m_s: f64) -> Self {
        Self {
            closing_m_s,
            lateral_rate_m_s: glam::DVec2::ZERO,
            angular_rate_deg_s: DVec3::ZERO,
            lateral_m: glam::DVec2::ZERO,
            roll_deg: 0.0,
            tilt_deg: glam::DVec2::ZERO,
        }
    }

    fn rotation(&self) -> DQuat {
        DQuat::from_rotation_z(self.roll_deg.to_radians())
            * DQuat::from_scaled_axis(DVec3::new(
                self.tilt_deg.x.to_radians(),
                self.tilt_deg.y.to_radians(),
                0.0,
            ))
    }
}

fn touches(spec: &MechanismSpec, layout: &ContactLayout, rot: DMat3, at: DVec3) -> bool {
    let still = |origin, rot| Frame {
        origin,
        rot,
        vel: DVec3::ZERO,
        omega: DVec3::ZERO,
    };
    let scm = still(DVec3::ZERO, DMat3::IDENTITY);
    let ring = still(at, rot);
    let port = still(at - rot.z_axis * spec.hexapod.ready_extension_m, rot);
    let frames = MechanismFrames {
        servicer: port,
        client: scm,
        port,
        ring,
        scm,
    };
    let held = spec.hexapod.length_at(spec.hexapod.ready_extension_m);
    let sample = measure(&MechanismInputs {
        spec,
        layout,
        frames: &frames,
        held_m: [held; 6],
        phase: DockingPhase::Ready,
        phase_time_s: 0.0,
    });
    sample.ring_contact_n > 0.0
}

/// Vehicle states placing the servicer's ring just short of first touch
/// under `case`.
#[must_use]
pub fn states_at_first_contact(
    servicer: &DockingBody,
    client: &DockingBody,
    spec: &MechanismSpec,
    case: &ContactCase,
) -> (BodyState, BodyState) {
    let layout = ContactLayout::new(spec);
    let scm_rot = client.port_rot * DQuat::from_rotation_x(core::f64::consts::PI);
    let scm_in_world = DMat3::from_quat(scm_rot);
    let ring_in_scm = DMat3::from_quat(case.rotation());
    let lateral = DVec3::new(case.lateral_m.x, case.lateral_m.y, 0.0);
    let reach = spec.petals.height_m + 0.2;
    let mut gap = 0.0;
    while gap < reach && touches(spec, &layout, ring_in_scm, lateral - DVec3::Z * gap) {
        gap += SEARCH_STEP_M;
    }
    let ring_at = client.port_m + scm_in_world * (lateral - DVec3::Z * (gap + START_CLEARANCE_M));
    let ring_rot = scm_in_world * ring_in_scm;
    let body_rot = ring_rot * DMat3::from_quat(servicer.port_rot).transpose();
    let ring_from_cg = body_rot
        * (servicer.port_m + servicer.port_rot * (DVec3::Z * spec.hexapod.ready_extension_m));
    let omega = scm_in_world
        * DVec3::new(
            case.angular_rate_deg_s.x.to_radians(),
            case.angular_rate_deg_s.y.to_radians(),
            case.angular_rate_deg_s.z.to_radians(),
        );
    let ring_vel = scm_in_world
        * DVec3::new(
            case.lateral_rate_m_s.x,
            case.lateral_rate_m_s.y,
            case.closing_m_s,
        );
    let servicer_state = BodyState {
        position_m: ring_at - ring_from_cg,
        rotation: DQuat::from_mat3(&body_rot).normalize(),
        velocity_m_s: ring_vel - omega.cross(ring_from_cg),
        angular_velocity_rad_s: body_rot.transpose() * omega,
    };
    let client_state = BodyState {
        position_m: DVec3::ZERO,
        rotation: DQuat::IDENTITY,
        velocity_m_s: DVec3::ZERO,
        angular_velocity_rad_s: DVec3::ZERO,
    };
    (servicer_state, client_state)
}

/// Vehicle states with the two hard-capture planes coincident and clocked at rest.
#[must_use]
pub fn states_hard_mated(servicer: &DockingBody, client: &DockingBody) -> (BodyState, BodyState) {
    let rest = |position_m, rotation| BodyState {
        position_m,
        rotation,
        velocity_m_s: DVec3::ZERO,
        angular_velocity_rad_s: DVec3::ZERO,
    };
    let scm_in_client = client.port_rot * DQuat::from_rotation_x(core::f64::consts::PI);
    let client_rot = (servicer.port_rot * scm_in_client.conjugate()).normalize();
    (
        rest(DVec3::ZERO, DQuat::IDENTITY),
        rest(servicer.port_m - client_rot * client.port_m, client_rot),
    )
}
