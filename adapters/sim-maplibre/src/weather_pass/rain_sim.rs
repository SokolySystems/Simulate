//! Stateful aircraft-locked cockpit windshield fluid solver with Furmidge critical-diameter
//! depinning, 32x20 spatial-hash coalescence, 12-point rivulet/streak splines, and
//! high-speed sheared liquid sheet transition.

use sim_render::{WindshieldOpticsFrame, WindshieldWiperMode};

use physics::{drop_forces_and_regime, spawn_bead, spawn_drop, spawn_drop_with_impact};
use raster::{apply_clear_view_disc, apply_wiper_arc, deposit_clear_segment, rasterize_surface};

mod physics;
mod raster;

/// Horizontal resolution of the stateful windshield fluid potential & wake map.
pub(crate) const RAIN_W: usize = 640;
/// Vertical resolution of the stateful windshield fluid potential & wake map.
pub(crate) const RAIN_H: usize = 400;
/// Angular horizontal span of `rain_uv.x in [0, 1]` mapped around canopy boresight.
pub(crate) const WINDSHIELD_U_SPAN: f32 = 1.50;
/// Angular vertical span of `rain_uv.y in [0, 1]` mapped around canopy boresight.
pub(crate) const WINDSHIELD_V_SPAN: f32 = 0.94;
const DROP_COUNT: usize = 360;
const BEAD_COUNT: usize = 720;
pub(super) const TRAIL_PTS: usize = 12;
const HASH_W: usize = 32;
const HASH_H: usize = 20;
const TEXEL_COUNT: usize = RAIN_W * RAIN_H;

/// Dynamic/sessile raindrop particle with true physical diameter (`mm`), 12-point spline
/// history, Weber elongation, and Furmidge stick-slip pinning state.
#[derive(Clone, Copy, Debug)]
pub(super) struct DynamicDrop {
    pub(super) u: f32,
    pub(super) v: f32,
    pub(super) vu: f32,
    pub(super) vv: f32,
    pub(super) d_mm: f32,
    pub(super) radius: f32,
    pub(super) prev_u: f32,
    pub(super) prev_v: f32,
    pub(super) trail_u: [f32; TRAIL_PTS],
    pub(super) trail_v: [f32; TRAIL_PTS],
    pub(super) trail_len: u8,
    pub(super) trail_accum: f32,
    pub(super) pinned: bool,
    pub(super) weber: f32,
    pub(super) elong: f32,
    pub(super) seed: f32,
}

/// Static micro-bead (`0.35..1.6 mm`) waiting to grow past `D_crit(V)` or be coalesced.
#[derive(Clone, Copy, Debug)]
pub(super) struct MicroBead {
    pub(super) u: f32,
    pub(super) v: f32,
    pub(super) d_mm: f32,
    pub(super) radius: f32,
    pub(super) life: f32,
}

/// Stateful per-slot cockpit windscreen fluid simulation advancing across frames.
pub(crate) struct WindshieldRainSim {
    drops: Vec<DynamicDrop>,
    beads: Vec<MicroBead>,
    cleared: Vec<f32>,
    rgba: Vec<u8>,
    bead_buckets: Vec<Vec<usize>>,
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
            bead_buckets: (0..HASH_W * HASH_H)
                .map(|_| Vec::with_capacity(4))
                .collect(),
            rng,
            last_time_s: -1.0,
            last_wiper_angle: 0.12,
            last_reset_epoch: 0,
            accum_time_s: 0.0,
        }
    }

    /// Packed `RAIN_W * RAIN_H * 4` `Rgba8Unorm` texels
    /// (`R = metaball potential`, `G = clear wake`, `B = sheared sheet`, `A = speed regime`).
    #[must_use]
    pub(crate) fn rgba_bytes(&self) -> &[u8] {
        &self.rgba
    }

    /// Advances the stateful fluid simulation to match `optics` at `sim_time_s` and rasterizes
    /// the GPU texture. Automatically runs a warmup when `reset_epoch` increments.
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
            &mut self.rgba,
        );
    }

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
        if n == 0 { 0.0 } else { sum / n as f32 }
    }

    #[cfg(test)]
    pub(crate) fn depinned_fraction(&self) -> f32 {
        let moving = self.drops.iter().filter(|d| !d.pinned).count();
        moving as f32 / self.drops.len().max(1) as f32
    }

    #[cfg(test)]
    pub(crate) fn mean_pinned_and_moving_diameter_mm(&self) -> (f32, f32) {
        let (mut sp, mut np) = (0.0_f32, 0_u32);
        let (mut sm, mut nm) = (0.0_f32, 0_u32);
        for d in &self.drops {
            if d.pinned {
                sp += d.d_mm;
                np = np.wrapping_add(1);
            } else {
                sm += d.d_mm;
                nm = nm.wrapping_add(1);
            }
        }
        (
            if np == 0 { 0.0 } else { sp / np as f32 },
            if nm == 0 { 0.0 } else { sm / nm as f32 },
        )
    }

    #[cfg(test)]
    pub(crate) fn mean_weber_and_elongation(&self) -> (f32, f32) {
        let n = self.drops.len().max(1) as f32;
        let sw: f32 = self.drops.iter().map(|d| d.weber).sum();
        let se: f32 = self.drops.iter().map(|d| d.elong).sum();
        (sw / n, se / n)
    }

    #[cfg(test)]
    pub(crate) fn mean_channel(&self, channel: usize, u0: f32, u1: f32, v0: f32, v1: f32) -> f32 {
        let x0 = ((u0 * RAIN_W as f32) as usize).min(RAIN_W);
        let x1 = ((u1 * RAIN_W as f32) as usize).clamp(x0, RAIN_W);
        let y0 = ((v0 * RAIN_H as f32) as usize).min(RAIN_H);
        let y1 = ((v1 * RAIN_H as f32) as usize).clamp(y0, RAIN_H);
        let mut sum = 0.0_f32;
        let mut cnt = 0_u32;
        for y in y0..y1 {
            for x in x0..x1 {
                let idx = (y * RAIN_W + x) * 4 + channel.min(3);
                if let Some(&val) = self.rgba.get(idx) {
                    sum += f32::from(val) / 255.0;
                    cnt = cnt.wrapping_add(1);
                }
            }
        }
        if cnt == 0 { 0.0 } else { sum / cnt as f32 }
    }

    #[cfg(test)]
    pub(crate) fn mean_region_pooling(&self, u0: f32, u1: f32, v0: f32, v1: f32) -> f32 {
        self.mean_channel(0, u0, u1, v0, v1)
    }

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
        let re_nucleate = (0.14 + 0.34 * wetness) * dt;
        for cell in &mut self.cleared {
            *cell = (*cell - re_nucleate).max(0.0);
        }
        let mut rng = self.rng;
        step_beads(&mut self.beads, &mut rng, optics, dt, &self.cleared);
        rebuild_bead_hash(&self.beads, &mut self.bead_buckets);
        step_drops(
            &mut self.drops,
            &mut self.beads,
            &self.bead_buckets,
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

fn rebuild_bead_hash(beads: &[MicroBead], buckets: &mut [Vec<usize>]) {
    for b in buckets.iter_mut() {
        b.clear();
    }
    for (idx, bead) in beads.iter().enumerate() {
        let hx = ((bead.u * HASH_W as f32) as usize).min(HASH_W - 1);
        let hy = ((bead.v * HASH_H as f32) as usize).min(HASH_H - 1);
        if let Some(bucket) = buckets.get_mut(hy * HASH_W + hx) {
            bucket.push(idx);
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
    let rep_scale = if optics.rain_repellent { 0.72 } else { 1.0 };
    for b in beads {
        b.life -= dt * (0.14 + 0.008 * optics.propwash_m_s);
        b.d_mm = (b.d_mm + rate * 0.24 * dt * rep_scale).min(1.65);
        b.radius = (b.d_mm * 0.001_45 * rep_scale).clamp(0.0008, 0.0028);
        let xi = ((b.u * RAIN_W as f32) as usize).min(RAIN_W - 1);
        let yi = ((b.v * RAIN_H as f32) as usize).min(RAIN_H - 1);
        let in_clear_wake = cleared.get(yi * RAIN_W + xi).copied().unwrap_or(0.0) > 0.45;
        if b.life <= 0.0 || in_clear_wake {
            *b = spawn_bead(rng);
            b.d_mm *= rep_scale;
            b.radius *= rep_scale;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn step_drops(
    drops: &mut [DynamicDrop],
    beads: &mut [MicroBead],
    bead_buckets: &[Vec<usize>],
    cleared: &mut [f32],
    rng: &mut u64,
    optics: &WindshieldOpticsFrame,
    dt: f32,
    t: f32,
) {
    let wetness = optics.wetness.clamp(0.0, 1.0);
    let rep_rad = if optics.rain_repellent { 0.78 } else { 1.0 };
    for d in drops.iter_mut() {
        d.d_mm = (d.d_mm + wetness * 0.16 * dt).min(4.8);
        d.radius = (d.d_mm * 0.001_48 * rep_rad).clamp(0.0012, 0.0074);
        let speed_uv = d.vu.hypot(d.vv);
        let phys = drop_forces_and_regime(d, optics, t, speed_uv);
        d.pinned = phys.pinned;
        d.weber = phys.weber;
        d.elong = phys.elong;
        d.prev_u = d.u;
        d.prev_v = d.v;

        if phys.pinned {
            d.vu *= (1.0 - 12.0 * dt).max(0.0);
            d.vv *= (1.0 - 12.0 * dt).max(0.0);
        } else {
            let drag = 1.0 / (1.0 + 3.0 * dt);
            d.vu = (d.vu + phys.acc_u * dt).clamp(-3.4, 3.4) * drag;
            d.vv = (d.vv + phys.acc_v * dt).clamp(-4.4, 2.4) * drag;
            d.u += d.vu * dt;
            d.v += d.vv * dt;
            absorb_nearby_beads(d, beads, bead_buckets, rng);
            d.radius = (d.d_mm * 0.001_48 * rep_rad).clamp(0.0012, 0.0074);
            record_trail_point(d, cleared);
        }

        if d.u < 0.01 || d.u > 0.99 || d.v < 0.01 || d.v > 0.99 {
            *d = spawn_drop_with_impact(rng, optics);
        }
    }
}

fn absorb_nearby_beads(
    d: &mut DynamicDrop,
    beads: &mut [MicroBead],
    buckets: &[Vec<usize>],
    rng: &mut u64,
) {
    let cx = ((d.u * HASH_W as f32) as i32).clamp(0, HASH_W as i32 - 1);
    let cy = ((d.v * HASH_H as f32) as i32).clamp(0, HASH_H as i32 - 1);
    let sweep_r2 = (d.radius * 1.9).powi(2);
    let mut vol3 = d.d_mm * d.d_mm * d.d_mm;
    for hy in (cy - 1).max(0)..=(cy + 1).min(HASH_H as i32 - 1) {
        for hx in (cx - 1).max(0)..=(cx + 1).min(HASH_W as i32 - 1) {
            let Some(list) = buckets.get(hy as usize * HASH_W + hx as usize) else {
                continue;
            };
            for &b_idx in list {
                let Some(b) = beads.get_mut(b_idx) else {
                    continue;
                };
                if (b.u - d.u).powi(2) + (b.v - d.v).powi(2) < sweep_r2 {
                    vol3 = (vol3 + b.d_mm * b.d_mm * b.d_mm).min(115.0);
                    *b = spawn_bead(rng);
                }
            }
        }
    }
    d.d_mm = vol3.cbrt().clamp(0.6, 4.85);
}

fn record_trail_point(d: &mut DynamicDrop, cleared: &mut [f32]) {
    let seg_len = (d.u - d.prev_u).hypot(d.v - d.prev_v);
    d.trail_accum += seg_len;
    deposit_clear_segment(cleared, d.prev_u, d.prev_v, d.u, d.v, d.radius * 1.45);
    if d.trail_accum < 0.008 {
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
        if let (Some(lu), Some(lv)) = (d.trail_u.last_mut(), d.trail_v.last_mut()) {
            *lu = d.u;
            *lv = d.v;
        }
    }
}
