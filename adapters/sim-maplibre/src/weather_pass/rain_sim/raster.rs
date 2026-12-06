//! Analytical spherical-cap meniscus slope & streak-trail rasterizer for [`WindshieldRainSim`].

use super::{DynamicDrop, MicroBead, RAIN_H, RAIN_W};

/// Rasterizes pooling film, micro-beads, and speed-elongated sliding droplets into `rgba`
/// (`R = nx * 0.5 + 0.5`, `G = ny * 0.5 + 0.5`, `B = drop_height`, `A = pooling_film`).
pub(super) fn rasterize_surface(
    drops: &[DynamicDrop],
    beads: &[MicroBead],
    pooling: &[f32],
    rgba: &mut [u8],
) {
    let mut nx_buf = vec![0.0_f32; RAIN_W * RAIN_H];
    let mut ny_buf = vec![0.0_f32; RAIN_W * RAIN_H];
    let mut h_buf = vec![0.0_f32; RAIN_W * RAIN_H];

    for b in beads {
        splat_ellipse(
            &mut nx_buf,
            &mut ny_buf,
            &mut h_buf,
            b.u,
            b.v,
            (b.radius * 1.15).max(0.0020),
            (b.radius * 1.15).max(0.0020),
            0.0,
            1.0,
            0.55,
        );
    }

    for d in drops {
        splat_drop_and_tail(&mut nx_buf, &mut ny_buf, &mut h_buf, d);
    }

    for y in 0..RAIN_H {
        for x in 0..RAIN_W {
            let idx = y * RAIN_W + x;
            let nx = nx_buf.get(idx).copied().unwrap_or(0.0);
            let ny = ny_buf.get(idx).copied().unwrap_or(0.0);
            let h = h_buf.get(idx).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let pool = pooling.get(idx).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let out_base = idx * 4;
            if let Some(px) = rgba.get_mut(out_base..out_base + 4) {
                let b0 = ((nx.clamp(-1.0, 1.0) * 0.5 + 0.5) * 255.0).round() as u8;
                let b1 = ((ny.clamp(-1.0, 1.0) * 0.5 + 0.5) * 255.0).round() as u8;
                let b2 = (h * 255.0).round() as u8;
                let b3 = (pool * 255.0).round() as u8;
                px.copy_from_slice(&[b0, b1, b2, b3]);
            }
        }
    }
}

fn splat_drop_and_tail(nx_buf: &mut [f32], ny_buf: &mut [f32], h_buf: &mut [f32], d: &DynamicDrop) {
    let speed = (d.vu * d.vu + d.vv * d.vv).sqrt();
    let (dir_x, dir_y) = if speed > 0.01 {
        (d.vu / speed, d.vv / speed)
    } else {
        (0.0, 1.0)
    };
    let is_moving = speed > 0.06;
    let r_minor = if is_moving {
        (d.radius / (1.0 + speed * 0.48)).max(0.0020)
    } else {
        d.radius.max(0.0028)
    };
    let r_major = if is_moving {
        d.radius * (1.0 + (speed * 4.2).min(8.5))
    } else {
        d.radius.max(0.0028)
    };
    if is_moving {
        for step in 1_u32..=3 {
            let kf = step as f32;
            let ofs = kf * r_major * 0.65;
            let tail_u = (d.u - dir_x * ofs).clamp(0.01, 0.99);
            let tail_v = (d.v - dir_y * ofs).clamp(0.01, 0.99);
            let tail_r_min = (r_minor * (0.68 - 0.14 * kf)).max(0.0014);
            let tail_r_maj = tail_r_min * 1.9;
            splat_ellipse(
                nx_buf,
                ny_buf,
                h_buf,
                tail_u,
                tail_v,
                tail_r_min,
                tail_r_maj,
                dir_x,
                dir_y,
                0.45 - 0.11 * kf,
            );
        }
    }
    splat_ellipse(
        nx_buf,
        ny_buf,
        h_buf,
        d.u,
        d.v,
        r_minor,
        r_major,
        dir_x,
        dir_y,
        0.85 + 0.15 * d.mass,
    );
}

#[allow(clippy::too_many_arguments)]
fn splat_ellipse(
    nx_buf: &mut [f32],
    ny_buf: &mut [f32],
    h_buf: &mut [f32],
    cu: f32,
    cv: f32,
    r_minor: f32,
    r_major: f32,
    dir_x: f32,
    dir_y: f32,
    strength: f32,
) {
    let max_r = r_major * (RAIN_W as f32 / RAIN_H as f32).max(1.2);
    let x0 = (((cu - max_r) * RAIN_W as f32).floor() as i32).clamp(0, RAIN_W as i32 - 1) as usize;
    let x1 = (((cu + max_r) * RAIN_W as f32).ceil() as i32).clamp(0, RAIN_W as i32 - 1) as usize;
    let y0 = (((cv - max_r) * RAIN_H as f32).floor() as i32).clamp(0, RAIN_H as i32 - 1) as usize;
    let y1 = (((cv + max_r) * RAIN_H as f32).ceil() as i32).clamp(0, RAIN_H as i32 - 1) as usize;
    let perp_x = -dir_y;
    let perp_y = dir_x;
    let aspect = RAIN_W as f32 / RAIN_H as f32;

    for y in y0..=y1 {
        let py = (y as f32 + 0.5) / RAIN_H as f32;
        for x in x0..=x1 {
            let px = (x as f32 + 0.5) / RAIN_W as f32;
            let dx = (px - cu) * aspect;
            let dy = py - cv;
            let ax_major = dx * dir_x + dy * dir_y;
            let ax_minor = dx * perp_x + dy * perp_y;
            let u_norm = ax_minor / (r_minor * aspect).max(0.004);
            let v_norm = ax_major / r_major.max(0.004);
            let r2 = u_norm * u_norm + v_norm * v_norm;
            if r2 >= 1.0 {
                continue;
            }
            let r = r2.sqrt();
            // Steep meniscus contact dome: slope peaks sharply near outer contact rim (r -> 1).
            let dome = (1.0 - r2).sqrt();
            let h = dome * strength;
            let slope = r * (1.25 + 0.85 * r2) / dome.max(0.18);
            let s_minor = u_norm * slope;
            let s_major = v_norm * slope;
            let gx = s_minor * perp_x + s_major * dir_x;
            let gy = s_minor * perp_y + s_major * dir_y;

            let idx = y * RAIN_W + x;
            if let (Some(hx), Some(nxx), Some(nyy)) =
                (h_buf.get_mut(idx), nx_buf.get_mut(idx), ny_buf.get_mut(idx))
                && h > *hx
            {
                *hx = h;
                *nxx = gx.clamp(-1.0, 1.0);
                *nyy = gy.clamp(-1.0, 1.0);
            }
        }
    }
}
