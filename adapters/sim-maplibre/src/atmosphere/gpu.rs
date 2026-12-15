//! Shared GPU resources, per-slot HDR/depth/cloud/bloom attachments, and prepare stage
//! for the Hillaire atmosphere, volumetric clouds, and unified post-processing passes.

mod bindings;

use std::collections::BTreeMap;

use bytemuck::{Pod, Zeroable};
use maplibre::{
    context::MapContext,
    headless::ViewSlotId,
    render::{Renderer, eye_covering::CurrentViewSlot},
};

use super::field::{CloudFieldGpu, History};
use super::{
    AtmosphereQuality, AtmosphereWeatherParams, RegionalWeatherMap, SharedAtmosphereSlots,
    SharedRegionalWeather, SlotAtmosphereFrame, luts::AtmosphereLuts,
    noise_gen::CloudNoiseTextures, weather_origin_and_domain,
};
use crate::clip_from_anchor_enu;

pub(crate) const UNIFORM_BYTES: usize = 640;
const BLOOM_LEVELS: usize = 5;
/// Cloud depth in kilometres and short-lived emission, one half float each.
pub(super) const CLOUD_DEPTH_FLASH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;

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
    pub(super) field: CloudFieldGpu,
    pub(super) surface_grid: [f32; 4],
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
    cloud_depth_flash: wgpu::Texture,
    pub(super) cloud_depth_flash_view: wgpu::TextureView,
    pub(crate) clouds_history: [wgpu::Texture; 2],
    pub(crate) clouds_history_views: [wgpu::TextureView; 2],
    pub(crate) history_write_idx: usize,
    pub(crate) history_valid: bool,
    history: Option<History>,
    pub(crate) atmosphere_enabled: bool,
    pub(crate) hdr_scene: wgpu::Texture,
    pub(crate) hdr_scene_view: wgpu::TextureView,
    pub(crate) bloom_mips: [wgpu::Texture; BLOOM_LEVELS],
    pub(crate) bloom_views: [wgpu::TextureView; BLOOM_LEVELS],
    pub(crate) bindings: bindings::SlotBindings,
    pub(crate) active: bool,
    pub(crate) local_shadows: Option<super::sunlight::SunMap>,
    pub(crate) has_casters: bool,
    pub(crate) weather: AtmosphereWeatherParams,
    pub(super) sky_inputs: super::luts::SkyInputs,
}

impl Drop for SlotAtmosphereTargets {
    fn drop(&mut self) {
        self.uniform_buffer.destroy();
        self.terrain_depth.destroy();
        self.scene_depth.destroy();
        self.scene_pre_water.destroy();
        self.clouds_raw.destroy();
        self.cloud_depth_flash.destroy();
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
    fn deactivate(&mut self) {
        self.active = false;
        self.history = None;
        self.history_valid = false;
    }

    pub(super) fn has_clouds(&self) -> bool {
        self.history.is_some()
    }

    fn new(device: &wgpu::Device, size_px: [u32; 2], cloud_px: [u32; 2]) -> Self {
        let [w, h] = size_px;
        let half_px = [(w / 2).max(1), (h / 2).max(1)];
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("atmosphere slot uniform"),
            size: UNIFORM_BYTES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let depth = |label, size| make_tex_view(device, label, size, wgpu::TextureFormat::R32Float);
        let hdr =
            |label, size| make_tex_view(device, label, size, wgpu::TextureFormat::Rgba16Float);
        let (terrain_depth, terrain_depth_view) = depth("atmo terrain depth", size_px);
        let (scene_depth, scene_depth_view) = depth("atmo scene depth", size_px);
        let (scene_pre_water, scene_pre_water_view) = hdr("atmo pre water", size_px);
        let (clouds_raw, clouds_raw_view) = hdr("atmo clouds raw", cloud_px);
        // Two half floats keep the four-byte budget of a single R32 depth.
        let (cloud_depth_flash, cloud_depth_flash_view) = make_tex_view(
            device,
            "atmo cloud depth (km) and lightning",
            cloud_px,
            CLOUD_DEPTH_FLASH_FORMAT,
        );
        let (hist_0, hist_0_view) = hdr("atmo clouds hist 0", cloud_px);
        let (hist_1, hist_1_view) = hdr("atmo clouds hist 1", cloud_px);
        let (hdr_scene, hdr_scene_view) = hdr("atmo hdr scene", size_px);
        let (bloom_mips, bloom_views) = make_bloom_chain(device, half_px);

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
            cloud_depth_flash,
            cloud_depth_flash_view,
            clouds_history: [hist_0, hist_1],
            clouds_history_views: [hist_0_view, hist_1_view],
            history_write_idx: 0,
            history_valid: false,
            history: None,
            atmosphere_enabled: false,
            hdr_scene,
            hdr_scene_view,
            bloom_mips,
            bloom_views,
            bindings: Default::default(),
            active: false,
            local_shadows: None,
            has_casters: false,
            weather: AtmosphereWeatherParams::default(),
            sky_inputs: Default::default(),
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
    let views = mips
        .each_ref()
        .map(|tex| tex.create_view(&Default::default()));
    (mips, views)
}

/// Shared GPU state stored in `World` resources for atmosphere, water, and post nodes.
pub(crate) struct AtmosphereGpu {
    clear_sun: super::sunlight::SunMap,
    pub(crate) luts: AtmosphereLuts,
    pub(crate) noise: CloudNoiseTextures,
    pub(crate) clamp_sampler: wgpu::Sampler,
    pub(crate) repeat_sampler: wgpu::Sampler,
    pub(crate) skyview_sampler: wgpu::Sampler,
    pub(crate) depth_sampler: wgpu::Sampler,
    uploaded_weather: Option<RegionalWeatherMap>,
    pub(crate) slots: BTreeMap<ViewSlotId, SlotAtmosphereTargets>,
}

/// World resource wrapper for [`AtmosphereGpu`].
#[derive(Default)]
pub(crate) struct AtmosphereState {
    pub(crate) gpu: Option<AtmosphereGpu>,
}

impl AtmosphereGpu {
    pub(crate) fn sunlight<'a>(
        &'a self,
        target: &'a SlotAtmosphereTargets,
    ) -> &'a super::sunlight::SunMap {
        target
            .local_shadows
            .as_ref()
            .filter(|_| target.has_casters)
            .unwrap_or(&self.clear_sun)
    }

    fn sync_weather(&mut self, queue: &wgpu::Queue, regional: Option<&RegionalWeatherMap>) {
        if self
            .noise
            .sync_weather(queue, regional, &mut self.uploaded_weather)
        {
            for target in self.slots.values_mut() {
                target.history = None;
            }
        }
    }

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
            clear_sun: super::sunlight::SunMap::empty(device),
            luts,
            noise,
            clamp_sampler,
            repeat_sampler,
            skyview_sampler,
            depth_sampler,
            uploaded_weather: None,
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
    #[cfg(not(target_arch = "wasm32"))]
    let emission = crate::earth3d::emits(&ctx.world, slot);
    #[cfg(target_arch = "wasm32")]
    let emission = false;
    let Some(state) = ctx.world.resources.get_mut::<AtmosphereState>() else {
        return;
    };
    let gpu = state
        .gpu
        .get_or_insert_with(|| AtmosphereGpu::new(device, queue.inner()));

    let regional_ref = regional_weather.try_borrow().ok();
    let regional_opt = regional_ref.as_deref().and_then(Option::as_ref);
    gpu.sync_weather(queue.inner(), regional_opt);

    let Ok(slot_frames) = slots.try_borrow() else {
        return;
    };
    let Some(frame) = slot_frames.get(&slot).copied() else {
        if let Some(target) = gpu.slots.get_mut(&slot) {
            target.deactivate();
        }
        return;
    };
    let [fw, fh] = frame.size_px;
    let size = [fw.max(1), fh.max(1)];
    let cloud_px = super::field::cloud_resolution(size, frame.weather.quality);
    let needs_rebuild = gpu.slots.get(&slot).is_none_or(|t| {
        t.size_px != size || [t.clouds_raw.width(), t.clouds_raw.height()] != cloud_px
    });
    if needs_rebuild {
        gpu.slots
            .insert(slot, SlotAtmosphereTargets::new(device, size, cloud_px));
    }
    if let Some(target) = gpu.slots.get_mut(&slot) {
        let (field, valid) = CloudFieldGpu::prepare(&frame, &mut target.history, cloud_px);
        if valid {
            target.history_write_idx = target.history_write_idx.wrapping_add(1) % 2;
        }
        target.history_valid = valid;
        target.active = true;
        target.has_casters = false;
        target.atmosphere_enabled = frame.atmosphere_enabled;
        target.weather = frame.weather.sanitized();
        let uniform = pack_uniform(&frame, size, regional_opt, field, emission);
        target.sky_inputs = (&uniform).into();
        queue.write_buffer(&target.uniform_buffer, 0, bytemuck::bytes_of(&uniform));
    }
}

fn sky_mode(enabled: bool, emission: bool) -> f32 {
    match (enabled, emission) {
        (false, _) => 0.0,
        (true, false) => 1.0,
        (true, true) => 2.0,
    }
}

fn pack_uniform(
    frame: &SlotAtmosphereFrame,
    [w, h]: [u32; 2],
    regional: Option<&RegionalWeatherMap>,
    field: CloudFieldGpu,
    emission: bool,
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
    let qual = f32::from(weather.quality == AtmosphereQuality::High);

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
            if frame.flight.storm_count > 0 || frame.flight.hurricane.active {
                frame.flight.in_cloud_fraction
            } else {
                0.0
            },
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
            sky_mode(frame.atmosphere_enabled, emission),
        ],
        cam_vel_and_quality: [origin_x, origin_y, domain_m, qual],
        field,
        surface_grid: crate::landcover::atlas::projection(&frame.stamp),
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
