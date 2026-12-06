//! Per-slot cached depth/backdrop bindings and rain texture allocation for `weather_pass::gpu`.

use std::num::NonZeroU64;

use super::pipelines::{bind_backdrop_and_rain, bind_texture, create_rain_map_texture};
use super::{CachedBackdrop, CachedDepthBind, SlotWeatherGpu, WorldDepthMode};
use crate::weather_pass::{rain_sim::WindshieldRainSim, uniform::WEATHER_UNIFORM_BYTES};

pub(super) fn refresh_depth_bind(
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

pub(super) fn refresh_backdrop(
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

pub(super) fn create_slot_gpu(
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
