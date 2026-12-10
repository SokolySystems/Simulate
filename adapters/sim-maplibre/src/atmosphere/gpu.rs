//! Shared GPU resources, per-slot HDR/depth/cloud/bloom attachments, and prepare stage
//! for the Hillaire atmosphere, volumetric clouds, and unified post-processing passes.

use std::collections::BTreeMap;

use bytemuck::{Pod, Zeroable};
use maplibre::{
    context::MapContext,
    headless::ViewSlotId,
    render::{Renderer, eye_covering::CurrentViewSlot},
};

use super::{
    AtmosphereQuality, AtmosphereWeatherParams, RegionalWeatherMap, SharedAtmosphereSlots,
    SharedRegionalWeather, SlotAtmosphereFrame, luts::AtmosphereLuts,
    noise_gen::CloudNoiseTextures, weather_origin_and_domain,
};
use crate::clip_from_anchor_enu;

pub(crate) const UNIFORM_BYTES: usize = 320;
const BLOOM_LEVELS: usize = 5;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct AtmosphereUniformGpu {
    pub(crate) curr_clip_from_enu: [[f32; 4]; 4],
    pub(crate) inv_clip_from_anchor_enu: [[f32; 4]; 4],
    pub(crate) prev_clip_from_curr_enu: [[f32; 4]; 4],
    pub(crate) sun_dir_and_vis: [f32; 4],
    pub(crate) moon_dir_and_vis: [f32; 4],
    pub(crate) observer_and_time: [f32; 4],
    pub(crate) cloud_params: [f32; 4],
    pub(crate) weather_params: [f32; 4],
    pub(crate) wind_and_post: [f32; 4],
    pub(crate) viewport_and_flags: [f32; 4],
    pub(crate) cam_vel_and_quality: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<AtmosphereUniformGpu>() == UNIFORM_BYTES);

/// Per-slot intermediate attachments recreated on viewport resize.
pub(crate) struct SlotAtmosphereTargets {
    pub(crate) size_px: [u32; 2],
    pub(crate) uniform_buffer: wgpu::Buffer,
    pub(crate) terrain_depth: wgpu::Texture,
    pub(crate) terrain_depth_view: wgpu::TextureView,
    pub(crate) scene_depth: wgpu::Texture,
    pub(crate) scene_depth_view: wgpu::TextureView,
    pub(crate) scene_pre_water: wgpu::Texture,
    pub(crate) scene_pre_water_view: wgpu::TextureView,
    pub(crate) clouds_raw: wgpu::Texture,
    pub(crate) clouds_raw_view: wgpu::TextureView,
    pub(crate) clouds_history: [wgpu::Texture; 2],
    pub(crate) clouds_history_views: [wgpu::TextureView; 2],
    pub(crate) history_write_idx: usize,
    pub(crate) history_valid: bool,
    pub(crate) had_clouds_prev: bool,
    pub(crate) hdr_scene: wgpu::Texture,
    pub(crate) hdr_scene_view: wgpu::TextureView,
    pub(crate) bloom_mips: [wgpu::Texture; BLOOM_LEVELS],
    pub(crate) bloom_views: [wgpu::TextureView; BLOOM_LEVELS],
    pub(crate) bloom_sizes: [[u32; 2]; BLOOM_LEVELS],
    pub(crate) active: bool,
    pub(crate) weather: AtmosphereWeatherParams,
    pub(crate) planet_radius_m: f32,
}

impl Drop for SlotAtmosphereTargets {
    fn drop(&mut self) {
        self.uniform_buffer.destroy();
        self.terrain_depth.destroy();
        self.scene_depth.destroy();
        self.scene_pre_water.destroy();
        self.clouds_raw.destroy();
        for tex in &self.clouds_history {
            tex.destroy();
        }
        self.hdr_scene.destroy();
        for tex in &self.bloom_mips {
            tex.destroy();
        }
    }
}

impl SlotAtmosphereTargets {
    fn new(device: &wgpu::Device, size_px: [u32; 2]) -> Self {
        let [w, h] = [size_px[0].max(1), size_px[1].max(1)];
        let half_px = [(w / 2).max(1), (h / 2).max(1)];
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("atmosphere slot uniform"),
            size: UNIFORM_BYTES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let (terrain_depth, terrain_depth_view) = make_tex_view(
            device,
            "atmo terrain depth",
            [w, h],
            wgpu::TextureFormat::R32Float,
        );
        let (scene_depth, scene_depth_view) = make_tex_view(
            device,
            "atmo scene depth",
            [w, h],
            wgpu::TextureFormat::R32Float,
        );
        let (scene_pre_water, scene_pre_water_view) = make_tex_view(
            device,
            "atmo pre water",
            [w, h],
            wgpu::TextureFormat::Rgba16Float,
        );
        let (clouds_raw, clouds_raw_view) = make_tex_view(
            device,
            "atmo clouds raw",
            half_px,
            wgpu::TextureFormat::Rgba16Float,
        );
        let (hist_0, hist_0_view) = make_tex_view(
            device,
            "atmo clouds hist 0",
            half_px,
            wgpu::TextureFormat::Rgba16Float,
        );
        let (hist_1, hist_1_view) = make_tex_view(
            device,
            "atmo clouds hist 1",
            half_px,
            wgpu::TextureFormat::Rgba16Float,
        );
        let (hdr_scene, hdr_scene_view) = make_tex_view(
            device,
            "atmo hdr scene",
            [w, h],
            wgpu::TextureFormat::Rgba16Float,
        );
        let (bloom_sizes, bloom_mips, bloom_views) = make_bloom_chain(device, half_px);

        Self {
            size_px: [w, h],
            uniform_buffer,
            terrain_depth,
            terrain_depth_view,
            scene_depth,
            scene_depth_view,
            scene_pre_water,
            scene_pre_water_view,
            clouds_raw,
            clouds_raw_view,
            clouds_history: [hist_0, hist_1],
            clouds_history_views: [hist_0_view, hist_1_view],
            history_write_idx: 0,
            history_valid: false,
            had_clouds_prev: false,
            hdr_scene,
            hdr_scene_view,
            bloom_mips,
            bloom_views,
            bloom_sizes,
            active: false,
            weather: AtmosphereWeatherParams::default(),
            planet_radius_m: 6_371_000.0,
        }
    }
}

fn make_tex_view(
    device: &wgpu::Device,
    label: &str,
    size: [u32; 2],
    format: wgpu::TextureFormat,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = make_2d_tex(device, label, size, format);
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

fn make_bloom_chain(
    device: &wgpu::Device,
    half_px: [u32; 2],
) -> (
    [[u32; 2]; BLOOM_LEVELS],
    [wgpu::Texture; BLOOM_LEVELS],
    [wgpu::TextureView; BLOOM_LEVELS],
) {
    let [mut bw, mut bh] = half_px;
    let mut sizes = [[1_u32; 2]; BLOOM_LEVELS];
    for dst in &mut sizes {
        *dst = [bw, bh];
        bw = (bw / 2).max(1);
        bh = (bh / 2).max(1);
    }
    let mips = sizes.map(|sz| {
        make_2d_tex(
            device,
            "atmo bloom mip",
            sz,
            wgpu::TextureFormat::Rgba16Float,
        )
    });
    let [m0, m1, m2, m3, m4] = &mips;
    let views = [
        m0.create_view(&wgpu::TextureViewDescriptor::default()),
        m1.create_view(&wgpu::TextureViewDescriptor::default()),
        m2.create_view(&wgpu::TextureViewDescriptor::default()),
        m3.create_view(&wgpu::TextureViewDescriptor::default()),
        m4.create_view(&wgpu::TextureViewDescriptor::default()),
    ];
    (sizes, mips, views)
}

/// Shared GPU state stored in `World` resources for atmosphere, water, and post nodes.
pub(crate) struct AtmosphereGpu {
    pub(crate) luts: AtmosphereLuts,
    pub(crate) noise: CloudNoiseTextures,
    pub(crate) clamp_sampler: wgpu::Sampler,
    pub(crate) repeat_sampler: wgpu::Sampler,
    pub(crate) skyview_sampler: wgpu::Sampler,
    pub(crate) depth_sampler: wgpu::Sampler,
    pub(crate) uploaded_weather_gen: Option<u64>,
    pub(crate) slots: BTreeMap<ViewSlotId, SlotAtmosphereTargets>,
}

/// World resource wrapper for [`AtmosphereGpu`].
#[derive(Default)]
pub(crate) struct AtmosphereState {
    pub(crate) gpu: Option<AtmosphereGpu>,
}

impl AtmosphereGpu {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let luts = AtmosphereLuts::new(device, UNIFORM_BYTES as u64);
        let noise = CloudNoiseTextures::new(device, queue);
        let clamp_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atmo clamp linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let repeat_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atmo repeat linear"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let skyview_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atmo skyview sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let depth_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atmo depth nearest"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        Self {
            luts,
            noise,
            clamp_sampler,
            repeat_sampler,
            skyview_sampler,
            depth_sampler,
            uploaded_weather_gen: None,
            slots: BTreeMap::new(),
        }
    }
}

/// Prepare-stage system allocating per-slot atmosphere textures and uploading uniforms.
pub(crate) fn prepare(
    ctx: &mut MapContext,
    slots: &SharedAtmosphereSlots,
    regional_weather: &SharedRegionalWeather,
) {
    let Some(slot) = ctx
        .world
        .resources
        .get::<CurrentViewSlot>()
        .and_then(|current| current.0)
    else {
        return;
    };
    let Renderer {
        device,
        queue,
        resources,
        settings,
        ..
    } = &ctx.renderer;
    let samples = if resources.surface.is_multisampling_supported(settings.msaa) {
        settings.msaa
    } else {
        maplibre::render::settings::Msaa { samples: 1 }
    };
    let format = resources.surface.surface_format();
    super::sky_pass::ensure_pipelines(&mut ctx.world, device, format, samples);
    super::clouds::ensure_pipelines(&mut ctx.world, device);
    super::post::ensure_pipelines(&mut ctx.world, device, format, samples);
    let Some(state) = ctx.world.resources.get_mut::<AtmosphereState>() else {
        return;
    };
    let gpu = state
        .gpu
        .get_or_insert_with(|| AtmosphereGpu::new(device, queue.inner()));

    let regional_ref = regional_weather.try_borrow().ok();
    let regional_opt = regional_ref.as_deref().and_then(Option::as_ref);
    sync_regional_weather(gpu, queue.inner(), regional_opt);

    let Ok(slot_frames) = slots.try_borrow() else {
        return;
    };
    let Some(frame) = slot_frames.get(&slot).copied() else {
        if let Some(target) = gpu.slots.get_mut(&slot) {
            target.active = false;
            target.had_clouds_prev = false;
            target.history_valid = false;
        }
        return;
    };
    let [fw, fh] = frame.size_px;
    let size = [fw.max(1), fh.max(1)];
    let needs_rebuild = gpu.slots.get(&slot).is_none_or(|t| t.size_px != size);
    if needs_rebuild {
        gpu.slots
            .insert(slot, SlotAtmosphereTargets::new(device, size));
    }
    let Some(bloom_sizes) = gpu.slots.get_mut(&slot).map(|target| {
        let sanitized = frame.weather.sanitized();
        let has_clouds = sanitized.cloud_cover > 0.01 || sanitized.cirrus_cover > 0.01;
        if !needs_rebuild && target.had_clouds_prev && has_clouds {
            target.history_write_idx = target.history_write_idx.wrapping_add(1) % 2;
            target.history_valid = true;
        } else {
            target.history_valid = false;
        }
        target.had_clouds_prev = has_clouds;
        target.active = true;
        target.weather = sanitized;
        target.planet_radius_m = frame.stamp.render_body.radius_meters as f32;
        let uniform = pack_uniform(&frame, size, regional_opt);
        queue.write_buffer(&target.uniform_buffer, 0, bytemuck::bytes_of(&uniform));
        target.bloom_sizes
    }) else {
        return;
    };
    super::post::update_bloom_params(&ctx.world, queue.inner(), size, &bloom_sizes);
}

fn sync_regional_weather(
    gpu: &mut AtmosphereGpu,
    queue: &wgpu::Queue,
    regional_opt: Option<&RegionalWeatherMap>,
) {
    match regional_opt {
        Some(map) if gpu.uploaded_weather_gen != Some(map.generation) => {
            gpu.noise.upload_weather_2d(queue, &map.rgba8_256);
            gpu.uploaded_weather_gen = Some(map.generation);
        }
        None if gpu.uploaded_weather_gen.is_some() => {
            gpu.noise.reset_default_weather_2d(queue);
            gpu.uploaded_weather_gen = None;
        }
        _ => {}
    }
}

fn pack_uniform(
    frame: &SlotAtmosphereFrame,
    [w, h]: [u32; 2],
    regional: Option<&RegionalWeatherMap>,
) -> AtmosphereUniformGpu {
    let clip_from_enu = clip_from_anchor_enu(&frame.stamp);
    let inv_clip = clip_from_enu.inverse();
    let weather = frame.weather.sanitized();
    let sun = frame.sun_enu.normalize_or(glam::DVec3::Z);
    let moon = frame
        .moon_enu
        .unwrap_or(glam::DVec3::NEG_Z)
        .normalize_or(glam::DVec3::NEG_Z);
    let moon_vis = frame.moon_enu.map_or(0.0, |m| {
        let el = ((m.z as f32 + 0.02) / 0.20).clamp(0.0, 1.0);
        let smooth = el * el * (3.0 - 2.0 * el);
        smooth * (1.0 - 0.65 * frame.daylight)
    });

    let r_earth = frame.stamp.render_body.radius_meters;
    let (origin_x, origin_y, domain_m) = weather_origin_and_domain(
        regional,
        frame.stamp.anchor.lat_deg,
        frame.stamp.anchor.lon_deg,
        r_earth,
    );
    let qual = if weather.quality == AtmosphereQuality::High {
        1.0
    } else {
        0.0
    };

    AtmosphereUniformGpu {
        curr_clip_from_enu: clip_from_enu.as_mat4().to_cols_array_2d(),
        inv_clip_from_anchor_enu: inv_clip.as_mat4().to_cols_array_2d(),
        prev_clip_from_curr_enu: frame.prev_clip_from_curr_enu.as_mat4().to_cols_array_2d(),
        sun_dir_and_vis: [
            sun.x as f32,
            sun.y as f32,
            sun.z as f32,
            frame.sun_visible_fraction.clamp(0.0, 1.0),
        ],
        moon_dir_and_vis: [moon.x as f32, moon.y as f32, moon.z as f32, moon_vis],
        observer_and_time: [
            frame.stamp.anchor.altitude_msl_m as f32,
            r_earth as f32,
            frame.elapsed_s,
            frame.daylight,
        ],
        cloud_params: [
            weather.cloud_cover,
            weather.cloud_base_m,
            weather.cloud_top_m,
            f32::from(weather.cloud_type),
        ],
        weather_params: [
            weather.cirrus_cover,
            weather.haze_density,
            weather.fog_extinction_per_m,
            weather.precipitation,
        ],
        wind_and_post: [
            weather.wind_speed_m_s,
            weather.wind_from_deg.to_radians(),
            weather.lightning_intensity,
            weather.exposure_ev,
        ],
        viewport_and_flags: [
            w as f32,
            h as f32,
            if weather.precip_is_snow { 1.0 } else { 0.0 },
            if frame.atmosphere_enabled { 1.0 } else { 0.0 },
        ],
        cam_vel_and_quality: [origin_x, origin_y, domain_m, qual],
    }
}

fn make_2d_tex(
    device: &wgpu::Device,
    label: &str,
    [w, h]: [u32; 2],
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w.max(1),
            height: h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}
