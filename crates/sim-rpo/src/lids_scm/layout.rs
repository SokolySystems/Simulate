//! Derived geometry of the docking interface: petal profile, azimuth layout,
//! actuator joints, hook motion and the SCM ring proportions.
//!
//! Interface frame: the docking contact model's right-handed `(x, y, z)`
//! with origin at the centre of the hard-capture mating plane and `z` toward
//! the passive target; azimuth `a` runs from `x` toward `y`. The scene has
//! `+Y` toward the passive target, so `(X, Z, Y)` is left-handed and the
//! scene azimuth (from `+X` toward `+Z`) runs the other way: a scene point at
//! interface azimuth `a`, radius `r` and height `h` above the plane is
//! `(r cos(c - a), y_mate + h, r sin(c - a))` with `c` =
//! [`super::ASSUMED_INTERFACE_CLOCK_SCENE_DEG`].

use core::f64::consts::TAU;

use glam::DVec3;

use super::{
    ACTUATOR_COUNT, AFT_BULKHEAD_SCENE_Y_M, ASSUMED_FIXITY_RADIUS_M, ASSUMED_HOOK_BITE_M,
    ASSUMED_HOOK_CIRCLE_RADIUS_M, ASSUMED_INTERFACE_CLOCK_SCENE_DEG, ASSUMED_LEG_BASE_DEPTH_M,
    ASSUMED_LEG_BASE_RADIUS_M, ASSUMED_LEG_PAIR_HALF_ANGLE_DEG, ASSUMED_LEG_RING_RADIUS_M,
    ASSUMED_PETAL_BASE_DIAMETER_M, ASSUMED_PETAL_CONE_ANGLE_DEG, ASSUMED_PETAL_EDGE_TAPER_DEG,
    ASSUMED_PETAL_HEIGHT_M, ASSUMED_PETAL_ROOT_PLAY_DEG, ASSUMED_PETAL_ROOT_SPAN_DEG,
    ASSUMED_RING_BORE_PLAY_M, ASSUMED_SCM_JAW_HALF_HEIGHT_M, ASSUMED_SCM_TRUSS_ROOT_RADIUS_M,
    DOCKED_MATE_PLANE_Y_M, HOOK_COUNT, PETAL_COUNT, SCM_JAW_FROM_PETAL_DEG,
    SCM_RING_OUTER_RADIUS_M, SCM_RING_THICKNESS_OVER_OD, SCM_STRIKER_FROM_PETAL_DEG,
};

/// Drawing dimensions of a guide petal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PetalDrawing {
    /// Diameter where the cone meets the soft-capture mating plane, m.
    pub base_diameter_m: f64,
    /// Cone half-angle from the docking axis, deg.
    pub cone_angle_deg: f64,
    /// Height above the mating plane, m.
    pub height_m: f64,
    /// Azimuth span of the root, deg.
    pub root_span_deg: f64,
    /// Azimuth play per side at the root, deg.
    pub root_play_deg: f64,
    /// Side-edge slant in the developed view, deg.
    pub edge_taper_deg: f64,
}

/// Cone patch of one guide petal, the same on both rings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PetalProfile {
    /// Radius where the cone meets the soft-capture mating plane, m.
    pub base_radius_m: f64,
    /// Tangent of the cone half-angle.
    pub cone_tan: f64,
    /// Petal height along the docking axis, m.
    pub height_m: f64,
    /// Half azimuth span at the root, rad.
    pub root_half_angle_rad: f64,
    /// Half azimuth span at the tip, rad.
    pub tip_half_angle_rad: f64,
}

impl PetalProfile {
    /// The petal of the cited and assumed constants of [`super`].
    #[must_use]
    pub fn lids54() -> Self {
        Self::from_drawing(&PetalDrawing {
            base_diameter_m: ASSUMED_PETAL_BASE_DIAMETER_M,
            cone_angle_deg: ASSUMED_PETAL_CONE_ANGLE_DEG,
            height_m: ASSUMED_PETAL_HEIGHT_M,
            root_span_deg: ASSUMED_PETAL_ROOT_SPAN_DEG,
            root_play_deg: ASSUMED_PETAL_ROOT_PLAY_DEG,
            edge_taper_deg: ASSUMED_PETAL_EDGE_TAPER_DEG,
        })
    }

    /// The petal a drawing's dimensions define.
    #[must_use]
    pub fn from_drawing(d: &PetalDrawing) -> Self {
        let base_radius_m = 0.5 * d.base_diameter_m;
        let cone_tan = libm::tan(d.cone_angle_deg.to_radians());
        let root_half_angle_rad = (0.5 * d.root_span_deg - d.root_play_deg).to_radians();
        let slant = d.height_m * libm::sqrt(1.0 + cone_tan * cone_tan);
        let root_half_chord = base_radius_m * libm::sin(root_half_angle_rad);
        let tip_radius = base_radius_m - d.height_m * cone_tan;
        let tip_half_chord =
            (root_half_chord - slant * libm::tan(d.edge_taper_deg.to_radians())).max(0.01);
        Self {
            base_radius_m,
            cone_tan,
            height_m: d.height_m,
            root_half_angle_rad,
            tip_half_angle_rad: libm::asin((tip_half_chord / tip_radius).min(1.0)),
        }
    }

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

    /// Bore radius of the ring that receives the opposing petals.
    #[must_use]
    pub fn bore_radius_m(&self) -> f64 {
        self.base_radius_m + ASSUMED_RING_BORE_PLAY_M
    }
}

fn spaced(count: usize, first_rad: f64) -> impl Iterator<Item = f64> {
    (0..count).map(move |k| first_rad + TAU * k as f64 / count as f64)
}

/// Interface azimuths of the active ring's petals: 0, 120 and 240 deg.
pub fn active_petal_azimuths_rad() -> impl Iterator<Item = f64> {
    spaced(PETAL_COUNT, 0.0)
}

/// Interface azimuths of the SCM petals, interleaved at 60, 180 and 300 deg.
pub fn scm_petal_azimuths_rad() -> impl Iterator<Item = f64> {
    spaced(PETAL_COUNT, 0.5 * TAU / PETAL_COUNT as f64)
}

/// Interface azimuths of the magnets and their strikers,
/// [`super::SCM_STRIKER_FROM_PETAL_DEG`] from each SCM petal.
pub fn striker_azimuths_rad() -> impl Iterator<Item = f64> {
    scm_petal_azimuths_rad().map(|a| a - SCM_STRIKER_FROM_PETAL_DEG.to_radians())
}

/// Interface azimuths of the hook stations, every 30 deg from 0.
pub fn hook_azimuths_rad() -> impl Iterator<Item = f64> {
    spaced(HOOK_COUNT, 0.0)
}

/// Scene azimuth of an interface azimuth (the sense reverses; see module documentation).
#[must_use]
pub fn scene_azimuth_rad(interface_rad: f64) -> f64 {
    ASSUMED_INTERFACE_CLOCK_SCENE_DEG.to_radians() - interface_rad
}

/// Unit radial scene direction at an interface azimuth.
#[must_use]
pub fn scene_radial(interface_rad: f64) -> DVec3 {
    let (s, c) = libm::sincos(scene_azimuth_rad(interface_rad));
    DVec3::new(c, 0.0, s)
}

fn pair_side(i: usize) -> (f64, f64) {
    let pair = (i % ACTUATOR_COUNT) / 2;
    let side = if i.is_multiple_of(2) { -1.0 } else { 1.0 };
    let pair_az = core::f64::consts::FRAC_PI_3 * (1.0 + 2.0 * pair as f64);
    (pair_az, side)
}

/// Base joint of actuator `i` as `(interface_azimuth_rad, radius_m, height_m)`.
#[must_use]
pub fn hexapod_base_joint(i: usize) -> (f64, f64, f64) {
    let (pair, side) = pair_side(i);
    (
        pair + side * ASSUMED_LEG_PAIR_HALF_ANGLE_DEG.to_radians(),
        ASSUMED_LEG_BASE_RADIUS_M,
        -ASSUMED_LEG_BASE_DEPTH_M,
    )
}

/// Ring joint of actuator `i` as `(interface_azimuth_rad, radius_m)`.
#[must_use]
pub fn hexapod_ring_joint(i: usize) -> (f64, f64) {
    let (pair, side) = pair_side(i);
    let sixty = core::f64::consts::FRAC_PI_3;
    (
        pair + side * (sixty - ASSUMED_LEG_PAIR_HALF_ANGLE_DEG.to_radians()),
        ASSUMED_LEG_RING_RADIUS_M,
    )
}

/// Outside radius of the SCM ring, [`super::SCM_RING_OUTER_RADIUS_M`].
#[must_use]
pub const fn scm_ring_outer_radius_m() -> f64 {
    SCM_RING_OUTER_RADIUS_M
}

/// Axial thickness of the SCM ring from KSC-08pd2437 proportions.
#[must_use]
pub fn scm_ring_thickness_m() -> f64 {
    2.0 * scm_ring_outer_radius_m() * SCM_RING_THICKNESS_OVER_OD
}

/// Pose of one hard-capture hook for a closure fraction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HookPose {
    /// Radius of the hook pivot, m.
    pub pivot_radius_m: f64,
    /// Height of the jaw's lower face above the mating plane, m.
    pub jaw_bottom_m: f64,
    /// Innermost radius of the jaw, m.
    pub jaw_inner_radius_m: f64,
}

/// Height of a hook jaw, m.
pub const HOOK_JAW_HEIGHT_M: f64 = 0.018;

/// Hook motion over `engage` in `0..=1`: clear of the SCM ring (to 0.55),
/// swing inward over the ring's rear face (to 0.85), then pull down onto it.
#[must_use]
pub fn hook_pose(engage: f64) -> HookPose {
    let h = engage.clamp(0.0, 1.0);
    let rise = (h / 0.55).clamp(0.0, 1.0);
    let swing = ((h - 0.55) / 0.30).clamp(0.0, 1.0);
    let pull = ((h - 0.85) / 0.15).clamp(0.0, 1.0);
    let rim = scm_ring_outer_radius_m();
    let clear = scm_ring_thickness_m() + 0.008;
    let open_inner = ASSUMED_HOOK_CIRCLE_RADIUS_M + 0.004;
    let closed_inner = rim - ASSUMED_HOOK_BITE_M;
    HookPose {
        pivot_radius_m: ASSUMED_HOOK_CIRCLE_RADIUS_M,
        jaw_bottom_m: clear * rise - (clear - scm_ring_thickness_m()) * pull,
        jaw_inner_radius_m: open_inner + (closed_inner - open_inner) * swing,
    }
}

/// Interface azimuths of the SCM's three jaws on the passive client berthing pins.
pub fn jaw_azimuths_rad() -> impl Iterator<Item = f64> {
    scm_petal_azimuths_rad().map(|a| a + SCM_JAW_FROM_PETAL_DEG.to_radians())
}

/// Height of the SCM jaw-box centres above the SCM mating plane.
#[must_use]
pub fn scm_jaw_height_m() -> f64 {
    AFT_BULKHEAD_SCENE_Y_M - DOCKED_MATE_PLANE_Y_M - ASSUMED_SCM_JAW_HALF_HEIGHT_M
}

/// Height above the SCM mating plane of an SCM truss arm's centreline at radius `r`.
#[must_use]
pub fn scm_truss_height_at_m(radius_m: f64) -> f64 {
    let (r0, h0) = (ASSUMED_SCM_TRUSS_ROOT_RADIUS_M, scm_ring_thickness_m());
    let (r1, h1) = (ASSUMED_FIXITY_RADIUS_M, scm_jaw_height_m());
    h0 + (h1 - h0) * ((radius_m - r0) / (r1 - r0)).clamp(0.0, 1.0)
}
