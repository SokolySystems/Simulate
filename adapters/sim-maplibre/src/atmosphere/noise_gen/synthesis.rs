//! Deterministic periodic fields shared by the asset builder and browser.

#[inline]
fn hash3(x: i32, y: i32, z: i32, period: i32, seed: u32) -> (f32, f32, f32) {
    let px = x.rem_euclid(period) as u32;
    let py = y.rem_euclid(period) as u32;
    let pz = z.rem_euclid(period) as u32;
    let mut h = px
        .wrapping_mul(374_761_393)
        .wrapping_add(py.wrapping_mul(668_265_263))
        .wrapping_add(pz.wrapping_mul(2_246_822_519))
        ^ seed;
    h = (h ^ (h >> 16)).wrapping_mul(0x7feb_352d);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    let a = ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0;
    h = h.wrapping_mul(2_246_822_519);
    let b = ((h ^ (h >> 15)) & 0xffff) as f32 / 65535.0;
    h = h.wrapping_mul(3_266_489_917);
    let c = ((h ^ (h >> 14)) & 0xffff) as f32 / 65535.0;
    (a, b, c)
}

fn tileable_worley_3d(u: f32, v: f32, w: f32, cells: i32, seed: u32) -> f32 {
    let (px, py, pz) = (u * cells as f32, v * cells as f32, w * cells as f32);
    let (bx, by, bz) = (px.floor() as i32, py.floor() as i32, pz.floor() as i32);
    let mut min_d2 = 9.0_f32;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (cx, cy, cz) = (bx + dx, by + dy, bz + dz);
                let (jx, jy, jz) = hash3(cx, cy, cz, cells, seed);
                let fx = cx as f32 + jx - px;
                let fy = cy as f32 + jy - py;
                let fz = cz as f32 + jz - pz;
                let d2 = fx * fx + fy * fy + fz * fz;
                if d2 < min_d2 {
                    min_d2 = d2;
                }
            }
        }
    }
    1.0 - min_d2.sqrt().clamp(0.0, 1.0)
}

fn tileable_value_3d(u: f32, v: f32, w: f32, cells: i32, seed: u32) -> f32 {
    let (px, py, pz) = (u * cells as f32, v * cells as f32, w * cells as f32);
    let (ix, iy, iz) = (px.floor() as i32, py.floor() as i32, pz.floor() as i32);
    let (fx, fy, fz) = (px - ix as f32, py - iy as f32, pz - iz as f32);
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let sz = fz * fz * (3.0 - 2.0 * fz);
    let mut acc = 0.0_f32;
    for dz in 0..=1 {
        let wz = if dz == 0 { 1.0 - sz } else { sz };
        for dy in 0..=1 {
            let wy = if dy == 0 { 1.0 - sy } else { sy };
            for dx in 0..=1 {
                let wx = if dx == 0 { 1.0 - sx } else { sx };
                let (val, _, _) = hash3(ix + dx, iy + dy, iz + dz, cells, seed);
                acc += val * wx * wy * wz;
            }
        }
    }
    acc
}

fn perlin_fbm_3d(u: f32, v: f32, w: f32, base_cells: i32) -> f32 {
    let mut sum = 0.0_f32;
    let mut amp = 0.5_f32;
    let mut freq = base_cells;
    for octave in 0..4_u32 {
        sum += amp * tileable_value_3d(u, v, w, freq, 101 + octave * 37);
        freq *= 2;
        amp *= 0.5;
    }
    sum / 0.9375
}

fn worley_fbm_3d(u: f32, v: f32, w: f32, base_cells: i32, seed: u32) -> f32 {
    let w0 = tileable_worley_3d(u, v, w, base_cells, seed);
    let w1 = tileable_worley_3d(u, v, w, base_cells * 2, seed + 19);
    let w2 = tileable_worley_3d(u, v, w, base_cells * 4, seed + 53);
    0.625 * w0 + 0.25 * w1 + 0.125 * w2
}

fn remap(val: f32, old_min: f32, old_max: f32, new_min: f32, new_max: f32) -> f32 {
    let t = ((val - old_min) / (old_max - old_min)).clamp(0.0, 1.0);
    new_min + t * (new_max - new_min)
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub(super) fn generate_base_3d_rgba8(size: u32) -> Vec<u8> {
    let inv = 1.0 / size as f32;
    let mut out = vec![0_u8; (size * size * size * 4) as usize];
    for z in 0..size {
        let w = (z as f32 + 0.5) * inv;
        for y in 0..size {
            let v = (y as f32 + 0.5) * inv;
            for x in 0..size {
                let u = (x as f32 + 0.5) * inv;
                let perlin = perlin_fbm_3d(u, v, w, 4);
                let w_low = worley_fbm_3d(u, v, w, 4, 701);
                let pw = remap(perlin, (1.0 - w_low) * 0.42, 1.0, 0.0, 1.0);
                let pw_contrasted = remap(pw, 0.08, 0.92, 0.0, 1.0);
                let g = tileable_worley_3d(u, v, w, 6, 911);
                let b = tileable_worley_3d(u, v, w, 12, 1231);
                let a = tileable_worley_3d(u, v, w, 20, 1559);
                let idx = ((z * size * size + y * size + x) * 4) as usize;
                if let Some(dst) = out.get_mut(idx..idx + 4) {
                    dst.copy_from_slice(&[to_u8(pw_contrasted), to_u8(g), to_u8(b), to_u8(a)]);
                }
            }
        }
    }
    out
}

pub(super) fn generate_detail_3d_rgba8(size: u32) -> Vec<u8> {
    let inv = 1.0 / size as f32;
    let mut out = vec![0_u8; (size * size * size * 4) as usize];
    for z in 0..size {
        let w = (z as f32 + 0.5) * inv;
        for y in 0..size {
            let v = (y as f32 + 0.5) * inv;
            for x in 0..size {
                let u = (x as f32 + 0.5) * inv;
                let r = worley_fbm_3d(u, v, w, 4, 2111);
                let g = worley_fbm_3d(u, v, w, 8, 2417);
                let b = worley_fbm_3d(u, v, w, 14, 2713);
                let a = tileable_value_3d(u, v, w, 8, 3001);
                let idx = ((z * size * size + y * size + x) * 4) as usize;
                if let Some(dst) = out.get_mut(idx..idx + 4) {
                    dst.copy_from_slice(&[to_u8(r), to_u8(g), to_u8(b), to_u8(a)]);
                }
            }
        }
    }
    out
}

fn tileable_fbm_2d(u: f32, v: f32, base_cells: i32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0_f32;
    let mut amp = 0.5_f32;
    let mut norm = 0.0_f32;
    let mut cells = base_cells;
    for o in 0..octaves {
        sum += amp * tileable_value_3d(u, v, 0.25, cells, seed + o * 41);
        norm += amp;
        amp *= 0.5;
        cells *= 2;
    }
    sum / norm.max(1e-4)
}

pub(super) fn generate_weather_2d_rgba8(size: u32) -> Vec<u8> {
    let inv = 1.0 / size as f32;
    let mut out = vec![0_u8; (size * size * 4) as usize];
    for y in 0..size {
        let v = (y as f32 + 0.5) * inv;
        for x in 0..size {
            let u = (x as f32 + 0.5) * inv;
            let macro_cov = tileable_fbm_2d(u, v, 8, 5, 4111);
            let worley = tileable_worley_3d(u, v, 0.35, 8, 4409);
            let raw_cov = 0.62 * macro_cov + 0.38 * worley;
            let coverage = remap(raw_cov, 0.32, 0.68, 0.0, 1.0);
            let height_var = tileable_fbm_2d(u + 0.31, v + 0.17, 6, 4, 4813);
            let u_warp = u + 0.14 * tileable_fbm_2d(u, v, 3, 3, 5113);
            let v_warp = v + 0.06 * tileable_fbm_2d(u + 0.5, v, 5, 3, 5309);
            let rain_macro = tileable_fbm_2d(u_warp, v_warp, 4, 4, 5623);
            let rain_shaft = remap(0.55 * rain_macro + 0.45 * raw_cov, 0.25, 0.72, 0.08, 1.0);
            let curl = tileable_fbm_2d(u, v, 10, 3, 5987);
            let idx = ((y * size + x) * 4) as usize;
            if let Some(dst) = out.get_mut(idx..idx + 4) {
                dst.copy_from_slice(&[
                    to_u8(coverage),
                    to_u8(height_var),
                    to_u8(rain_shaft),
                    to_u8(curl),
                ]);
            }
        }
    }
    out
}
