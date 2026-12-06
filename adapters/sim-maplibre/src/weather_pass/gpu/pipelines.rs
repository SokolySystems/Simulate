//! Pipeline, shader-module, bind-group-layout, and dummy-resource builders for `gpu.rs`.

use std::num::NonZeroU64;

use super::super::uniform::WEATHER_UNIFORM_BYTES;
use super::{
    COCKPIT_PRECIP_WGSL, COCKPIT_WINDSHIELD_WGSL, WORLD_CLOUDS_WGSL, WORLD_COMMON_WGSL,
    WORLD_FOG_LIGHTS_WGSL, WORLD_STORMS_WGSL, WorldDepthMode,
};

pub(crate) fn cockpit_shader_source(format: wgpu::TextureFormat, mode: WorldDepthMode) -> String {
    let (use_depth, decl, depth_fn) = depth_preamble(mode, 2);
    format!(
        "const TARGET_ENCODES: bool = {};\nconst USE_DEPTH_TEXTURE: bool = {use_depth};\n{decl}\n{depth_fn}\n\
         {WORLD_COMMON_WGSL}\n{COCKPIT_PRECIP_WGSL}\n{COCKPIT_WINDSHIELD_WGSL}",
        format.is_srgb()
    )
}

fn depth_preamble(mode: WorldDepthMode, group: u32) -> (bool, String, &'static str) {
    match mode {
        WorldDepthMode::None => (
            false,
            format!("@group({group}) @binding(0) var depth_tex: texture_depth_2d;"),
            "fn load_scene_depth(pix: vec2<i32>) -> f32 {\n    return 0.0;\n}",
        ),
        WorldDepthMode::SingleSample => (
            true,
            format!("@group({group}) @binding(0) var depth_tex: texture_depth_2d;"),
            "fn load_scene_depth(pix: vec2<i32>) -> f32 {\n    return textureLoad(depth_tex, pix, 0);\n}",
        ),
        WorldDepthMode::MultiSample => (
            true,
            format!("@group({group}) @binding(0) var depth_tex: texture_depth_multisampled_2d;"),
            "fn load_scene_depth(pix: vec2<i32>) -> f32 {\n    let samples = textureNumSamples(depth_tex);\n    var d = 0.0;\n    for (var s = 0u; s < samples; s++) {\n        d = max(d, textureLoad(depth_tex, pix, i32(s)));\n    }\n    return d;\n}",
        ),
    }
}

pub(crate) fn world_shader_source(format: wgpu::TextureFormat, mode: WorldDepthMode) -> String {
    let (use_depth, decl, depth_fn) = depth_preamble(mode, 1);
    format!(
        "const TARGET_ENCODES: bool = {};\nconst USE_DEPTH_TEXTURE: bool = {use_depth};\n{decl}\n{depth_fn}\n\
         {WORLD_COMMON_WGSL}\n{WORLD_CLOUDS_WGSL}\n{WORLD_STORMS_WGSL}\n{WORLD_FOG_LIGHTS_WGSL}",
        format.is_srgb()
    )
}

pub(super) fn create_common_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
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

pub(super) fn create_depth_layout(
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

pub(super) fn create_backdrop_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("weather backdrop layout"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        }],
    })
}

pub(super) fn create_pipe_layout(
    device: &wgpu::Device,
    label: &str,
    g0: &wgpu::BindGroupLayout,
    g1: &wgpu::BindGroupLayout,
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &[Some(g0), Some(g1)],
        immediate_size: 0,
    })
}

pub(super) fn create_cockpit_pipe_layout(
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

pub(super) fn compile_world_modules(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> (wgpu::ShaderModule, wgpu::ShaderModule, wgpu::ShaderModule) {
    (
        compile_wgsl(
            device,
            "weather world no-depth",
            &world_shader_source(format, WorldDepthMode::None),
        ),
        compile_wgsl(
            device,
            "weather world single-depth",
            &world_shader_source(format, WorldDepthMode::SingleSample),
        ),
        compile_wgsl(
            device,
            "weather world msaa-depth",
            &world_shader_source(format, WorldDepthMode::MultiSample),
        ),
    )
}

pub(super) fn compile_cockpit_modules(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> (wgpu::ShaderModule, wgpu::ShaderModule, wgpu::ShaderModule) {
    (
        compile_wgsl(
            device,
            "weather cockpit no-depth",
            &cockpit_shader_source(format, WorldDepthMode::None),
        ),
        compile_wgsl(
            device,
            "weather cockpit single-depth",
            &cockpit_shader_source(format, WorldDepthMode::SingleSample),
        ),
        compile_wgsl(
            device,
            "weather cockpit msaa-depth",
            &cockpit_shader_source(format, WorldDepthMode::MultiSample),
        ),
    )
}

pub(super) fn compile_wgsl(device: &wgpu::Device, label: &str, src: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(src.into()),
    })
}

pub(super) fn bind_texture(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(view),
        }],
    })
}

pub(super) fn create_dummy_binds(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    depth_layout: &wgpu::BindGroupLayout,
    backdrop_layout: &wgpu::BindGroupLayout,
) -> (
    wgpu::Texture,
    wgpu::BindGroup,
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
    let dummy_backdrop_bind = bind_texture(
        device,
        "dummy backdrop",
        backdrop_layout,
        &dummy_backdrop_view,
    );
    (
        dummy_depth,
        dummy_depth_bind,
        dummy_backdrop,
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

pub(super) fn create_dummy_backdrop(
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

pub(super) fn build_pipe(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    (vs_entry, fs_entry): (&str, &str),
    format: wgpu::TextureFormat,
    depth_format: Option<wgpu::TextureFormat>,
    samples: u32,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs_entry),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(vs_entry),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs_entry),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: depth_format.map(|df| wgpu::DepthStencilState {
            format: df,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
}

pub(super) fn build_world_triplets(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    common_layout: &wgpu::BindGroupLayout,
    depth_single_layout: &wgpu::BindGroupLayout,
    depth_msaa_layout: &wgpu::BindGroupLayout,
) -> ([wgpu::RenderPipeline; 3], [wgpu::RenderPipeline; 3]) {
    let single_pl = create_pipe_layout(device, "world_single", common_layout, depth_single_layout);
    let msaa_pl = create_pipe_layout(device, "world_msaa", common_layout, depth_msaa_layout);
    let (w0, w1, w2) = compile_world_modules(device, format);
    let mods = [&w0, &w1, &w2];
    (
        build_pipe_triplet(
            device,
            &single_pl,
            &msaa_pl,
            &mods,
            ("vs_world", "fs_world"),
            format,
        ),
        build_pipe_triplet(
            device,
            &single_pl,
            &msaa_pl,
            &mods,
            ("vs_lights", "fs_lights"),
            format,
        ),
    )
}

pub(super) fn build_cockpit_triplets(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    common_layout: &wgpu::BindGroupLayout,
    backdrop_layout: &wgpu::BindGroupLayout,
    depth_single_layout: &wgpu::BindGroupLayout,
    depth_msaa_layout: &wgpu::BindGroupLayout,
) -> ([wgpu::RenderPipeline; 3], [wgpu::RenderPipeline; 3]) {
    let single_pl = create_cockpit_pipe_layout(
        device,
        "cockpit_single",
        common_layout,
        backdrop_layout,
        depth_single_layout,
    );
    let msaa_pl = create_cockpit_pipe_layout(
        device,
        "cockpit_msaa",
        common_layout,
        backdrop_layout,
        depth_msaa_layout,
    );
    let (c0, c1, c2) = compile_cockpit_modules(device, format);
    let mods = [&c0, &c1, &c2];
    (
        build_pipe_triplet(
            device,
            &single_pl,
            &msaa_pl,
            &mods,
            ("vs_precip", "fs_precip"),
            format,
        ),
        build_pipe_triplet(
            device,
            &single_pl,
            &msaa_pl,
            &mods,
            ("vs_windshield", "fs_windshield"),
            format,
        ),
    )
}

fn build_pipe_triplet(
    device: &wgpu::Device,
    single_pl: &wgpu::PipelineLayout,
    msaa_pl: &wgpu::PipelineLayout,
    mods: &[&wgpu::ShaderModule; 3],
    entry: (&str, &str),
    format: wgpu::TextureFormat,
) -> [wgpu::RenderPipeline; 3] {
    [
        build_pipe(device, single_pl, mods[0], entry, format, None, 1),
        build_pipe(device, single_pl, mods[1], entry, format, None, 1),
        build_pipe(device, msaa_pl, mods[2], entry, format, None, 1),
    ]
}
