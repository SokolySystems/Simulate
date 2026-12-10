//! Deterministic tileable 3D Perlin-Worley / Worley noise and 2D cloud weather/curl
//! texture generation, uploaded once at GPU initialization for zero-stall cloud rendering.

use wgpu::util::DeviceExt;

pub(super) const BASE_NOISE_SIZE: u32 = 64;
pub(super) const DETAIL_NOISE_SIZE: u32 = 32;
pub(super) const WEATHER_TEX_SIZE: u32 = 256;

/// Static shared cloud noise & weather textures bound by sky, terrain, water, and cloud passes.
pub(crate) struct CloudNoiseTextures {
    pub(crate) base_3d: wgpu::Texture,
    pub(crate) base_3d_view: wgpu::TextureView,
    pub(crate) detail_3d: wgpu::Texture,
    pub(crate) detail_3d_view: wgpu::TextureView,
    pub(crate) weather_2d: wgpu::Texture,
    pub(crate) weather_2d_view: wgpu::TextureView,
}

impl Drop for CloudNoiseTextures {
    fn drop(&mut self) {
        self.base_3d.destroy();
        self.detail_3d.destroy();
        self.weather_2d.destroy();
    }
}

impl CloudNoiseTextures {
    /// Generates and uploads the 3D base/detail cloud noise volumes and 2D weather map.
    pub(crate) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let base_bytes = generate_base_3d_rgba8(BASE_NOISE_SIZE);
        let detail_bytes = generate_detail_3d_rgba8(DETAIL_NOISE_SIZE);
        let weather_bytes = generate_weather_2d_rgba8(WEATHER_TEX_SIZE);

        let base_3d =
            create_3d_texture(device, queue, "cloud base 3d", BASE_NOISE_SIZE, &base_bytes);
        let detail_3d = create_3d_texture(
            device,
            queue,
            "cloud detail 3d",
            DETAIL_NOISE_SIZE,
            &detail_bytes,
        );
        let weather_2d = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("cloud weather 2d"),
                size: wgpu::Extent3d {
                    width: WEATHER_TEX_SIZE,
                    height: WEATHER_TEX_SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &weather_bytes,
        );
        let base_3d_view = base_3d.create_view(&wgpu::TextureViewDescriptor::default());
        let detail_3d_view = detail_3d.create_view(&wgpu::TextureViewDescriptor::default());
        let weather_2d_view = weather_2d.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            base_3d,
            base_3d_view,
            detail_3d,
            detail_3d_view,
            weather_2d,
            weather_2d_view,
        }
    }

    /// Uploads a custom `256x256` RGBA8 regional weather/NEXRAD texture to `weather_2d`.
    pub(crate) fn upload_weather_2d(&self, queue: &wgpu::Queue, rgba8: &[u8]) {
        let expected = (WEATHER_TEX_SIZE * WEATHER_TEX_SIZE * 4) as usize;
        if rgba8.len() != expected {
            return;
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.weather_2d,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            rgba8,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(WEATHER_TEX_SIZE * 4),
                rows_per_image: Some(WEATHER_TEX_SIZE),
            },
            wgpu::Extent3d {
                width: WEATHER_TEX_SIZE,
                height: WEATHER_TEX_SIZE,
                depth_or_array_layers: 1,
            },
        );
    }

    /// Restores the default procedural 2D cloud & precipitation texture into `weather_2d`.
    pub(crate) fn reset_default_weather_2d(&self, queue: &wgpu::Queue) {
        let default_bytes = generate_weather_2d_rgba8(WEATHER_TEX_SIZE);
        self.upload_weather_2d(queue, &default_bytes);
    }
}

fn create_3d_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    size: u32,
    bytes: &[u8],
) -> wgpu::Texture {
    device.create_texture_with_data(
        queue,
        &wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size,
                height: size,
                depth_or_array_layers: size,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        },
        wgpu::util::TextureDataOrder::LayerMajor,
        bytes,
    )
}

#[inline]
fn hash3(x: i32, y: i32, z: i32, period: i32, seed: u32) -> (f32, f32, f32) {
    let px = x.rem_euclid(period) as u32;
    let py = y.rem_euclid(period) as u32;
    let pz = z.rem_euclid(period) as u32;
    let mut h = px
        .wrapping_mul(374_761_393)
        .wrapping_add(py.wrapping_mul(668_265_263))
        .wrapping_add(pz.wrapping_mul(2_147_483_647))
        ^ seed;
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

fn generate_base_3d_rgba8(size: u32) -> Vec<u8> {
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

fn generate_detail_3d_rgba8(size: u32) -> Vec<u8> {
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

fn generate_weather_2d_rgba8(size: u32) -> Vec<u8> {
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
