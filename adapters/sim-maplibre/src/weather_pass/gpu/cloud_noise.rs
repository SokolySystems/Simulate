//! Seamless tileable 3D Perlin-Worley, Worley FBM, and curl-warp volume textures
//! for Nubis / Frostbite multi-scattered volumetric clouds and convective storms.

use maplibre::render::upload_queue::UploadQueue;

/// Edge length of the primary 3D base-shape noise volume (`64 × 64 × 64` `Rgba8Unorm`).
pub(super) const CLOUD_SHAPE_DIM: u32 = 64;
/// Edge length of the 3D high-frequency detail erosion volume (`32 × 32 × 32` `Rgba8Unorm`).
pub(super) const CLOUD_DETAIL_DIM: u32 = 32;

/// Pair of GPU 3D volume textures and sampler bound at `@group(2)` in `WEATHER_WORLD_PASS`.
pub(crate) struct CloudNoiseGpu {
    shape_tex: wgpu::Texture,
    detail_tex: wgpu::Texture,
    pub(crate) bind_group: wgpu::BindGroup,
}

impl Drop for CloudNoiseGpu {
    fn drop(&mut self) {
        self.shape_tex.destroy();
        self.detail_tex.destroy();
    }
}

/// Allocates and uploads seamless 3D Perlin-Worley shape and Worley/curl detail textures.
pub(crate) fn create_cloud_noise_gpu(
    device: &wgpu::Device,
    queue: &UploadQueue,
    layout: &wgpu::BindGroupLayout,
) -> CloudNoiseGpu {
    let shape_bytes = generate_shape_volume(CLOUD_SHAPE_DIM);
    let detail_bytes = generate_detail_volume(CLOUD_DETAIL_DIM);

    let shape_tex = upload_3d_rgba8(
        device,
        queue,
        "weather cloud shape 3d",
        CLOUD_SHAPE_DIM,
        &shape_bytes,
    );
    let detail_tex = upload_3d_rgba8(
        device,
        queue,
        "weather cloud detail 3d",
        CLOUD_DETAIL_DIM,
        &detail_bytes,
    );
    let shape_view = shape_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let detail_view = detail_tex.create_view(&wgpu::TextureViewDescriptor::default());
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("weather cloud 3d repeat sampler"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        address_mode_w: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("weather cloud 3d noise bind group"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&shape_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&detail_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
        ],
    });
    CloudNoiseGpu {
        shape_tex,
        detail_tex,
        bind_group,
    }
}

/// Generates `dim³ × 4` seamless Perlin-Worley + 3-octave Worley FBM volume bytes (`[0, 255]`).
pub(crate) fn generate_shape_volume(dim: u32) -> Vec<u8> {
    let total = (dim as usize) * (dim as usize) * (dim as usize) * 4;
    let mut out = vec![0_u8; total];
    let inv = 1.0 / dim as f32;
    for z in 0..dim {
        for y in 0..dim {
            for x in 0..dim {
                let p = [
                    (x as f32 + 0.5) * inv,
                    (y as f32 + 0.5) * inv,
                    (z as f32 + 0.5) * inv,
                ];
                let perlin = periodic_fbm(p, 4);
                let w1 = 1.0 - periodic_worley(p, 4, 17);
                let w2 = 1.0 - periodic_worley(p, 8, 53);
                let w3 = 1.0 - periodic_worley(p, 14, 97);
                let pw = remap_clamped(perlin, 1.0 - w1, 1.0, 0.0, 1.0);
                let idx = (((z * dim + y) * dim + x) as usize) * 4;
                if let Some(px) = out.get_mut(idx..idx + 4) {
                    px.copy_from_slice(&[to_u8(pw), to_u8(w1), to_u8(w2), to_u8(w3)]);
                }
            }
        }
    }
    out
}

/// Generates `dim³ × 4` seamless high-frequency Worley erosion + curl-warp bytes (`[0, 255]`).
pub(crate) fn generate_detail_volume(dim: u32) -> Vec<u8> {
    let total = (dim as usize) * (dim as usize) * (dim as usize) * 4;
    let mut out = vec![0_u8; total];
    let inv = 1.0 / dim as f32;
    for z in 0..dim {
        for y in 0..dim {
            for x in 0..dim {
                let p = [
                    (x as f32 + 0.5) * inv,
                    (y as f32 + 0.5) * inv,
                    (z as f32 + 0.5) * inv,
                ];
                let d1 = 1.0 - periodic_worley(p, 4, 131);
                let d2 = 1.0 - periodic_worley(p, 8, 193);
                let d3 = 1.0 - periodic_worley(p, 12, 241);
                let curl = periodic_fbm([p[0] + 0.37, p[1] + 0.19, p[2] + 0.71], 6);
                let idx = (((z * dim + y) * dim + x) as usize) * 4;
                if let Some(px) = out.get_mut(idx..idx + 4) {
                    px.copy_from_slice(&[to_u8(d1), to_u8(d2), to_u8(d3), to_u8(curl)]);
                }
            }
        }
    }
    out
}

fn upload_3d_rgba8(
    device: &wgpu::Device,
    queue: &UploadQueue,
    label: &str,
    dim: u32,
    bytes: &[u8],
) -> wgpu::Texture {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: dim,
            height: dim,
            depth_or_array_layers: dim,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D3,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        bytes,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(dim * 4),
            rows_per_image: Some(dim),
        },
        wgpu::Extent3d {
            width: dim,
            height: dim,
            depth_or_array_layers: dim,
        },
    );
    tex
}

fn periodic_worley(p: [f32; 3], freq: i32, seed: i32) -> f32 {
    let gx = p[0] * freq as f32;
    let gy = p[1] * freq as f32;
    let gz = p[2] * freq as f32;
    let ix = gx.floor() as i32;
    let iy = gy.floor() as i32;
    let iz = gz.floor() as i32;
    let mut best_d2 = 10.0_f32;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let cx = ix + dx;
                let cy = iy + dy;
                let cz = iz + dz;
                let wx = cx.rem_euclid(freq);
                let wy = cy.rem_euclid(freq);
                let wz = cz.rem_euclid(freq);
                let j = hash3_vec(wx, wy, wz, seed);
                let fx = cx as f32 + j[0] - gx;
                let fy = cy as f32 + j[1] - gy;
                let fz = cz as f32 + j[2] - gz;
                let d2 = fx * fx + fy * fy + fz * fz;
                best_d2 = best_d2.min(d2);
            }
        }
    }
    best_d2.sqrt().clamp(0.0, 1.0)
}

fn periodic_fbm(p: [f32; 3], base_freq: i32) -> f32 {
    let mut amp = 0.55_f32;
    let mut freq = base_freq;
    let mut sum = 0.0_f32;
    let mut norm = 0.0_f32;
    for oct in 0..3 {
        sum += amp * periodic_value(p, freq, oct * 41 + 11);
        norm += amp;
        amp *= 0.5;
        freq *= 2;
    }
    (sum / norm).clamp(0.0, 1.0)
}

fn periodic_value(p: [f32; 3], freq: i32, seed: i32) -> f32 {
    let gx = p[0] * freq as f32;
    let gy = p[1] * freq as f32;
    let gz = p[2] * freq as f32;
    let ix = gx.floor() as i32;
    let iy = gy.floor() as i32;
    let iz = gz.floor() as i32;
    let fx = smooth_quintic(gx - ix as f32);
    let fy = smooth_quintic(gy - iy as f32);
    let fz = smooth_quintic(gz - iz as f32);

    let val = |ox: i32, oy: i32, oz: i32| {
        hash3_scalar(
            (ix + ox).rem_euclid(freq),
            (iy + oy).rem_euclid(freq),
            (iz + oz).rem_euclid(freq),
            seed,
        )
    };
    let c00 = lerp(val(0, 0, 0), val(1, 0, 0), fx);
    let c10 = lerp(val(0, 1, 0), val(1, 1, 0), fx);
    let c01 = lerp(val(0, 0, 1), val(1, 0, 1), fx);
    let c11 = lerp(val(0, 1, 1), val(1, 1, 1), fx);
    lerp(lerp(c00, c10, fy), lerp(c01, c11, fy), fz)
}

fn hash3_vec(x: i32, y: i32, z: i32, seed: i32) -> [f32; 3] {
    [
        hash3_scalar(x, y, z, seed),
        hash3_scalar(x, y, z, seed + 17),
        hash3_scalar(x, y, z, seed + 53),
    ]
}

fn hash3_scalar(x: i32, y: i32, z: i32, seed: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ (z as u32).wrapping_mul(2_147_483_647)
        ^ (seed as u32).wrapping_mul(1_597_334_677);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    ((h >> 8) as f32) / 16_777_215.0
}

fn smooth_quintic(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn remap_clamped(v: f32, l0: f32, h0: f32, l1: f32, h1: f32) -> f32 {
    let den = (h0 - l0).max(1.0e-4);
    let t = ((v - l0) / den).clamp(0.0, 1.0);
    l1 + t * (h1 - l1)
}

fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}
