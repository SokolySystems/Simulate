//! Smooth C^2 metaball height potential, slender tapering 8-point rivulet splines,
//! wiper bead push ridges, Clear View disc clearing, and local flow encoding.

use sim_render::{WindshieldOpticsFrame, WindshieldPropulsionLayout};

use super::{DynamicDrop, MicroBead, RAIN_H, RAIN_W, WINDSHIELD_U_SPAN, WINDSHIELD_V_SPAN};

const WIPER_PIVOT_GU: f32 = -0.40;
const WIPER_PIVOT_GV: f32 = -0.32;
const WIPER_INNER_G: f32 = 0.11;
const WIPER_ARM_LEN_G: f32 = 0.80;
const CV_CENTER_GU: f32 = -0.12;
const CV_CENTER_GV: f32 = 0.05;
const CV_RADIUS_G: f32 = 0.175;

#[inline]
fn uv_to_g(u: f32, v: f32) -> (f32, f32) {
    ((u - 0.5) * WINDSHIELD_U_SPAN, (0.5 - v) * WINDSHIELD_V_SPAN)
}

#[inline]
fn g_to_uv(gu: f32, gv: f32) -> (f32, f32) {
    (0.5 + gu / WINDSHIELD_U_SPAN, 0.5 - gv / WINDSHIELD_V_SPAN)
}

/// Clears drops/film along the wiper's swept sector in unified canopy `(g_u, g_v)` coordinates
/// and pushes a realistic fraction of displaced water as compact beads along the blade edge.
pub(super) fn apply_wiper_arc(
    drops: &mut [DynamicDrop],
    beads: &mut [MicroBead],
    cleared: &mut [f32],
    a0: f32,
    a1: f32,
    wetness: f32,
) {
    let lo = a0.min(a1) - 0.05;
    let hi = a0.max(a1) + 0.05;
    for y in 0..RAIN_H {
        let v = (y as f32 + 0.5) / RAIN_H as f32;
        for x in 0..RAIN_W {
            let u = (x as f32 + 0.5) / RAIN_W as f32;
            let (gu, gv) = uv_to_g(u, v);
            let r = (gu - WIPER_PIVOT_GU).hypot(gv - WIPER_PIVOT_GV);
            let ang = (gv - WIPER_PIVOT_GV).atan2(gu - WIPER_PIVOT_GU);
            if (WIPER_INNER_G..=WIPER_ARM_LEN_G).contains(&r)
                && (lo..=hi).contains(&ang)
                && let Some(cell) = cleared.get_mut(y * RAIN_W + x)
            {
                *cell = cell.max(0.96);
            }
        }
    }
    for (idx, d) in drops.iter_mut().enumerate() {
        let (gu, gv) = uv_to_g(d.u, d.v);
        let r = (gu - WIPER_PIVOT_GU).hypot(gv - WIPER_PIVOT_GV);
        let ang = (gv - WIPER_PIVOT_GV).atan2(gu - WIPER_PIVOT_GU);
        if (WIPER_INNER_G..=WIPER_ARM_LEN_G).contains(&r) && (lo..=hi).contains(&ang) {
            // Only ~25% of swept drops remain pushed as clean spherical beads on the leading lip;
            // the rest shed off the swept blade rather than forming a tangled cluster.
            let target_a = if a1 >= a0 {
                hi + 0.014 + 0.010 * (d.seed - 0.5)
            } else {
                (lo - 0.014).max(0.08)
            };
            let push_to_rim = idx.is_multiple_of(4);
            let (nu, nv) = if push_to_rim {
                g_to_uv(
                    WIPER_PIVOT_GU + target_a.cos() * r,
                    WIPER_PIVOT_GV + target_a.sin() * r,
                )
            } else {
                g_to_uv(
                    WIPER_PIVOT_GU + (0.10 + 1.44 * d.seed).cos() * (WIPER_ARM_LEN_G + 0.015),
                    WIPER_PIVOT_GV + (0.10 + 1.44 * d.seed).sin() * (WIPER_ARM_LEN_G + 0.015),
                )
            };
            d.u = nu.clamp(0.02, 0.98);
            d.v = nv.clamp(0.02, 0.98);
            d.mass = (0.08 + 0.14 * wetness * d.seed).clamp(0.04, 0.30);
            d.radius = 0.0018 + 0.0032 * d.mass.sqrt();
            d.trail_u = [d.u; super::TRAIL_PTS];
            d.trail_v = [d.v; super::TRAIL_PTS];
            d.trail_len = 1;
            d.prev_u = d.u;
            d.prev_v = d.v;
        }
    }
    for b in beads {
        let (gu, gv) = uv_to_g(b.u, b.v);
        let r = (gu - WIPER_PIVOT_GU).hypot(gv - WIPER_PIVOT_GV);
        let ang = (gv - WIPER_PIVOT_GV).atan2(gu - WIPER_PIVOT_GU);
        if (WIPER_INNER_G..=WIPER_ARM_LEN_G).contains(&r) && (lo..=hi).contains(&ang) {
            b.life = 0.0;
        }
    }
}

/// Clears drops and micro-beads inside the heated spinning Clear View Screen disc.
pub(super) fn apply_clear_view_disc(
    drops: &mut [DynamicDrop],
    beads: &mut [MicroBead],
    cleared: &mut [f32],
) {
    for y in 0..RAIN_H {
        let v = (y as f32 + 0.5) / RAIN_H as f32;
        for x in 0..RAIN_W {
            let u = (x as f32 + 0.5) / RAIN_W as f32;
            let (gu, gv) = uv_to_g(u, v);
            if (gu - CV_CENTER_GU).hypot(gv - CV_CENTER_GV) < CV_RADIUS_G
                && let Some(cell) = cleared.get_mut(y * RAIN_W + x)
            {
                *cell = 1.0;
            }
        }
    }
    for d in drops {
        let (gu, gv) = uv_to_g(d.u, d.v);
        if (gu - CV_CENTER_GU).hypot(gv - CV_CENTER_GV) < CV_RADIUS_G {
            d.mass *= 0.06;
            d.radius *= 0.28;
            d.trail_len = 1;
            d.trail_u = [d.u; super::TRAIL_PTS];
            d.trail_v = [d.v; super::TRAIL_PTS];
        }
    }
    for b in beads {
        let (gu, gv) = uv_to_g(b.u, b.v);
        if (gu - CV_CENTER_GU).hypot(gv - CV_CENTER_GV) < CV_RADIUS_G {
            b.life = 0.0;
        }
    }
}

/// Marks swept clear channel behind a moving droplet segment in `cleared`.
pub(super) fn deposit_clear_segment(
    cleared: &mut [f32],
    u0: f32,
    v0: f32,
    u1: f32,
    v1: f32,
    rad: f32,
) {
    let steps = 4_u32;
    let rx = ((rad * RAIN_W as f32).ceil() as i32).clamp(1, 4);
    let ry = ((rad * RAIN_H as f32).ceil() as i32).clamp(1, 4);
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let cx = ((u0 + (u1 - u0) * t) * RAIN_W as f32) as i32;
        let cy = ((v0 + (v1 - v0) * t) * RAIN_H as f32) as i32;
        for dy in -ry..=ry {
            let y = cy + dy;
            if !(0..RAIN_H as i32).contains(&y) {
                continue;
            }
            for dx in -rx..=rx {
                let x = cx + dx;
                if !(0..RAIN_W as i32).contains(&x) {
                    continue;
                }
                let d2 = (dx as f32 / rx as f32).powi(2) + (dy as f32 / ry as f32).powi(2);
                if d2 <= 1.0
                    && let Some(cell) = cleared.get_mut(y as usize * RAIN_W + x as usize)
                {
                    *cell = cell.max(1.0 - d2 * 0.45);
                }
            }
        }
    }
}

/// Computes deterministic body-projected tangential gravity, free-stream airflow splay,
/// and nose propwash shear at normalized windscreen coordinate `(u, v)`.
pub(super) fn glass_force_at(
    u: f32,
    v: f32,
    optics: &WindshieldOpticsFrame,
    t: f32,
    seed: f32,
) -> (f32, f32) {
    let g_scale = 0.18;
    let grav_u = optics.glass_gravity_tan[0] * g_scale;
    let grav_v = -optics.glass_gravity_tan[1] * g_scale;

    let air_mag = (optics.glass_airflow_tan[0].hypot(optics.glass_airflow_tan[1]) / 18.0).powi(2);
    let air_dir_den = optics.glass_airflow_tan[0]
        .hypot(optics.glass_airflow_tan[1])
        .max(1.0e-3);
    let air_u = (optics.glass_airflow_tan[0] / air_dir_den) * air_mag * 0.36;
    let air_v = (-optics.glass_airflow_tan[1] / air_dir_den) * air_mag * 0.52;
    let splay = (u - 0.5) * optics.glass_airflow_tan[1].max(0.0) * 0.032;

    let mut wash_u = 0.0_f32;
    let mut wash_v = 0.0_f32;
    if optics.equipment.propulsion_layout == WindshieldPropulsionLayout::SingleNoseTractor
        && optics.propwash_m_s > 6.5
    {
        let du = u - 0.5;
        let bell = (-du * du / 0.18).exp() * (0.45 + 0.55 * v);
        let wash_gate = ((optics.propwash_m_s - 6.5) / 6.0).clamp(0.0, 1.0);
        let q_wash = (optics.propwash_m_s / 17.0).powi(2) * wash_gate;
        let w = q_wash * bell * 2.35;
        let swirl = optics.prop_swirl_rad_s * bell * wash_gate * (0.24 + 0.20 * q_wash.min(4.0));
        wash_v = -w - swirl * du * 0.40;
        wash_u = swirl * (v - 0.45) * 0.65 + du * w * 0.58;
    }

    let flow_u = grav_u + air_u + splay + wash_u;
    let flow_v = grav_v + air_v + wash_v;
    let gust = ((t * 2.7 + seed * 17.0).sin() * 0.025) * flow_u.hypot(flow_v);
    (flow_u + gust, flow_v)
}

/// Rasterizes additive smooth C^2 metaball potential (`R`), cleared trail mask (`G`),
/// and smooth canopy flow velocity (`B, A`) into `rgba`.
pub(super) fn rasterize_surface(
    drops: &[DynamicDrop],
    beads: &[MicroBead],
    cleared: &[f32],
    optics: &WindshieldOpticsFrame,
    t: f32,
    rgba: &mut [u8],
) {
    let mut phi = vec![0.0_f32; RAIN_W * RAIN_H];

    for b in beads {
        splat_metaball(&mut phi, b.u, b.v, (b.radius * 1.15).max(0.0018), 0.34);
    }
    for d in drops {
        splat_drop_and_spline(&mut phi, d);
    }

    const STEP: usize = 8;
    let cw = RAIN_W / STEP + 1;
    let ch = RAIN_H / STEP + 1;
    let mut flow = vec![(0.0_f32, 0.0_f32); cw * ch];
    for gy in 0..ch {
        let v = ((gy * STEP) as f32 / RAIN_H as f32).min(1.0);
        for gx in 0..cw {
            let u = ((gx * STEP) as f32 / RAIN_W as f32).min(1.0);
            if let Some(slot) = flow.get_mut(gy * cw + gx) {
                *slot = glass_force_at(u, v, optics, t, 0.37);
            }
        }
    }

    for y in 0..RAIN_H {
        let gy = (y / STEP).min(ch - 1);
        for x in 0..RAIN_W {
            let gx = (x / STEP).min(cw - 1);
            let idx = y * RAIN_W + x;
            let p = phi.get(idx).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let clr = cleared.get(idx).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let (fu, fv) = flow.get(gy * cw + gx).copied().unwrap_or((0.0, 0.0));
            let base = idx * 4;
            if let Some(px) = rgba.get_mut(base..base + 4) {
                let b0 = (p * 255.0).round() as u8;
                let b1 = (clr * 255.0).round() as u8;
                let b2 = ((fu.clamp(-3.2, 3.2) / 3.2 * 0.5 + 0.5) * 255.0).round() as u8;
                let b3 = ((fv.clamp(-3.2, 3.2) / 3.2 * 0.5 + 0.5) * 255.0).round() as u8;
                px.copy_from_slice(&[b0, b1, b2, b3]);
            }
        }
    }
}

fn splat_drop_and_spline(phi: &mut [f32], d: &DynamicDrop) {
    let speed = (d.vu * d.vu + d.vv * d.vv).sqrt();
    let count = usize::from(d.trail_len);
    // Keep trails slender and necking naturally behind bulbous heads, breaking into fine
    // pinpoint beads instead of drawing long uniform tubes.
    if count >= 2 && speed > 0.045 {
        let tail_start = count.saturating_sub(4);
        for i in tail_start..count.saturating_sub(1) {
            let frac = (i - tail_start + 1) as f32 / (count - tail_start) as f32;
            let (Some(&u0), Some(&v0), Some(&u1), Some(&v1)) = (
                d.trail_u.get(i),
                d.trail_v.get(i),
                d.trail_u.get(i + 1),
                d.trail_v.get(i + 1),
            ) else {
                break;
            };
            let w_r = (d.radius * (0.11 + 0.18 * frac)).max(0.0012);
            let w_s = 0.12 + 0.24 * frac;
            if frac < 0.55 && (i + usize::from(d.seed > 0.5)).is_multiple_of(2) {
                splat_metaball(phi, u0, v0, (d.radius * 0.28).max(0.0014), 0.34);
            } else {
                splat_capsule(phi, u0, v0, u1, v1, w_r, w_s);
            }
        }
        if let (Some(&lu), Some(&lv)) = (d.trail_u.get(count - 1), d.trail_v.get(count - 1)) {
            splat_capsule(phi, lu, lv, d.u, d.v, (d.radius * 0.30).max(0.0014), 0.40);
        }
    }
    let head_r = (d.radius * 1.18).max(0.0024);
    let head_w = 0.68 + 0.30 * d.mass;
    splat_metaball(phi, d.u, d.v, head_r, head_w);
    if speed > 0.05 {
        let dir_u = d.vu / speed;
        let dir_v = d.vv / speed;
        splat_metaball(
            phi,
            (d.u - dir_u * d.radius * 0.55).clamp(0.01, 0.99),
            (d.v - dir_v * d.radius * 0.55).clamp(0.01, 0.99),
            (head_r * 0.68).max(0.0018),
            head_w * 0.58,
        );
    }
}

fn splat_capsule(phi: &mut [f32], u0: f32, v0: f32, u1: f32, v1: f32, r: f32, weight: f32) {
    let du = u1 - u0;
    let dv = v1 - v0;
    let dist = du.hypot(dv);
    let steps = ((dist / (r * 0.65)).ceil() as u32).clamp(1, 8);
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        splat_metaball(phi, u0 + du * t, v0 + dv * t, r, weight);
    }
}

fn splat_metaball(phi: &mut [f32], cu: f32, cv: f32, radius_u: f32, weight: f32) {
    let aspect = WINDSHIELD_U_SPAN / WINDSHIELD_V_SPAN;
    let radius_v = radius_u * aspect;
    let x0 =
        (((cu - radius_u) * RAIN_W as f32).floor() as i32).clamp(0, RAIN_W as i32 - 1) as usize;
    let x1 = (((cu + radius_u) * RAIN_W as f32).ceil() as i32).clamp(0, RAIN_W as i32 - 1) as usize;
    let y0 =
        (((cv - radius_v) * RAIN_H as f32).floor() as i32).clamp(0, RAIN_H as i32 - 1) as usize;
    let y1 = (((cv + radius_v) * RAIN_H as f32).ceil() as i32).clamp(0, RAIN_H as i32 - 1) as usize;
    let inv_rx = 1.0 / radius_u.max(0.0012);
    let inv_ry = 1.0 / radius_v.max(0.0012);

    for y in y0..=y1 {
        let dy = ((y as f32 + 0.5) / RAIN_H as f32 - cv) * inv_ry;
        for x in x0..=x1 {
            let dx = ((x as f32 + 0.5) / RAIN_W as f32 - cu) * inv_rx;
            let r2 = dx * dx + dy * dy;
            if r2 < 1.0
                && let Some(cell) = phi.get_mut(y * RAIN_W + x)
            {
                let k = (1.0 - r2) * (1.0 - r2) * weight;
                *cell = (*cell + k).min(1.0);
            }
        }
    }
}
