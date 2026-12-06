//! Stateful aircraft-locked cockpit windshield droplet, meandering rivulet spline,
//! propwash, coalescence, clear-track wake, wiper-sweep, and Clear-View Screen solver.

use sim_render::{WindshieldOpticsFrame, WindshieldWiperMode};

use raster::{
    apply_clear_view_disc, apply_wiper_arc, deposit_clear_segment, glass_force_at,
    rasterize_surface,
};

mod raster;

/// Horizontal resolution of the stateful windshield fluid potential & wake map.
pub(crate) const RAIN_W: usize = 640;
/// Vertical resolution of the stateful windshield fluid potential & wake map.
pub(crate) const RAIN_H: usize = 400;
/// Angular horizontal span of `rain_uv.x in [0, 1]` mapped around canopy boresight.
pub(crate) const WINDSHIELD_U_SPAN: f32 = 1.50;
/// Angular vertical span of `rain_uv.y in [0, 1]` mapped around canopy boresight.
pub(crate) const WINDSHIELD_V_SPAN: f32 = 0.94;
const DROP_COUNT: usize = 340;
const BEAD_COUNT: usize = 520;
const TRAIL_PTS: usize = 8;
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
    trail_u: [f32; TRAIL_PTS],
    trail_v: [f32; TRAIL_PTS],
    trail_len: u8,
    trail_accum: f32,
    pinned: bool,
    seed: f32,
}

/// Static/clinging micro-bead waiting to evaporate, coalesce, or grow past stiction.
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
    cleared: Vec<f32>,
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
            cleared: vec![0.0; TEXEL_COUNT],
            rgba: vec![0; TEXEL_COUNT * 4],
            rng,
            last_time_s: -1.0,
            last_wiper_angle: 0.12,
            last_reset_epoch: 0,
            accum_time_s: 0.0,
        }
    }

    /// Packed `RAIN_W * RAIN_H * 4` `Rgba8Unorm` texels
    /// (`R = metaball potential phi`, `G = swept clear-track mask`, `BA = local flow vu/vv`).
    #[must_use]
    pub(crate) fn rgba_bytes(&self) -> &[u8] {
        &self.rgba
    }

    /// Advances the stateful fluid simulation to match `optics` at `sim_time_s` and rasterizes
    /// the GPU texture. Automatically runs a `2.2 s` warmup when `reset_epoch` increments.
    pub(crate) fn step_and_rasterize(&mut self, optics: &WindshieldOpticsFrame, sim_time_s: f32) {
        if optics.wetness <= 0.004
            && optics.wiper_wake_strength <= 0.01
            && optics.wiper_sweep_norm <= 0.01
        {
            self.cleared.fill(0.0);
            self.rgba.fill(0);
            self.last_reset_epoch = optics.reset_epoch;
            self.last_time_s = sim_time_s;
            return;
        }

        if optics.reset_epoch != self.last_reset_epoch || self.last_time_s < 0.0 {
            self.reset_state();
            self.last_reset_epoch = optics.reset_epoch;
            self.last_wiper_angle = optics.wiper_angle_rad;
            let mut warm = 0_u32;
            while warm < 48 {
                self.substep(optics, 0.045, false);
                warm = warm.wrapping_add(1);
            }
            if optics.equipment.has_wiper && optics.wiper_mode != WindshieldWiperMode::Off {
                apply_wiper_arc(
                    &mut self.drops,
                    &mut self.beads,
                    &mut self.cleared,
                    0.12,
                    optics.wiper_angle_rad,
                    optics.wetness,
                );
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
        rasterize_surface(
            &self.drops,
            &self.beads,
            &self.cleared,
            optics,
            self.accum_time_s,
            &mut self.rgba,
        );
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

    /// Mean undisturbed pooling potential inside `[u0..u1, v0..v1]` from the rasterized `R` channel.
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
                let idx = (y * RAIN_W + x) * 4;
                if let Some(&val) = self.rgba.get(idx) {
                    sum += f32::from(val) / 255.0;
                    cnt = cnt.wrapping_add(1);
                }
            }
        }
        if cnt == 0 { 0.0 } else { sum / cnt as f32 }
    }

    /// Mean swept-clear mask (`G` channel) inside `[u0..u1, v0..v1]`.
    #[cfg(test)]
    pub(crate) fn mean_region_cleared(&self, u0: f32, u1: f32, v0: f32, v1: f32) -> f32 {
        let x0 = ((u0 * RAIN_W as f32) as usize).min(RAIN_W);
        let x1 = ((u1 * RAIN_W as f32) as usize).clamp(x0, RAIN_W);
        let y0 = ((v0 * RAIN_H as f32) as usize).min(RAIN_H);
        let y1 = ((v1 * RAIN_H as f32) as usize).clamp(y0, RAIN_H);
        let mut sum = 0.0_f32;
        let mut cnt = 0_u32;
        for y in y0..y1 {
            for x in x0..x1 {
                if let Some(&val) = self.cleared.get(y * RAIN_W + x) {
                    sum += val;
                    cnt = cnt.wrapping_add(1);
                }
            }
        }
        if cnt == 0 { 0.0 } else { sum / cnt as f32 }
    }

    fn reset_state(&mut self) {
        self.rng = 0x517c_c1b7_2722_0a95_u64;
        self.cleared.fill(0.0);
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
        let re_nucleate = (0.14 + 0.36 * wetness) * dt;
        for cell in &mut self.cleared {
            *cell = (*cell - re_nucleate).max(0.0);
        }
        let mut rng = self.rng;
        step_beads(&mut self.beads, &mut rng, optics, dt, &self.cleared);
        step_drops(
            &mut self.drops,
            &self.beads,
            &mut self.cleared,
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
            apply_wiper_arc(
                &mut self.drops,
                &mut self.beads,
                &mut self.cleared,
                self.last_wiper_angle,
                optics.wiper_angle_rad,
                wetness,
            );
        }
        if optics.equipment.has_clear_view_screen && optics.clear_view_screen {
            apply_clear_view_disc(&mut self.drops, &mut self.beads, &mut self.cleared);
        }
    }
}

fn step_beads(
    beads: &mut [MicroBead],
    rng: &mut u64,
    optics: &WindshieldOpticsFrame,
    dt: f32,
    cleared: &[f32],
) {
    let rate = optics.wetness.clamp(0.0, 1.0);
    let rep_scale = if optics.rain_repellent { 0.68 } else { 1.0 };
    for b in beads {
        b.life -= dt * (0.14 + 0.008 * optics.propwash_m_s);
        b.radius = (b.radius + rate * 0.0014 * dt * rep_scale).min(0.0034);
        let xi = ((b.u * RAIN_W as f32) as usize).min(RAIN_W - 1);
        let yi = ((b.v * RAIN_H as f32) as usize).min(RAIN_H - 1);
        let in_clear_wake = cleared.get(yi * RAIN_W + xi).copied().unwrap_or(0.0) > 0.45;
        if b.life <= 0.0 || in_clear_wake {
            *b = spawn_bead(rng);
            b.radius *= rep_scale;
        }
    }
}

fn step_drops(
    drops: &mut [DynamicDrop],
    beads: &[MicroBead],
    cleared: &mut [f32],
    rng: &mut u64,
    optics: &WindshieldOpticsFrame,
    dt: f32,
    t: f32,
) {
    let rep_stiction = if optics.rain_repellent { 0.48 } else { 1.0 };
    let wetness = optics.wetness.clamp(0.0, 1.0);
    for (idx, d) in drops.iter_mut().enumerate() {
        let (fx, fy) = glass_force_at(d.u, d.v, optics, t, d.seed);
        let vib_kick = optics.engine_vibration * 0.24 * (t * 43.0 + d.seed * 19.0).sin().abs();
        d.mass = (d.mass + wetness * 0.052 * dt).clamp(0.02, 1.0);

        if let Some(b) = beads.get(idx % BEAD_COUNT) {
            let du = b.u - d.u;
            let dv = b.v - d.v;
            if du * du + dv * dv < (d.radius * 2.2).powi(2) {
                d.mass = (d.mass + b.radius * 2.4).clamp(0.02, 1.0);
            }
        }
        d.radius =
            (0.0020 + 0.0046 * d.mass.sqrt()) * if optics.rain_repellent { 0.75 } else { 1.0 };

        let force_len = (fx * fx + fy * fy).sqrt();
        let force_mag = force_len * d.mass + vib_kick;
        let thresh = 0.068 * rep_stiction;
        d.pinned = force_mag < thresh && (d.vu * d.vu + d.vv * d.vv).sqrt() < 0.015;
        d.prev_u = d.u;
        d.prev_v = d.v;

        if d.pinned {
            d.vu *= (1.0 - 12.0 * dt).max(0.0);
            d.vv *= (1.0 - 12.0 * dt).max(0.0);
        } else {
            // Surface roughness wanders gently (~15% transverse meander) along the true force vector
            // instead of launching idle drops sideways across the glass.
            let speed_pre = (d.vu * d.vu + d.vv * d.vv).sqrt();
            let inv_f = 1.0 / force_len.max(1.0e-3);
            let perp_u = -fy * inv_f;
            let perp_v = fx * inv_f;
            let wig_amp = (1.0 - (speed_pre * 0.72).min(0.88)) * force_len * d.mass * 0.34;
            let zig = ((d.v * 38.0 + d.seed * 31.0).sin() * 0.65
                + (d.u * 27.0 + t * 1.4 + d.seed * 11.0).cos() * 0.35)
                * wig_amp;
            let acc_u = (fx * d.mass + perp_u * zig) * 2.2;
            let acc_v = (fy * d.mass + perp_v * zig) * 2.2;
            let drag = 1.0 / (1.0 + 2.5 * dt);
            d.vu = (d.vu + acc_u * dt).clamp(-2.8, 2.8) * drag;
            d.vv = (d.vv + acc_v * dt).clamp(-4.2, 2.2) * drag;
            d.u += d.vu * dt;
            d.v += d.vv * dt;
            record_trail_point(d, cleared);
        }

        if d.u < 0.01 || d.u > 0.99 || d.v < 0.01 || d.v > 0.99 {
            *d = spawn_drop(rng, false);
        }
    }
}

fn record_trail_point(d: &mut DynamicDrop, cleared: &mut [f32]) {
    let seg_len = (d.u - d.prev_u).hypot(d.v - d.prev_v);
    d.trail_accum += seg_len;
    deposit_clear_segment(cleared, d.prev_u, d.prev_v, d.u, d.v, d.radius * 1.45);
    if d.trail_accum < 0.0085 {
        return;
    }
    d.trail_accum = 0.0;
    let count = usize::from(d.trail_len);
    if count < TRAIL_PTS {
        if let (Some(tu), Some(tv)) = (d.trail_u.get_mut(count), d.trail_v.get_mut(count)) {
            *tu = d.u;
            *tv = d.v;
            d.trail_len = d.trail_len.saturating_add(1);
        }
    } else {
        d.trail_u.copy_within(1.., 0);
        d.trail_v.copy_within(1.., 0);
        if let Some(last) = d.trail_u.last_mut() {
            *last = d.u;
        }
        if let Some(last) = d.trail_v.last_mut() {
            *last = d.v;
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
    let tier = next_f32(rng);
    let mass = if tier < 0.74 {
        0.04 + next_f32(rng) * 0.16
    } else {
        0.22 + next_f32(rng) * 0.36
    };
    DynamicDrop {
        u,
        v,
        vu: 0.0,
        vv: 0.0,
        radius: 0.0020 + 0.0046 * mass.sqrt(),
        mass,
        prev_u: u,
        prev_v: v,
        trail_u: [u; TRAIL_PTS],
        trail_v: [v; TRAIL_PTS],
        trail_len: 1,
        trail_accum: 0.0,
        pinned: true,
        seed: next_f32(rng),
    }
}

fn spawn_bead(rng: &mut u64) -> MicroBead {
    MicroBead {
        u: next_f32(rng) * 0.96 + 0.02,
        v: next_f32(rng) * 0.96 + 0.02,
        radius: 0.0014 + next_f32(rng) * 0.0018,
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
