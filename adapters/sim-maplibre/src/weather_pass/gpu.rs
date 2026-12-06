//! GPU pipelines, cached per-slot depth/backdrop views, and uniform buffers for
//! `WEATHER_WORLD_PASS` and `WEATHER_COCKPIT_PASS`.

use std::{collections::BTreeMap, num::NonZeroU64};

use maplibre::{
    context::MapContext,
    headless::ViewSlotId,
    render::{
        Renderer, eventually::Eventually::Initialized, eye_covering::CurrentViewSlot,
        upload_queue::UploadQueue,
    },
};

use super::{
    SlotWeatherDraws, WeatherSlotFrame,
    rain_sim::{RAIN_H, RAIN_W, WindshieldRainSim},
    uniform::WEATHER_UNIFORM_BYTES,
};
use cloud_noise::{CloudNoiseGpu, create_cloud_noise_gpu};
use pipelines::{
    bind_backdrop_and_rain, bind_texture, build_cockpit_triplets, build_world_triplets,
    create_backdrop_layout, create_cloud_noise_layout, create_common_layout, create_depth_layout,
    create_dummy_binds, create_rain_map_texture,
};

mod cloud_noise;
mod pipelines;

#[cfg(test)]
pub(crate) use cloud_noise::{generate_detail_volume, generate_shape_volume};
#[cfg(test)]
pub(crate) use pipelines::{cockpit_shader_source, world_shader_source};

const WORLD_COMMON_WGSL: &str = include_str!("world_common.wgsl");
const WORLD_CLOUDS_WGSL: &str = include_str!("world_clouds.wgsl");
const WORLD_STORMS_WGSL: &str = include_str!("world_storms.wgsl");
const WORLD_FOG_LIGHTS_WGSL: &str = include_str!("world_fog_lights.wgsl");
const COCKPIT_PRECIP_WGSL: &str = include_str!("cockpit_precip.wgsl");
const COCKPIT_WINDSHIELD_WGSL: &str = include_str!("cockpit_windshield.wgsl");

const PRECIP_STREAK_COUNT: u32 = 560;
const RUNWAY_LIGHT_INSTANCES: u32 = 136;

/// Depth-binding mode supported by a world shader module & pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorldDepthMode {
    None,
    SingleSample,
    MultiSample,
}

pub(super) struct CachedDepthBind {
    pub(super) mode: WorldDepthMode,
    pub(super) size: [u32; 2],
    pub(super) samples: u32,
    texture_id: usize,
    pub(super) bind_group: wgpu::BindGroup,
}

pub(super) struct CachedBackdrop {
    size: [u32; 2],
    format: wgpu::TextureFormat,
    pub(super) texture: wgpu::Texture,
    pub(super) bind_group: wgpu::BindGroup,
}

impl Drop for CachedBackdrop {
    fn drop(&mut self) {
        self.texture.destroy();
    }
}

pub(super) struct SlotWeatherGpu {
    pub(super) active: bool,
    pub(super) draw_runway_lights: bool,
    pub(super) precip_instances: u32,
    pub(super) draw_windshield: bool,
    pub(super) uniform_buf: wgpu::Buffer,
    pub(super) common_bind_group: wgpu::BindGroup,
    pub(super) rain_sim: WindshieldRainSim,
    pub(super) rain_map_tex: wgpu::Texture,
    pub(super) rain_map_view: wgpu::TextureView,
    pub(super) depth_bind: Option<CachedDepthBind>,
    pub(super) backdrop: Option<CachedBackdrop>,
}

impl Drop for SlotWeatherGpu {
    fn drop(&mut self) {
        self.uniform_buf.destroy();
        self.rain_map_tex.destroy();
    }
}

pub(super) struct WeatherPassGpu {
    pub(super) world_no_depth: wgpu::RenderPipeline,
    pub(super) world_single_depth: wgpu::RenderPipeline,
    pub(super) world_msaa_depth: wgpu::RenderPipeline,
    pub(super) lights_no_depth: wgpu::RenderPipeline,
    pub(super) lights_single_depth: wgpu::RenderPipeline,
    pub(super) lights_msaa_depth: wgpu::RenderPipeline,
    pub(super) precip_no_depth: wgpu::RenderPipeline,
    pub(super) precip_single_depth: wgpu::RenderPipeline,
    pub(super) precip_msaa_depth: wgpu::RenderPipeline,
    pub(super) windshield_no_depth: wgpu::RenderPipeline,
    pub(super) windshield_single_depth: wgpu::RenderPipeline,
    pub(super) windshield_msaa_depth: wgpu::RenderPipeline,
    common_layout: wgpu::BindGroupLayout,
    depth_single_layout: wgpu::BindGroupLayout,
    depth_msaa_layout: wgpu::BindGroupLayout,
    backdrop_layout: wgpu::BindGroupLayout,
    backdrop_sampler: wgpu::Sampler,
    dummy_depth: wgpu::Texture,
    pub(super) dummy_depth_bind: wgpu::BindGroup,
    pub(super) dummy_backdrop_bind: wgpu::BindGroup,
    dummy_backdrop: wgpu::Texture,
    dummy_rain: wgpu::Texture,
    pub(super) cloud_noise: CloudNoiseGpu,
    pub(super) runway_light_instances: u32,
    pub(super) slots: BTreeMap<ViewSlotId, SlotWeatherGpu>,
}

impl Drop for WeatherPassGpu {
    fn drop(&mut self) {
        self.dummy_depth.destroy();
        self.dummy_backdrop.destroy();
        self.dummy_rain.destroy();
    }
}

#[derive(Default)]
pub(super) struct WeatherPassState {
    pub(super) gpu: Option<WeatherPassGpu>,
}

pub(super) fn prepare(ctx: &mut MapContext, draws: &SlotWeatherDraws) {
    let Some(slot) = ctx
        .world
        .resources
        .get::<CurrentViewSlot>()
        .and_then(|c| c.0)
    else {
        return;
    };
    let Ok(frames) = draws.try_borrow() else {
        return;
    };
    let frame = frames.get(&slot);
    let is_clear = frame.is_none_or(|f| f.weather.is_clear());
    let Some(state) = ctx.world.resources.get_mut::<WeatherPassState>() else {
        return;
    };
    if is_clear && state.gpu.is_none() {
        return;
    }
    let Renderer {
        device,
        queue,
        resources,
        settings,
        ..
    } = &ctx.renderer;
    let color_format = resources.surface.surface_format();
    let gpu = state.gpu.get_or_insert_with(|| {
        WeatherPassGpu::new(device, queue, color_format, settings.depth_texture_format)
    });
    if let Some(frame) = frame.filter(|_| !is_clear) {
        let depth_tex = match &resources.depth_texture {
            Initialized(t) => Some(t.texture()),
            _ => None,
        };
        let target_tex = match &resources.render_target {
            Initialized(v) => Some(v.texture()),
            _ => None,
        };
        gpu.upload_slot(device, queue, slot, frame, depth_tex, target_tex);
    } else if let Some(slot_gpu) = gpu.slots.get_mut(&slot) {
        slot_gpu.active = false;
    }
}

impl WeatherPassGpu {
    fn new(
        device: &wgpu::Device,
        queue: &UploadQueue,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        let common_layout = create_common_layout(device);
        let depth_single_layout = create_depth_layout(device, false);
        let depth_msaa_layout = create_depth_layout(device, true);
        let backdrop_layout = create_backdrop_layout(device);
        let cloud_noise_layout = create_cloud_noise_layout(device);
        let cloud_noise = create_cloud_noise_gpu(device, queue, &cloud_noise_layout);
        let backdrop_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("weather backdrop sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let (
            [world_no_depth, world_single_depth, world_msaa_depth],
            [lights_no_depth, lights_single_depth, lights_msaa_depth],
        ) = build_world_triplets(
            device,
            format,
            &common_layout,
            &depth_single_layout,
            &depth_msaa_layout,
            &cloud_noise_layout,
        );
        let (
            [precip_no_depth, precip_single_depth, precip_msaa_depth],
            [
                windshield_no_depth,
                windshield_single_depth,
                windshield_msaa_depth,
            ],
        ) = build_cockpit_triplets(
            device,
            format,
            &common_layout,
            &backdrop_layout,
            &depth_single_layout,
            &depth_msaa_layout,
        );
        let (dummy_depth, dummy_depth_bind, dummy_backdrop, dummy_rain, dummy_backdrop_bind) =
            create_dummy_binds(
                device,
                format,
                depth_format,
                &depth_single_layout,
                &backdrop_layout,
            );
        Self {
            world_no_depth,
            world_single_depth,
            world_msaa_depth,
            lights_no_depth,
            lights_single_depth,
            lights_msaa_depth,
            precip_no_depth,
            precip_single_depth,
            precip_msaa_depth,
            windshield_no_depth,
            windshield_single_depth,
            windshield_msaa_depth,
            common_layout,
            depth_single_layout,
            depth_msaa_layout,
            backdrop_layout,
            backdrop_sampler,
            dummy_depth,
            dummy_depth_bind,
            dummy_backdrop_bind,
            dummy_backdrop,
            dummy_rain,
            cloud_noise,
            runway_light_instances: RUNWAY_LIGHT_INSTANCES,
            slots: BTreeMap::new(),
        }
    }

    fn upload_slot(
        &mut self,
        device: &wgpu::Device,
        queue: &UploadQueue,
        slot: ViewSlotId,
        frame: &WeatherSlotFrame,
        depth_tex: Option<&wgpu::Texture>,
        target_tex: Option<&wgpu::Texture>,
    ) {
        let slot_gpu = self.slots.entry(slot).or_insert_with(|| {
            create_slot_gpu(device, &self.common_layout, &self.backdrop_sampler)
        });

        slot_gpu.active = !frame.weather.is_clear();
        slot_gpu.draw_runway_lights = frame.weather.runway_lights.active;
        slot_gpu.precip_instances =
            if frame.weather.precip_kind > 0 && frame.weather.precip_rate_mm_h > 0.05 {
                PRECIP_STREAK_COUNT
            } else {
                0
            };
        let ws = &frame.weather.windshield;
        let has_glass_fx = ws.wetness > 0.01
            || frame.weather.windshield_wetness > 0.01
            || ws.rime_frost > 0.01
            || frame.weather.windshield_frost > 0.01
            || ws.glaze_ice > 0.01
            || (ws.equipment.has_clear_view_screen && ws.clear_view_screen)
            || (ws.equipment.has_wiper
                && (ws.wiper_wake_strength > 0.02 || ws.wiper_sweep_norm > 0.01));
        slot_gpu.draw_windshield = frame.weather.is_cockpit_view && has_glass_fx;
        queue.write_buffer(&slot_gpu.uniform_buf, 0, &frame.uniform);
        if slot_gpu.draw_windshield {
            slot_gpu
                .rain_sim
                .step_and_rasterize(&frame.weather.windshield, frame.weather.sim_time_s);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &slot_gpu.rain_map_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                slot_gpu.rain_sim.rgba_bytes(),
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some((RAIN_W * 4) as u32),
                    rows_per_image: Some(RAIN_H as u32),
                },
                wgpu::Extent3d {
                    width: RAIN_W as u32,
                    height: RAIN_H as u32,
                    depth_or_array_layers: 1,
                },
            );
        }

        if let Some(dtex) = depth_tex {
            refresh_depth_bind(
                device,
                slot_gpu,
                dtex,
                &self.depth_single_layout,
                &self.depth_msaa_layout,
            );
        }
        if slot_gpu.draw_windshield
            && let Some(ttex) = target_tex
            && ttex.usage().contains(wgpu::TextureUsages::COPY_SRC)
        {
            refresh_backdrop(device, slot_gpu, ttex, &self.backdrop_layout);
        }
    }
}

fn refresh_depth_bind(
    device: &wgpu::Device,
    slot_gpu: &mut SlotWeatherGpu,
    dtex: &wgpu::Texture,
    single_layout: &wgpu::BindGroupLayout,
    msaa_layout: &wgpu::BindGroupLayout,
) {
    if !dtex.usage().contains(wgpu::TextureUsages::TEXTURE_BINDING) {
        slot_gpu.depth_bind = None;
        return;
    }
    let ext = dtex.size();
    let samples = dtex.sample_count();
    let ptr = (dtex as *const wgpu::Texture) as usize;
    let unchanged = slot_gpu.depth_bind.as_ref().is_some_and(|c| {
        c.size == [ext.width, ext.height] && c.samples == samples && c.texture_id == ptr
    });
    if unchanged {
        return;
    }
    let mode = if samples > 1 {
        WorldDepthMode::MultiSample
    } else {
        WorldDepthMode::SingleSample
    };
    let layout = if samples > 1 {
        msaa_layout
    } else {
        single_layout
    };
    let view = dtex.create_view(&wgpu::TextureViewDescriptor {
        aspect: wgpu::TextureAspect::DepthOnly,
        ..Default::default()
    });
    let bind_group = bind_texture(device, "weather depth bind", layout, &view);
    slot_gpu.depth_bind = Some(CachedDepthBind {
        mode,
        size: [ext.width, ext.height],
        samples,
        texture_id: ptr,
        bind_group,
    });
}

fn refresh_backdrop(
    device: &wgpu::Device,
    slot_gpu: &mut SlotWeatherGpu,
    ttex: &wgpu::Texture,
    layout: &wgpu::BindGroupLayout,
) {
    let ext = ttex.size();
    let format = ttex.format();
    let unchanged = slot_gpu
        .backdrop
        .as_ref()
        .is_some_and(|b| b.size == [ext.width, ext.height] && b.format == format);
    if unchanged {
        return;
    }
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("weather cockpit backdrop"),
        size: wgpu::Extent3d {
            width: ext.width.max(1),
            height: ext.height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let bind_group = bind_backdrop_and_rain(
        device,
        "weather backdrop bind",
        layout,
        &view,
        &slot_gpu.rain_map_view,
    );
    slot_gpu.backdrop = Some(CachedBackdrop {
        size: [ext.width, ext.height],
        format,
        texture,
        bind_group,
    });
}

fn create_slot_gpu(
    device: &wgpu::Device,
    common_layout: &wgpu::BindGroupLayout,
    backdrop_sampler: &wgpu::Sampler,
) -> SlotWeatherGpu {
    let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("weather slot uniform"),
        size: WEATHER_UNIFORM_BYTES as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let common_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("weather common bind group"),
        layout: common_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &uniform_buf,
                    offset: 0,
                    size: NonZeroU64::new(WEATHER_UNIFORM_BYTES as u64),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(backdrop_sampler),
            },
        ],
    });
    let (rain_map_tex, rain_map_view) = create_rain_map_texture(device, "weather rain map 2d");
    SlotWeatherGpu {
        active: false,
        draw_runway_lights: false,
        precip_instances: 0,
        draw_windshield: false,
        uniform_buf,
        common_bind_group,
        rain_sim: WindshieldRainSim::new(),
        rain_map_tex,
        rain_map_view,
        depth_bind: None,
        backdrop: None,
    }
}
