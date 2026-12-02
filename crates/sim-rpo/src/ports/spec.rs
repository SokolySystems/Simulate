//! Docking port interface envelopes (`54" LIDS` Tab 1-1 & `APAS-95`), port mounts,
//! and 6-axis soft-capture contact verification.

use glam::DVec3;
use serde::{Deserialize, Serialize};
use sim_orbital::{
    Apas95PortSpec, ContinuousPlantState, quat_normalize_portable, quat_rotate_vec_portable,
};

use crate::error::RpoError;

/// Standard `54"` Low Impact Docking System (`LIDS`) pitch diameter (`m`).
pub const LIDS_54_PITCH_DIAMETER_M: f64 = 1.3716;

/// Standard `APAS-95` ring pitch diameter (`m`).
pub const APAS_95_PITCH_DIAMETER_M: f64 = 1.55;

/// Reusable spacecraft docking port architecture kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DockingPortKind {
    /// `54"` LIDS Active ring with 6-DOF hexapod Stewart-platform attenuator and magnetic latches.
    Lids54Active,
    /// `54"` LIDS Passive / HST Soft Capture Mechanism (`SCM`) target ring.
    Lids54PassiveScm,
    /// `APAS-95` androgynous peripheral attach system (`1.55 m` ring).
    Apas95Androgynous,
}

/// Body-frame mounting pose of a docking port on a chaser or target spacecraft.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DockingPortMount {
    /// Port capture-plane center offset from vehicle CG in body coordinates (`m`).
    #[serde(with = "sim_orbital::serde_dvec3")]
    pub pos_body_m: DVec3,
    /// Unit outward docking normal in body coordinates (pointing toward mating partner).
    #[serde(with = "sim_orbital::serde_dvec3")]
    pub outward_axis_body: DVec3,
    /// Unit clocking/roll reference axis perpendicular to `outward_axis_body` (`+Z` nominal).
    #[serde(with = "sim_orbital::serde_dvec3")]
    pub clocking_axis_body: DVec3,
}

impl DockingPortMount {
    /// Constructs a port mount with normalized orthogonal `outward` and `clocking` axes.
    #[must_use]
    pub fn new(pos_body_m: DVec3, outward_axis_body: DVec3, clocking_axis_body: DVec3) -> Self {
        let out = unit_or(outward_axis_body, DVec3::Y);
        let clk_proj = clocking_axis_body - clocking_axis_body.dot(out) * out;
        let fallback_clk = if out.dot(DVec3::Z).abs() < 0.9 {
            DVec3::Z
        } else {
            DVec3::X
        };
        let clk = unit_or(
            clk_proj,
            unit_or(fallback_clk - fallback_clk.dot(out) * out, DVec3::X),
        );
        Self {
            pos_body_m,
            outward_axis_body: out,
            clocking_axis_body: clk,
        }
    }

    /// Nose-mounted `Raketa` port (`y = 10.68 - y_cg_m`, `+Y` outward, `+Z` clocking).
    #[must_use]
    pub fn raketa_nose_port(y_cg_m: f64) -> Self {
        Self::new(DVec3::new(0.0, 10.68 - y_cg_m, 0.0), DVec3::Y, DVec3::Z)
    }

    /// Aft-mounted `HST` SCM port (`y = -y_cg_m`, `-Y` outward, `+Z` clocking).
    #[must_use]
    pub fn hst_aft_scm_port(y_cg_m: f64) -> Self {
        Self::new(DVec3::new(0.0, -y_cg_m, 0.0), DVec3::NEG_Y, DVec3::Z)
    }
}

/// 6-axis soft-capture contact envelope specification for a docking interface.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DockingPortEnvelope {
    /// Port mechanical family.
    pub kind: DockingPortKind,
    /// Nominal ring pitch diameter (`m`).
    pub ring_pitch_diameter_m: f64,
    /// Minimum required positive closing axial velocity at capture (`m/s`).
    pub axial_rate_min_m_s: f64,
    /// Maximum allowable closing axial velocity at capture (`m/s`).
    pub axial_rate_max_m_s: f64,
    /// Maximum allowable lateral port-plane relative velocity (`m/s`).
    pub lateral_rate_max_m_s: f64,
    /// Maximum allowable relative angular rate (`deg/s`).
    pub angular_rate_max_deg_s: f64,
    /// Maximum allowable radial centerline offset (`m`).
    pub radial_offset_max_m: f64,
    /// Minimum allowable axial gap (`m`, slightly negative allows ring compliance).
    pub axial_gap_min_m: f64,
    /// Maximum allowable axial gap (`m`) for soft-capture engagement.
    pub axial_gap_max_m: f64,
    /// Maximum allowable roll/twist misalignment about the docking axis (`deg`).
    pub z_twist_max_deg: f64,
    /// Maximum allowable pitch/yaw RSS cone misalignment (`deg`).
    pub xy_rss_misalignment_max_deg: f64,
}

/// Detailed per-axis contact check result returned by [`DockingPortEnvelope::check_contact_envelope`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PortContactCheck {
    /// `true` iff every translational, rotational, and rate gate passed simultaneously.
    pub passed: bool,
    /// Measured axial separation along target port outward normal (`m`).
    pub axial_gap_m: f64,
    /// Measured axial closing speed (`m/s`, positive = closing).
    pub axial_rate_m_s: f64,
    /// Measured lateral port-plane relative speed (`m/s`).
    pub lateral_rate_m_s: f64,
    /// Measured radial centerline offset (`m`).
    pub radial_offset_m: f64,
    /// Measured relative angular rate magnitude (`deg/s`).
    pub angular_rate_deg_s: f64,
    /// Measured clocking twist error about the docking axis (`deg`, signed).
    pub z_twist_deg: f64,
    /// Measured pitch/yaw RSS axis misalignment angle (`deg`).
    pub xy_rss_misalignment_deg: f64,
    /// Axial gap gate status.
    pub axial_gap_ok: bool,
    /// Axial closing-rate band gate status.
    pub axial_rate_ok: bool,
    /// Lateral rate gate status.
    pub lateral_rate_ok: bool,
    /// Radial offset gate status.
    pub radial_offset_ok: bool,
    /// Relative angular-rate gate status.
    pub angular_rate_ok: bool,
    /// Roll/twist alignment gate status.
    pub z_twist_ok: bool,
    /// Pitch/yaw RSS alignment gate status.
    pub xy_rss_ok: bool,
}

impl DockingPortEnvelope {
    /// `54"` LIDS / HST Tab 1-1 soft-capture interface envelope:
    /// - Axial closing rate: `[0.01524, 0.04572] m/s` (`0.05..0.15 ft/s`)
    /// - Lateral rate: `<= 0.04572 m/s` (`0.15 ft/s`)
    /// - Angular rate: `<= 0.15 deg/s`
    /// - Radial offset: `<= 0.08128 m` (`3.2 in`)
    /// - Z twist: `<= 3.0 deg`
    /// - XY RSS tilt: `<= 3.0 deg`
    #[must_use]
    pub const fn lids54_hst_tab_1_1() -> Self {
        Self {
            kind: DockingPortKind::Lids54Active,
            ring_pitch_diameter_m: LIDS_54_PITCH_DIAMETER_M,
            axial_rate_min_m_s: 0.01524,
            axial_rate_max_m_s: 0.04572,
            lateral_rate_max_m_s: 0.04572,
            angular_rate_max_deg_s: 0.15,
            radial_offset_max_m: 0.08128,
            axial_gap_min_m: -0.01,
            axial_gap_max_m: 0.08,
            z_twist_max_deg: 3.0,
            xy_rss_misalignment_max_deg: 3.0,
        }
    }

    /// `54"` LIDS Passive / HST SCM target ring envelope (same capture limits as Tab 1-1).
    #[must_use]
    pub const fn lids54_passive_scm() -> Self {
        let mut env = Self::lids54_hst_tab_1_1();
        env.kind = DockingPortKind::Lids54PassiveScm;
        env
    }

    /// Standard `APAS-95` androgynous docking capture envelope (`1.55 m` ring).
    #[must_use]
    pub const fn apas95_standard() -> Self {
        Self {
            kind: DockingPortKind::Apas95Androgynous,
            ring_pitch_diameter_m: APAS_95_PITCH_DIAMETER_M,
            axial_rate_min_m_s: 0.015,
            axial_rate_max_m_s: 0.35,
            lateral_rate_max_m_s: 0.10,
            angular_rate_max_deg_s: 1.5,
            radial_offset_max_m: 0.15,
            axial_gap_min_m: -0.02,
            axial_gap_max_m: 0.12,
            z_twist_max_deg: 5.0,
            xy_rss_misalignment_max_deg: 5.0,
        }
    }

    /// Validates that envelope bounds are finite and physically ordered.
    pub fn validate(&self) -> Result<(), RpoError> {
        let vals = [
            self.ring_pitch_diameter_m,
            self.axial_rate_min_m_s,
            self.axial_rate_max_m_s,
            self.lateral_rate_max_m_s,
            self.angular_rate_max_deg_s,
            self.radial_offset_max_m,
            self.axial_gap_min_m,
            self.axial_gap_max_m,
            self.z_twist_max_deg,
            self.xy_rss_misalignment_max_deg,
        ];
        if vals.iter().any(|v| !v.is_finite()) {
            return Err(RpoError::NonFiniteInput);
        }
        if self.axial_rate_min_m_s < 0.0 || self.axial_rate_max_m_s < self.axial_rate_min_m_s {
            return Err(RpoError::InvalidPortEnvelope {
                detail: "invalid axial rate window".to_owned(),
            });
        }
        if self.axial_gap_max_m <= self.axial_gap_min_m || self.radial_offset_max_m <= 0.0 {
            return Err(RpoError::InvalidPortEnvelope {
                detail: "invalid axial gap or radial tolerance".to_owned(),
            });
        }
        Ok(())
    }

    /// Converts this envelope into a [`sim_orbital::Apas95PortSpec`] for momentum-conserving
    /// rigid capture and undocking in `sim_orbital`.
    #[must_use]
    pub fn to_apas95_port_spec(
        &self,
        pos_body_m: DVec3,
        outward_axis_body: DVec3,
    ) -> Apas95PortSpec {
        let axis = unit_or(outward_axis_body, DVec3::Y);
        Apas95PortSpec {
            pos_body_m,
            outward_axis_body: axis,
            max_radial_offset_m: self.radial_offset_max_m,
            max_axial_gap_m: self.axial_gap_max_m,
            max_closing_speed_m_s: libm::hypot(self.axial_rate_max_m_s, self.lateral_rate_max_m_s),
            max_alignment_angle_rad: self.xy_rss_misalignment_max_deg.to_radians(),
            max_rel_omega_rad_s: self.angular_rate_max_deg_s.to_radians(),
        }
    }

    /// Evaluates all 6 translational/rotational contact envelope gates between `chaser` and `target`.
    pub fn check_contact_envelope(
        &self,
        chaser_state: &ContinuousPlantState,
        chaser_mount: &DockingPortMount,
        target_state: &ContinuousPlantState,
        target_mount: &DockingPortMount,
    ) -> Result<PortContactCheck, RpoError> {
        self.validate()?;
        let (
            axial_gap_m,
            radial_offset_m,
            axial_rate_m_s,
            lateral_rate_m_s,
            angular_rate_deg_s,
            xy_rss_misalignment_deg,
            z_twist_deg,
        ) = measure_contact_kinematics(chaser_state, chaser_mount, target_state, target_mount);

        let axial_gap_ok =
            axial_gap_m >= self.axial_gap_min_m && axial_gap_m <= self.axial_gap_max_m;
        let axial_rate_ok =
            axial_rate_m_s >= self.axial_rate_min_m_s && axial_rate_m_s <= self.axial_rate_max_m_s;
        let lateral_rate_ok = lateral_rate_m_s <= self.lateral_rate_max_m_s;
        let radial_offset_ok = radial_offset_m <= self.radial_offset_max_m;
        let angular_rate_ok = angular_rate_deg_s <= self.angular_rate_max_deg_s;
        let z_twist_ok = z_twist_deg.abs() <= self.z_twist_max_deg;
        let xy_rss_ok = xy_rss_misalignment_deg <= self.xy_rss_misalignment_max_deg;
        let passed = axial_gap_ok
            && axial_rate_ok
            && lateral_rate_ok
            && radial_offset_ok
            && angular_rate_ok
            && z_twist_ok
            && xy_rss_ok;

        Ok(PortContactCheck {
            passed,
            axial_gap_m,
            axial_rate_m_s,
            lateral_rate_m_s,
            radial_offset_m,
            angular_rate_deg_s,
            z_twist_deg,
            xy_rss_misalignment_deg,
            axial_gap_ok,
            axial_rate_ok,
            lateral_rate_ok,
            radial_offset_ok,
            angular_rate_ok,
            z_twist_ok,
            xy_rss_ok,
        })
    }
}

fn measure_contact_kinematics(
    chaser_state: &ContinuousPlantState,
    chaser_mount: &DockingPortMount,
    target_state: &ContinuousPlantState,
    target_mount: &DockingPortMount,
) -> (f64, f64, f64, f64, f64, f64, f64) {
    let qc = quat_normalize_portable(chaser_state.q_body_to_icrf);
    let qt = quat_normalize_portable(target_state.q_body_to_icrf);
    let pc = chaser_state.pos_rel_icrf_m + quat_rotate_vec_portable(qc, chaser_mount.pos_body_m);
    let pt = target_state.pos_rel_icrf_m + quat_rotate_vec_portable(qt, target_mount.pos_body_m);
    let nc = unit_or(
        quat_rotate_vec_portable(qc, chaser_mount.outward_axis_body),
        DVec3::Y,
    );
    let nt = unit_or(
        quat_rotate_vec_portable(qt, target_mount.outward_axis_body),
        DVec3::NEG_Y,
    );
    let delta_p = pc - pt;
    let axial_gap_m = delta_p.dot(nt);
    let radial_offset_m = libm::sqrt((delta_p - axial_gap_m * nt).length_squared());

    let vc = chaser_state.vel_rel_icrf_m_s
        + quat_rotate_vec_portable(
            qc,
            chaser_state.omega_body_rad_s.cross(chaser_mount.pos_body_m),
        );
    let vt = target_state.vel_rel_icrf_m_s
        + quat_rotate_vec_portable(
            qt,
            target_state.omega_body_rad_s.cross(target_mount.pos_body_m),
        );
    let v_rel = vc - vt;
    let v_ax = v_rel.dot(nt);
    let lateral_rate_m_s = libm::sqrt((v_rel - v_ax * nt).length_squared());
    let wc = quat_rotate_vec_portable(qc, chaser_state.omega_body_rad_s);
    let wt = quat_rotate_vec_portable(qt, target_state.omega_body_rad_s);
    let angular_rate_deg_s = libm::sqrt((wc - wt).length_squared()).to_degrees();
    let (xy_rss_deg, z_twist_deg) =
        compute_cone_and_twist_deg(qc, chaser_mount, nc, qt, target_mount, nt);
    (
        axial_gap_m,
        radial_offset_m,
        -v_ax,
        lateral_rate_m_s,
        angular_rate_deg_s,
        xy_rss_deg,
        z_twist_deg,
    )
}

fn compute_cone_and_twist_deg(
    qc: glam::DQuat,
    chaser_mount: &DockingPortMount,
    nc: DVec3,
    qt: glam::DQuat,
    target_mount: &DockingPortMount,
    nt: DVec3,
) -> (f64, f64) {
    let u_inward = -nc;
    let diff = libm::sqrt((u_inward - nt).length_squared());
    let sum = libm::sqrt((u_inward + nt).length_squared());
    let xy_rss_deg = (2.0 * libm::atan2(diff, sum)).to_degrees();

    let cc_raw = quat_rotate_vec_portable(qc, chaser_mount.clocking_axis_body);
    let ct_raw = quat_rotate_vec_portable(qt, target_mount.clocking_axis_body);
    let cc = unit_or(cc_raw - cc_raw.dot(u_inward) * u_inward, DVec3::Z);
    let ct = unit_or(ct_raw - ct_raw.dot(nt) * nt, DVec3::Z);
    let ct_perp = unit_or(nt.cross(ct), DVec3::X);

    let cc_aligned = parallel_transport_unit(u_inward, nt, cc);
    let z_twist_deg = libm::atan2(cc_aligned.dot(ct_perp), cc_aligned.dot(ct)).to_degrees();
    (xy_rss_deg, z_twist_deg)
}

fn parallel_transport_unit(from_u: DVec3, to_u: DVec3, vec: DVec3) -> DVec3 {
    let dot = from_u.dot(to_u).clamp(-1.0, 1.0);
    if dot > -0.999_9 {
        let cross = from_u.cross(to_u);
        let q =
            quat_normalize_portable(glam::DQuat::from_xyzw(cross.x, cross.y, cross.z, 1.0 + dot));
        quat_rotate_vec_portable(q, vec)
    } else {
        -vec
    }
}

fn unit_or(v: DVec3, fallback: DVec3) -> DVec3 {
    let n_sq = v.length_squared();
    if n_sq > 1.0e-18 && n_sq.is_finite() {
        v / libm::sqrt(n_sq)
    } else {
        fallback
    }
}
