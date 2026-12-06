//! Stateful aircraft-locked cockpit windshield droplet, rivulet, propwash,
//! coalescence, pooling-film, wiper-sweep, and Clear-View Screen fluid solver.

use sim_render::{WindshieldOpticsFrame, WindshieldPropulsionLayout, WindshieldWiperMode};

use raster::rasterize_surface;

mod raster;

/// Horizontal resolution of the stateful windshield normal/film texture.
pub(crate) const RAIN_W: usize = 512;
/// Vertical resolution of the stateful windshield normal/film texture.
pub(crate) const RAIN_H: usize = 320;
const DROP_COUNT: usize = 540;
const BEAD_COUNT: usize = 680;
const TEXEL_COUNT: usize = RAIN_W * RAIN_H;

/// Dynamic sliding raindrop or coalesced rivulet head on the windscreen `(u, v) in [0, 1]^2`
/// (`u = 0..1` left-to-right across A-pillars, `v = 0..1` top-brow-to-cowling).
#[derive(Clone, Copy, Debug)]
struct DynamicDrop {
    u: f32,
    v: f32,
    vu: f32,
    vv: f32,
    radius: f32,
    mass: f32,
    prev_u: f32,
    prev_v: f32,
    pinned: bool,
    seed: f32,
}

/// Static/clinging newly landed micro-bead waiting to evaporate, coalesce, or grow past stiction.
#[derive(Clone, Copy, Debug)]
struct MicroBead {
    u: f32,
    v: f32,
    radius: f32,
    life: f32,
}

/// Stateful per-slot cockpit windscreen fluid simulation advancing across frames.
pub(crate) struct WindshieldRainSim {
    drops: Vec<DynamicDrop>,
    beads: Vec<MicroBead>,
    pooling: Vec<f32>,
    rgba: Vec<u8>,
    rng: u64,
    last_time_s: f32,
    last_wiper_angle: f32,
    last_reset_epoch: u32,
    accum_time_s: f32,
}

impl Default for WindshieldRainSim {
    fn default() -> Self {
        Self::new()
    }
}

impl WindshieldRainSim {
    /// Allocates and seeds a clean stateful windshield fluid solver.
    #[must_use]
    pub(crate) fn new() -> Self {
        let mut rng = 0x9e37_79b9_7f4a_7c15_u64;
        let mut drops = Vec::with_capacity(DROP_COUNT);
        for _ in 0..DROP_COUNT {
            drops.push(spawn_drop(&mut rng, true));
        }
        let mut beads = Vec::with_capacity(BEAD_COUNT);
        for _ in 0..BEAD_COUNT {
            beads.push(spawn_bead(&mut rng));
        }
        Self {
            drops,
            beads,
            pooling: vec![0.0; TEXEL_COUNT],
            rgba: vec![0; TEXEL_COUNT * 4],
            rng,
            last_time_s: -1.0,
            last_wiper_angle: 0.10,
            last_reset_epoch: 0,
            accum_time_s: 0.0,
        }
    }

    /// Packed `RAIN_W * RAIN_H * 4` `Rgba8Unorm` texels (`nx, ny, thickness, pooling_film`).
    #[must_use]
    pub(crate) fn rgba_bytes(&self) -> &[u8] {
        &self.rgba
    }

    /// Advances the stateful fluid simulation to match `optics` at `sim_time_s` and rasterizes
    /// the GPU texture. Automatically runs a `2.4 s` warmup when `reset_epoch` increments.
    pub(crate) fn step_and_rasterize(&mut self, optics: &WindshieldOpticsFrame, sim_time_s: f32) {
        if optics.wetness <= 0.004
            && optics.wiper_wake_strength <= 0.01
            && optics.wiper_sweep_norm <= 0.01
        {
            self.pooling.fill(0.0);
            self.rgba.fill(0);
            self.last_reset_epoch = optics.reset_epoch;
            self.last_time_s = sim_time_s;
            return;
        }

        if optics.reset_epoch != self.last_reset_epoch || self.last_time_s < 0.0 {
            self.reset_state();
            self.last_reset_epoch = optics.reset_epoch;
            self.last_wiper_angle = optics.wiper_angle_rad;
            // Deterministic warmup so initial / showcase frames show fully developed drops & trails.
            let mut warm = 0_u32;
            while warm < 48 {
                self.substep(optics, 0.045, false);
                warm = warm.wrapping_add(1);
            }
            if optics.equipment.has_wiper && optics.wiper_mode != WindshieldWiperMode::Off {
                self.apply_wiper_arc(0.08, optics.wiper_angle_rad, optics.wetness);
            }
        } else {
            let mut dt = sim_time_s - self.last_time_s;
            if dt < 0.0 {
                dt += 3_600.0;
            }
            if !(0.000_5..=0.5).contains(&dt) {
                dt = 1.0 / 60.0;
            }
            let substeps = ((dt / 0.033).ceil() as u32).clamp(1, 6);
            let sub_dt = dt / f32::from(substeps as u16);
            for _ in 0..substeps {
                self.substep(optics, sub_dt, true);
            }
            self.last_wiper_angle = optics.wiper_angle_rad;
        }
        self.last_time_s = sim_time_s;
        rasterize_surface(&self.drops, &self.beads, &self.pooling, &mut self.rgba);
    }

    /// Mean vertical velocity (`+` downward toward cowl, `-` upward via propwash/airflow).
    #[cfg(test)]
    pub(crate) fn mean_vertical_velocity(&self) -> f32 {
        let mut sum = 0.0_f32;
        let mut n = 0_u32;
        for d in &self.drops {
            if !d.pinned {
                sum += d.vv;
                n = n.wrapping_add(1);
            }
        }
        if n == 0 {
            0.0
        } else {
            sum / f32::from(n as u16)
        }
    }

    /// Mean pooling water film inside `[u0..u1, v0..v1]`.
    #[cfg(test)]
    pub(crate) fn mean_region_pooling(&self, u0: f32, u1: f32, v0: f32, v1: f32) -> f32 {
        let x0 = ((u0 * RAIN_W as f32) as usize).min(RAIN_W);
        let x1 = ((u1 * RAIN_W as f32) as usize).clamp(x0, RAIN_W);
        let y0 = ((v0 * RAIN_H as f32) as usize).min(RAIN_H);
        let y1 = ((v1 * RAIN_H as f32) as usize).clamp(y0, RAIN_H);
        let mut sum = 0.0_f32;
        let mut cnt = 0_u32;
        for y in y0..y1 {
            for x in x0..x1 {
                if let Some(&val) = self.pooling.get(y * RAIN_W + x) {
                    sum += val;
                    cnt = cnt.wrapping_add(1);
                }
            }
        }
        if cnt == 0 {
            0.0
        } else {
            sum / f32::from(cnt as u16)
        }
    }

    fn reset_state(&mut self) {
        self.rng = 0x517c_c1b7_2722_0a95_u64;
        self.pooling.fill(0.0);
        self.accum_time_s = 0.0;
        for d in &mut self.drops {
            *d = spawn_drop(&mut self.rng, true);
        }
        for b in &mut self.beads {
            *b = spawn_bead(&mut self.rng);
        }
    }

    fn substep(&mut self, optics: &WindshieldOpticsFrame, dt: f32, allow_wiper_sweep: bool) {
        self.accum_time_s += dt;
        let wetness = optics.wetness.clamp(0.0, 1.0);
        let repellent = if optics.rain_repellent { 1.0 } else { 0.0 };
        let base_evap = 0.28 + 0.35 * repellent + 0.008 * optics.propwash_m_s;
        let impinge = wetness * 0.55;
        let has_nose_wash = optics.equipment.propulsion_layout
            == WindshieldPropulsionLayout::SingleNoseTractor
            && optics.propwash_m_s > 0.5;
        let mut rng = self.rng;
        for (idx, film) in self.pooling.iter_mut().enumerate() {
            let mut evap_rate = base_evap;
            if has_nose_wash {
                let u = ((idx % RAIN_W) as f32 + 0.5) / RAIN_W as f32;
                let v = ((idx / RAIN_W) as f32 + 0.5) / RAIN_H as f32;
                let du = u - 0.5;
                let bell = (-du * du / 0.16).exp() * (0.45 + 0.55 * v);
                evap_rate *= 1.0 + bell * optics.propwash_m_s * 0.14;
            }
            let ambient = *film + (impinge - *film * evap_rate) * dt * 0.45;
            *film = ambient.clamp(0.0, 0.96);
        }
        step_beads(&mut self.beads, &mut rng, optics, dt, &self.pooling);
        step_drops(
            &mut self.drops,
            &self.beads,
            &mut self.pooling,
            &mut rng,
            optics,
            dt,
            self.accum_time_s,
        );
        self.rng = rng;

        if allow_wiper_sweep
            && optics.equipment.has_wiper
            && (optics.wiper_mode != WindshieldWiperMode::Off || optics.wiper_sweep_norm > 0.01)
        {
            self.apply_wiper_arc(self.last_wiper_angle, optics.wiper_angle_rad, wetness);
        }
        if optics.equipment.has_clear_view_screen && optics.clear_view_screen {
            apply_clear_view_disc(&mut self.drops, &mut self.beads, &mut self.pooling);
        }
    }

    fn apply_wiper_arc(&mut self, a0: f32, a1: f32, wetness: f32) {
        let lo = a0.min(a1) - 0.06;
        let hi = a0.max(a1) + 0.06;
        let piv_u = 0.24_f32;
        let piv_v = 1.06_f32;
        for y in 0..RAIN_H {
            let v = (y as f32 + 0.5) / RAIN_H as f32;
            for x in 0..RAIN_W {
                let u = (x as f32 + 0.5) / RAIN_W as f32;
                let dx = u - piv_u;
                let dy = piv_v - v;
                let r = (dx * dx + dy * dy).sqrt();
                let ang = dy.atan2(dx);
                if (0.14..=0.88).contains(&r)
                    && (lo..=hi).contains(&ang)
                    && let Some(p) = self.pooling.get_mut(y * RAIN_W + x)
                {
                    *p *= 0.04;
                }
            }
        }
        for d in &mut self.drops {
            let dx = d.u - piv_u;
            let dy = piv_v - d.v;
            let r = (dx * dx + dy * dy).sqrt();
            let ang = dy.atan2(dx);
            if (0.14..=0.88).contains(&r) && (lo..=hi).contains(&ang) {
                // Sweep drop forward ahead of wiper edge or clear cleanly when returning.
                let target_a = if a1 >= a0 {
                    hi + 0.03
                } else {
                    (lo - 0.03).max(0.08)
                };
                d.u = (piv_u + target_a.cos() * r).clamp(0.02, 0.98);
                d.v = (piv_v - target_a.sin() * r).clamp(0.02, 0.98);
                d.mass *= 0.65 + 0.25 * wetness;
                d.prev_u = d.u;
                d.prev_v = d.v;
            }
        }
    }
}

fn apply_clear_view_disc(drops: &mut [DynamicDrop], beads: &mut [MicroBead], pooling: &mut [f32]) {
    // Centered on pilot's primary sightline matching shader (`g_uv = (-0.12, 0.06)`):
    let cu = (-0.12 + 0.88) / 1.76;
    let cv = (0.50 - 0.06) / 0.96;
    let r_u = 0.182 / 1.76;
    let r_v = 0.182 / 0.96;
    for y in 0..RAIN_H {
        let dv = ((y as f32 + 0.5) / RAIN_H as f32 - cv) / r_v;
        for x in 0..RAIN_W {
            let du = ((x as f32 + 0.5) / RAIN_W as f32 - cu) / r_u;
            if du * du + dv * dv < 1.0
                && let Some(p) = pooling.get_mut(y * RAIN_W + x)
            {
                *p *= 0.02;
            }
        }
    }
    for d in drops {
        let du = (d.u - cu) / r_u;
        let dv = (d.v - cv) / r_v;
        if du * du + dv * dv < 1.0 {
            d.mass *= 0.15;
            d.radius *= 0.4;
        }
    }
    for b in beads {
        let du = (b.u - cu) / r_u;
        let dv = (b.v - cv) / r_v;
        if du * du + dv * dv < 1.0 {
            b.life = 0.0;
        }
    }
}

fn step_beads(
    beads: &mut [MicroBead],
    rng: &mut u64,
    optics: &WindshieldOpticsFrame,
    dt: f32,
    pooling: &[f32],
) {
    let rate = optics.wetness.clamp(0.0, 1.0);
    let rep_scale = if optics.rain_repellent { 0.68 } else { 1.0 };
    for b in beads {
        b.life -= dt * (0.14 + 0.008 * optics.propwash_m_s);
        b.radius = (b.radius + rate * 0.0018 * dt * rep_scale).min(0.0052);
        let xi = ((b.u * RAIN_W as f32) as usize).min(RAIN_W - 1);
        let yi = ((b.v * RAIN_H as f32) as usize).min(RAIN_H - 1);
        let wiped = pooling.get(yi * RAIN_W + xi).copied().unwrap_or(1.0) < 0.02
            && optics.equipment.has_wiper
            && optics.wiper_wake_strength > 0.4;
        if b.life <= 0.0 || wiped {
            *b = spawn_bead(rng);
            b.radius *= rep_scale;
        }
    }
}

fn step_drops(
    drops: &mut [DynamicDrop],
    beads: &[MicroBead],
    pooling: &mut [f32],
    rng: &mut u64,
    optics: &WindshieldOpticsFrame,
    dt: f32,
    t: f32,
) {
    let rep_stiction = if optics.rain_repellent { 0.48 } else { 1.0 };
    let wetness = optics.wetness.clamp(0.0, 1.0);
    for (idx, d) in drops.iter_mut().enumerate() {
        let (fx, fy) = glass_force_at(d.u, d.v, optics, t, d.seed);
        let vib_kick = optics.engine_vibration * 0.25 * (t * 43.0 + d.seed * 19.0).sin().abs();
        d.mass = (d.mass + wetness * 0.055 * dt).clamp(0.02, 1.0);

        // Coalescence: sweep over nearby beads to absorb liquid & break stiction naturally.
        let mut gained = 0.0_f32;
        let check_b = beads.get(idx % BEAD_COUNT);
        if let Some(b) = check_b {
            let du = b.u - d.u;
            let dv = b.v - d.v;
            if du * du + dv * dv < (d.radius * 2.1).powi(2) {
                gained = b.radius * 2.2;
            }
        }
        d.mass = (d.mass + gained).clamp(0.02, 1.0);
        d.radius =
            (0.0028 + 0.0062 * d.mass.sqrt()) * if optics.rain_repellent { 0.72 } else { 1.0 };

        let force_mag = (fx * fx + fy * fy).sqrt() * d.mass + vib_kick;
        let thresh = 0.11 * rep_stiction;
        d.pinned = force_mag < thresh && (d.vu * d.vu + d.vv * d.vv).sqrt() < 0.015;
        d.prev_u = d.u;
        d.prev_v = d.v;

        if d.pinned {
            d.vu *= (1.0 - 12.0 * dt).max(0.0);
            d.vv *= (1.0 - 12.0 * dt).max(0.0);
        } else {
            // Surface roughness zig-zag curl bends slow creeping rivulets smoothly.
            let speed_pre = (d.vu * d.vu + d.vv * d.vv).sqrt();
            let wig_amp = (1.0 - (speed_pre * 0.75).min(0.88)) * 0.45;
            let zig = ((d.v * 34.0 + d.seed * 31.0).sin() * 0.65
                + (d.u * 23.0 + t * 1.3).cos() * 0.35)
                * wig_amp;
            let acc_u = (fx * d.mass + zig) * 2.4;
            let acc_v = (fy * d.mass) * 2.4;
            let drag = 1.0 / (1.0 + 2.2 * dt);
            d.vu = (d.vu + acc_u * dt).clamp(-3.5, 3.5) * drag;
            d.vv = (d.vv + acc_v * dt).clamp(-5.5, 2.8) * drag;
            d.u += d.vu * dt;
            d.v += d.vv * dt;
            deposit_trail(pooling, d.prev_u, d.prev_v, d.u, d.v, 0.22 + 0.42 * d.mass);
        }

        let off_glass = d.u < 0.01 || d.u > 0.99 || d.v < 0.01 || d.v > 0.99;
        if off_glass {
            *d = spawn_drop(rng, false);
        }
    }
}

fn glass_force_at(u: f32, v: f32, optics: &WindshieldOpticsFrame, t: f32, seed: f32) -> (f32, f32) {
    // Idle heavy droplets have enough weight to creep downward; full-throttle nose propwash (~35-42 m/s)
    // scales quadratically (V^2) and blasts drops/streaks violently upward and radially outward.
    let g_scale = 0.14;
    let grav_u = optics.glass_gravity_tan[0] * g_scale;
    let grav_v = -optics.glass_gravity_tan[1] * g_scale;

    // Free-stream airflow (quadratic V^2 aerodynamic shear above ~14 m/s TAS).
    let air_mag = (optics.glass_airflow_tan[0].hypot(optics.glass_airflow_tan[1]) / 18.0).powi(2);
    let air_dir_den = optics.glass_airflow_tan[0]
        .hypot(optics.glass_airflow_tan[1])
        .max(1.0e-3);
    let air_u = (optics.glass_airflow_tan[0] / air_dir_den) * air_mag * 0.42;
    let mut air_v = (-optics.glass_airflow_tan[1] / air_dir_den) * air_mag * 0.48;
    // Centerline air splits subtly right/left across nose/canopy curvature.
    let splay = (u - 0.5) * optics.glass_airflow_tan[1].max(0.0) * 0.024;

    // Single-nose tractor propwash: quadratic V^2 shear + helical swirl concentrated over nose/cowl.
    let mut wash_u = 0.0_f32;
    let mut wash_v = 0.0_f32;
    if optics.equipment.propulsion_layout == WindshieldPropulsionLayout::SingleNoseTractor
        && optics.propwash_m_s > 0.5
    {
        let du = u - 0.5;
        let bell = (-du * du / 0.18).exp() * (0.45 + 0.55 * v);
        let q_wash = (optics.propwash_m_s / 17.0).powi(2);
        let w = q_wash * bell * 2.25;
        let swirl = optics.prop_swirl_rad_s * bell * (0.28 + 0.25 * q_wash.min(4.0));
        wash_v = -w - swirl * du * 0.55;
        wash_u = swirl * (v - 0.45) + du * w * 0.65;
    }

    let gust = ((t * 3.1 + seed * 17.0).sin() * 0.06) * (1.0 + optics.propwash_m_s * 0.08);
    air_v -= (v - 0.5) * 0.012;
    (
        grav_u + air_u + splay + wash_u + gust,
        grav_v + air_v + wash_v,
    )
}

fn deposit_trail(pooling: &mut [f32], u0: f32, v0: f32, u1: f32, v1: f32, val: f32) {
    let steps = 4_u32;
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let u = u0 + (u1 - u0) * t;
        let v = v0 + (v1 - v0) * t;
        let x = ((u * RAIN_W as f32) as usize).min(RAIN_W - 1);
        let y = ((v * RAIN_H as f32) as usize).min(RAIN_H - 1);
        if let Some(cell) = pooling.get_mut(y * RAIN_W + x) {
            *cell = cell.max(val);
        }
    }
}

fn spawn_drop(rng: &mut u64, uniform_spread: bool) -> DynamicDrop {
    let u = next_f32(rng) * 0.94 + 0.03;
    let v = if uniform_spread {
        next_f32(rng) * 0.92 + 0.04
    } else {
        next_f32(rng) * 0.85 + 0.05
    };
    let mass = 0.06 + next_f32(rng) * 0.28;
    DynamicDrop {
        u,
        v,
        vu: 0.0,
        vv: 0.0,
        radius: 0.0028 + 0.0062 * mass.sqrt(),
        mass,
        prev_u: u,
        prev_v: v,
        pinned: true,
        seed: next_f32(rng),
    }
}

fn spawn_bead(rng: &mut u64) -> MicroBead {
    MicroBead {
        u: next_f32(rng) * 0.96 + 0.02,
        v: next_f32(rng) * 0.96 + 0.02,
        radius: 0.0016 + next_f32(rng) * 0.0028,
        life: 0.5 + next_f32(rng) * 3.5,
    }
}

fn next_f32(state: &mut u64) -> f32 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;
    ((z >> 40) as f32) / 16_777_216.0
}
