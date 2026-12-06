//! First-principles Furmidge-Bond-Weber sessile droplet mechanics and surface airflow
//! solver for aircraft windshields.
//!
//! Models four physically continuous regimes seen on real aircraft windshields:
//! - Regime 0 (pinned / Bond creep, `We < 0.8`): small beads pinned by Furmidge contact-angle
//!   hysteresis (`D < D_crit`); heavy drops deform and creep downward under gravity/vibration.
//! - Regime 1 (breakaway / coalescing meander, `0.8 <= We < 6`): large drops depin first
//!   (`F_aero ~ D^2 V^2 > F_pin ~ D sigma dcos(theta)`), surge, coalesce, and meander.
//! - Regime 2 (sheared radial streaks, `6 <= We < 22`): high aspect-ratio (`6:1..15:1`) straight
//!   streamline filaments fanning from the stagnation split or engine propwash core.
//! - Regime 3 (ripping sheared water sheet, `We >= 22`, `V_eff >= 38 m/s`): impact shattering
//!   into a continuous rippling liquid film with subtle micro-streaks and anisotropic bloom.

use sim_render::{WindshieldOpticsFrame, WindshieldPropulsionLayout};

use super::{DynamicDrop, MicroBead, TRAIL_PTS};

/// Density of liquid water (`kg/m^3`).
const RHO_WATER_KG_M3: f32 = 1_000.0;
/// Surface tension of air-water interface at `20 C` (`N/m`).
const SIGMA_WATER_N_M: f32 = 0.072;
/// Standard sea-level air density (`kg/m^3`).
const RHO_AIR_KG_M3: f32 = 1.225;
/// Furmidge contact-angle hysteresis `cos(theta_r) - cos(theta_a)` on untreated glass (~46/82 deg).
const DELTA_COS_UNTREATED: f32 = 0.555;
/// Furmidge hysteresis on hydrophobic rain-repellent glass.
const DELTA_COS_REPELLENT: f32 = 0.21;
/// Geometric contact-line perimeter coefficient for sessile spherical-cap droplets.
const FURMIDGE_K_PIN: f32 = 0.48;
/// Aerodynamic form + skin-friction drag coefficient for flattened sessile droplets.
const DROP_DRAG_CD: f32 = 0.45;
/// Kinetic hysteresis retention once contact line depins (stick-slip drop).
const KINETIC_FRICTION_RATIO: f32 = 0.36;

/// Local tangential airflow and Weber/sheet regime at windscreen point `(u, v)`.
#[derive(Clone, Copy, Debug)]
pub(super) struct SurfaceFlow {
    /// Lateral flow velocity in windscreen tangent coordinates (`m/s`, `+` right).
    pub(super) vel_u_m_s: f32,
    /// Vertical flow velocity in windscreen tangent coordinates (`m/s`, `+` down toward cowl).
    pub(super) vel_v_m_s: f32,
    /// Local tangential airflow speed magnitude (`m/s`).
    pub(super) v_eff_m_s: f32,
    /// High-speed sheared liquid sheet transition intensity (`0..=1`).
    pub(super) sheet_factor: f32,
}

/// Net physical forces and dimensionless regime state for one drop at `(u, v)`.
#[derive(Clone, Copy, Debug)]
pub(super) struct DropStepPhysics {
    /// Target UV acceleration `(du/dt^2, dv/dt^2)` after stick-slip pinning & viscous drag.
    pub(super) acc_u: f32,
    pub(super) acc_v: f32,
    /// Whether static Furmidge contact-angle hysteresis keeps the drop pinned.
    pub(super) pinned: bool,
    /// Local aerodynamic Weber number `rho_a * V_eff^2 * D / sigma`.
    pub(super) weber: f32,
    /// Streamwise elongation factor (`1.0` circular .. `15.0` sheared high-speed streak).
    pub(super) elong: f32,
}

#[inline]
pub(super) fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1.0e-5)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Computes projected freestream stagnation splay + gated single-nose tractor propwash
/// velocity field across the windscreen (`+u` right, `+v` down).
pub(super) fn surface_airflow_at(u: f32, v: f32, optics: &WindshieldOpticsFrame) -> SurfaceFlow {
    // Freestream tangential flow vector: `+glass_airflow_tan.x` right, `-glass_airflow_tan.y` down.
    let air_u_raw = optics.glass_airflow_tan[0];
    let air_v_raw = -optics.glass_airflow_tan[1];
    let air_mag = air_u_raw.hypot(air_v_raw);
    let forward_comp = (-air_v_raw).max(0.0);

    // Front windscreen lower-cowling stagnation fan: air sweeps upward (-v) and fans radially
    // outward around cowl centerline `(u_stag = 0.5, v_stag = 0.92)`.
    let du = u - 0.5;
    let fan_up = -forward_comp * (0.62 + 0.32 * (1.0 - v));
    let fan_splay = du * forward_comp * (0.48 + 0.52 * (1.0 - v));
    let mut vel_u = air_u_raw * 0.72 + fan_splay;
    let mut vel_v = select_vertical_air(air_v_raw, fan_up);

    // Single-nose tractor propwash: momentum slipstream concentrated behind cowl center,
    // gated cleanly above ground idle (`~7-9 m/s`) so 0% throttle stays Regime 0 gravity creep.
    if optics.equipment.propulsion_layout == WindshieldPropulsionLayout::SingleNoseTractor
        && optics.propwash_m_s > 9.5
    {
        let bell = (-du * du / 0.22).exp() * (0.42 + 0.58 * v);
        let wash_gate = ((optics.propwash_m_s - 9.5) / 6.0).clamp(0.0, 1.0);
        let w = optics.propwash_m_s * bell * wash_gate;
        let swirl = optics.prop_swirl_rad_s * bell * wash_gate;
        vel_v -= w * 0.94 + swirl * du * 0.35;
        vel_u += du * w * 0.76 + swirl * (v - 0.45) * 0.42;
    }

    let v_eff_m_s = vel_u.hypot(vel_v).max(air_mag * 0.35);
    let rep_boost = if optics.rain_repellent { 0.45 } else { 1.0 };
    let sheet_factor =
        smoothstep_f32(36.0, 66.0, v_eff_m_s) * optics.wetness.clamp(0.0, 1.0) * rep_boost;

    SurfaceFlow {
        vel_u_m_s: vel_u,
        vel_v_m_s: vel_v,
        v_eff_m_s,
        sheet_factor: sheet_factor.clamp(0.0, 1.0),
    }
}

#[inline]
fn select_vertical_air(air_v_raw: f32, fan_up: f32) -> f32 {
    if air_v_raw <= 0.0 { fan_up } else { air_v_raw }
}

/// Computes net Furmidge static-pinning vs. aerodynamic + gravity + vibration driving forces
/// and dimensionless Weber regime parameters for droplet `d`.
pub(super) fn drop_forces_and_regime(
    d: &DynamicDrop,
    optics: &WindshieldOpticsFrame,
    t: f32,
    speed_uv: f32,
) -> DropStepPhysics {
    let flow = surface_airflow_at(d.u, d.v, optics);
    let d_m = (d.d_mm * 1.0e-3).max(2.0e-4);

    // Bond gravity force on hemispherical droplet (`V = pi / 12 * D^3`).
    let vol_m3 = (std::f32::consts::PI / 12.0) * d_m * d_m * d_m;
    let mass_kg = RHO_WATER_KG_M3 * vol_m3;
    let fg_u = mass_kg * optics.glass_gravity_tan[0];
    let fg_v = mass_kg * (-optics.glass_gravity_tan[1]);

    // Aerodynamic shear + form drag (`0.5 * Cd * rho_a * V_eff^2 * (pi / 8 * D^2)`).
    let front_area = (std::f32::consts::PI / 8.0) * d_m * d_m;
    let dyn_p = 0.5 * DROP_DRAG_CD * RHO_AIR_KG_M3 * flow.v_eff_m_s * front_area;
    let fa_u = dyn_p * flow.vel_u_m_s;
    let fa_v = dyn_p * flow.vel_v_m_s;

    let f_drive_u = fg_u + fa_u;
    let f_drive_v = fg_v + fa_v;
    let f_drive = f_drive_u.hypot(f_drive_v);

    let f_pin_static = furmidge_pinning_n(d_m, optics.rain_repellent);
    let vib_pulse = (t * 43.0 + d.seed * 19.0).sin().abs();
    let f_vib = f_pin_static * (0.48 * optics.engine_vibration * vib_pulse);
    let f_thresh = if d.pinned {
        f_pin_static
    } else {
        f_pin_static * KINETIC_FRICTION_RATIO
    };
    let pinned = (f_drive + f_vib) < f_thresh && speed_uv < 0.015;

    let weber = (RHO_AIR_KG_M3 * flow.v_eff_m_s * flow.v_eff_m_s * d_m) / SIGMA_WATER_N_M;
    let elong = 1.0 + (weber * 0.72).clamp(0.0, 14.0);

    if pinned {
        return DropStepPhysics {
            acc_u: 0.0,
            acc_v: 0.0,
            pinned: true,
            weber,
            elong,
        };
    }

    let (acc_u, acc_v) = depinned_uv_accel(
        f_drive_u,
        f_drive_v,
        f_drive,
        f_vib,
        f_pin_static,
        mass_kg,
        weber,
        (d.u, d.v, t, d.seed),
    );
    DropStepPhysics {
        acc_u,
        acc_v,
        pinned: false,
        weber,
        elong,
    }
}

#[inline]
fn furmidge_pinning_n(d_m: f32, rain_repellent: bool) -> f32 {
    let delta_cos = if rain_repellent {
        DELTA_COS_REPELLENT
    } else {
        DELTA_COS_UNTREATED
    };
    FURMIDGE_K_PIN * SIGMA_WATER_N_M * d_m * delta_cos
}

#[allow(clippy::too_many_arguments)]
fn depinned_uv_accel(
    f_drive_u: f32,
    f_drive_v: f32,
    f_drive: f32,
    f_vib: f32,
    f_pin_static: f32,
    mass_kg: f32,
    weber: f32,
    (u, v, t, seed): (f32, f32, f32, f32),
) -> (f32, f32) {
    let inv_drive = 1.0 / f_drive.max(1.0e-9);
    let dir_u = f_drive_u * inv_drive;
    let dir_v = f_drive_v * inv_drive;
    let f_excess = (f_drive + f_vib - f_pin_static * KINETIC_FRICTION_RATIO).max(0.0);
    let meander_env =
        smoothstep_f32(0.55, 1.8, weber.max(0.8)) * (1.0 - smoothstep_f32(9.5, 18.0, weber));
    let perp_u = -dir_v;
    let perp_v = dir_u;
    let meander_phase = (v * 34.0 + u * 21.0 + seed * 29.0 + t * 1.3).sin() * 0.65
        + (u * 25.0 - t * 1.8 + seed * 13.0).cos() * 0.35;
    let f_meander = f_excess
        * (0.48 * meander_env + 0.14 * (1.0 - smoothstep_f32(0.8, 8.0, weber)))
        * meander_phase;
    let norm_scale = 1.0 / (mass_kg.max(1.0e-10) * 18.0);
    (
        ((dir_u * f_excess + perp_u * f_meander) * norm_scale).clamp(-18.0, 18.0),
        ((dir_v * f_excess + perp_v * f_meander) * norm_scale).clamp(-22.0, 14.0),
    )
}

/// Deterministic splitmix-based uniform float in `[0, 1)`.
pub(super) fn next_f32(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    ((z >> 40) as f32) / 16_777_216.0
}

pub(super) fn spawn_drop_with_impact(rng: &mut u64, optics: &WindshieldOpticsFrame) -> DynamicDrop {
    let mut d = spawn_drop(rng, false);
    let flow = surface_airflow_at(d.u, d.v, optics);
    if flow.v_eff_m_s > 18.0 {
        let dir_u = flow.vel_u_m_s / flow.v_eff_m_s.max(1.0);
        let dir_v = flow.vel_v_m_s / flow.v_eff_m_s.max(1.0);
        let kick = ((flow.v_eff_m_s - 18.0) * 0.028).clamp(0.0, 1.4);
        d.vu = dir_u * kick;
        d.vv = dir_v * kick;
        d.pinned = false;
    }
    d
}

pub(super) fn spawn_drop(rng: &mut u64, uniform_spread: bool) -> DynamicDrop {
    let u = next_f32(rng) * 0.94 + 0.03;
    let v = if uniform_spread {
        next_f32(rng) * 0.92 + 0.04
    } else {
        next_f32(rng) * 0.86 + 0.05
    };
    let tier = next_f32(rng);
    let d_mm = if tier < 0.70 {
        0.95 + next_f32(rng) * 1.45
    } else {
        2.40 + next_f32(rng) * 1.95
    };
    DynamicDrop {
        u,
        v,
        vu: 0.0,
        vv: 0.0,
        d_mm,
        radius: (d_mm * 0.001_48).clamp(0.0012, 0.0074),
        prev_u: u,
        prev_v: v,
        trail_u: [u; TRAIL_PTS],
        trail_v: [v; TRAIL_PTS],
        trail_len: 1,
        trail_accum: 0.0,
        pinned: true,
        weber: 0.0,
        elong: 1.0,
        seed: next_f32(rng),
    }
}

pub(super) fn spawn_bead(rng: &mut u64) -> MicroBead {
    let d_mm = 0.35 + next_f32(rng) * 1.15;
    MicroBead {
        u: next_f32(rng) * 0.96 + 0.02,
        v: next_f32(rng) * 0.96 + 0.02,
        d_mm,
        radius: (d_mm * 0.001_45).clamp(0.0008, 0.0026),
        life: 0.5 + next_f32(rng) * 3.5,
    }
}
