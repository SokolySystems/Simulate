//! Bind-group layout, pipeline layout, and dummy-resource builders for `gpu/pipelines.rs`.

use std::num::NonZeroU64;

use super::super::super::rain_sim::{RAIN_H, RAIN_W};
use super::super::super::uniform::WEATHER_UNIFORM_BYTES;
use super::{bind_backdrop_and_rain, bind_texture};

pub(crate) fn create_common_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("weather common layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(WEATHER_UNIFORM_BYTES as u64),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

pub(crate) fn create_depth_layout(
    device: &wgpu::Device,
    multisampled: bool,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("weather depth layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Depth,
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled,
            },
            count: None,
        }],
    })
}

pub(crate) fn create_backdrop_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("weather backdrop and rain layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

pub(crate) fn create_cloud_noise_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("weather cloud 3d noise layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D3,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D3,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

pub(crate) fn create_pipe_layout(
    device: &wgpu::Device,
    label: &str,
    g0: &wgpu::BindGroupLayout,
    g1: &wgpu::BindGroupLayout,
    g2: &wgpu::BindGroupLayout,
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(g0), Some(g1), Some(g2)],
        immediate_size: 0,
    })
}

pub(crate) fn create_cockpit_pipe_layout(
    device: &wgpu::Device,
    label: &str,
    g0: &wgpu::BindGroupLayout,
    g1: &wgpu::BindGroupLayout,
    g2: &wgpu::BindGroupLayout,
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(g0), Some(g1), Some(g2)],
        immediate_size: 0,
    })
}

pub(crate) fn create_cockpit_mesh_pipe_layout(
    device: &wgpu::Device,
    label: &str,
    g0: &wgpu::BindGroupLayout,
    g1: &wgpu::BindGroupLayout,
    g2: &wgpu::BindGroupLayout,
    g3: &wgpu::BindGroupLayout,
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(g0), Some(g1), Some(g2), Some(g3)],
        immediate_size: 0,
    })
}

pub(crate) fn create_rain_map_texture(
    device: &wgpu::Device,
    label: &str,
) -> (wgpu::Texture, wgpu::TextureView) {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: RAIN_W as u32,
            height: RAIN_H as u32,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    (tex, view)
}

pub(crate) fn create_dummy_binds(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    depth_layout: &wgpu::BindGroupLayout,
    backdrop_layout: &wgpu::BindGroupLayout,
) -> (
    wgpu::Texture,
    wgpu::BindGroup,
    wgpu::Texture,
    wgpu::Texture,
    wgpu::BindGroup,
) {
    let dummy_depth = create_dummy_depth(device, depth_format);
    let dummy_depth_view = dummy_depth.create_view(&wgpu::TextureViewDescriptor {
        aspect: wgpu::TextureAspect::DepthOnly,
        ..Default::default()
    });
    let dummy_depth_bind = bind_texture(device, "dummy depth", depth_layout, &dummy_depth_view);
    let dummy_backdrop = create_dummy_backdrop(device, format);
    let dummy_backdrop_view = dummy_backdrop.create_view(&Default::default());
    let dummy_rain = create_dummy_backdrop(device, wgpu::TextureFormat::Rgba8Unorm);
    let dummy_rain_view = dummy_rain.create_view(&Default::default());
    let dummy_backdrop_bind = bind_backdrop_and_rain(
        device,
        "dummy backdrop",
        backdrop_layout,
        &dummy_backdrop_view,
        &dummy_rain_view,
    );
    (
        dummy_depth,
        dummy_depth_bind,
        dummy_backdrop,
        dummy_rain,
        dummy_backdrop_bind,
    )
}

fn create_dummy_depth(device: &wgpu::Device, depth_format: wgpu::TextureFormat) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("weather dummy depth"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: depth_format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

pub(crate) fn create_dummy_backdrop(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("weather dummy backdrop"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}
