//! GPU pipelines for OSM water depth/stencil cutout and PBR ocean surface passes.

use super::super::triangulate::WaterVertex;

pub(in super::super) struct WaterPipelines {
    pub(in super::super) bridge_stencil: Option<wgpu::RenderPipeline>,
    pub(in super::super) cutout: Option<wgpu::RenderPipeline>,
    pub(in super::super) surface_cutout: Option<wgpu::RenderPipeline>,
    pub(in super::super) surface_esri: wgpu::RenderPipeline,
}

fn vertex_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: std::mem::size_of::<WaterVertex>() as wgpu::BufferAddress,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x3,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32,
                offset: 12,
                shader_location: 1,
            },
        ],
    }
}

pub(super) fn build_pipelines(
    device: &wgpu::Device,
    cutout_layout: &wgpu::PipelineLayout,
    surface_layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
) -> WaterPipelines {
    let has_stencil = depth_format.has_stencil_aspect();
    let bridge_stencil = has_stencil.then(|| {
        build_bridge_stencil_pipeline(device, cutout_layout, module, depth_format, samples)
    });
    let cutout = has_stencil
        .then(|| build_cutout_pipeline(device, cutout_layout, module, depth_format, samples));
    let surface_cutout = has_stencil.then(|| {
        build_surface_pipeline(
            device,
            surface_layout,
            module,
            format,
            depth_format,
            samples,
            None,
            true,
            wgpu::CompareFunction::Always,
            wgpu::DepthBiasState::default(),
            keep_equal_stencil(0x03),
            "osm water surface cutout",
        )
    });
    let surface_esri = build_surface_pipeline(
        device,
        surface_layout,
        module,
        format,
        depth_format,
        samples,
        Some(wgpu::BlendState::ALPHA_BLENDING),
        false,
        wgpu::CompareFunction::GreaterEqual,
        wgpu::DepthBiasState {
            constant: 4,
            slope_scale: 0.5,
            clamp: 0.0,
        },
        if has_stencil {
            keep_equal_stencil(0x02)
        } else {
            wgpu::StencilState::default()
        },
        "osm water surface esri",
    );
    WaterPipelines {
        bridge_stencil,
        cutout,
        surface_cutout,
        surface_esri,
    }
}

fn keep_equal_stencil(read_mask: u32) -> wgpu::StencilState {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Equal,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Keep,
    };
    wgpu::StencilState {
        front: face,
        back: face,
        read_mask,
        write_mask: 0x00,
    }
}

fn build_bridge_stencil_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    depth_format: wgpu::TextureFormat,
    samples: u32,
) -> wgpu::RenderPipeline {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Always,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Replace,
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("osm water bridge stencil"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_cutout"),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_layout())],
        },
        fragment: None,
        primitive: wgpu::PrimitiveState {
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState {
                front: face,
                back: face,
                read_mask: 0x00,
                write_mask: 0x02,
            },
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

fn build_cutout_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    depth_format: wgpu::TextureFormat,
    samples: u32,
) -> wgpu::RenderPipeline {
    let face = wgpu::StencilFaceState {
        compare: wgpu::CompareFunction::Equal,
        fail_op: wgpu::StencilOperation::Keep,
        depth_fail_op: wgpu::StencilOperation::Keep,
        pass_op: wgpu::StencilOperation::Replace,
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("osm water cutout"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_cutout"),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_layout())],
        },
        fragment: None,
        primitive: wgpu::PrimitiveState {
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState {
                front: face,
                back: face,
                read_mask: 0x02,
                write_mask: 0x01,
            },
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

#[allow(clippy::too_many_arguments)]
fn build_surface_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
    blend: Option<wgpu::BlendState>,
    depth_write_enabled: bool,
    depth_compare: wgpu::CompareFunction,
    bias: wgpu::DepthBiasState,
    stencil: wgpu::StencilState,
    label: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_water"),
            compilation_options: Default::default(),
            buffers: &[Some(vertex_layout())],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_water"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            front_face: wgpu::FrontFace::Ccw,
            cull_mode: Some(wgpu::Face::Back),
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(depth_write_enabled),
            depth_compare: Some(depth_compare),
            stencil,
            bias,
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        multiview_mask: None,
        cache: None,
    })
}

pub(super) fn build_water_samplers(
    device: &wgpu::Device,
) -> (wgpu::Sampler, wgpu::Sampler, wgpu::Sampler) {
    let repeat = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("water repeat linear"),
        address_mode_u: wgpu::AddressMode::Repeat,
        address_mode_v: wgpu::AddressMode::Repeat,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let clamp = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("water clamp linear"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..Default::default()
    });
    let depth = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("water depth nearest"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Nearest,
        min_filter: wgpu::FilterMode::Nearest,
        mipmap_filter: wgpu::MipmapFilterMode::Nearest,
        ..Default::default()
    });
    (repeat, clamp, depth)
}

pub(super) fn env_bind_group_layout(
    device: &wgpu::Device,
    atmo_uniform_bytes: u64,
) -> wgpu::BindGroupLayout {
    use std::num::NonZeroU64;
    let tex_2d = |binding, filterable| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let samp = |binding, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(ty),
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("osm water env"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(atmo_uniform_bytes),
                },
                count: None,
            },
            tex_2d(1, true),
            tex_2d(2, true),
            tex_2d(3, true),
            tex_2d(4, true),
            tex_2d(5, false),
            tex_2d(6, true),
            tex_2d(7, true),
            samp(8, wgpu::SamplerBindingType::Filtering),
            samp(9, wgpu::SamplerBindingType::Filtering),
            samp(10, wgpu::SamplerBindingType::NonFiltering),
        ],
    })
}

#[allow(clippy::too_many_arguments)]
pub(in super::super) fn create_env_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    atmo_uniform_buf: &wgpu::Buffer,
    atmo_uniform_bytes: u64,
    cascades: &[wgpu::TextureView; 3],
    scene_pre_water: &wgpu::TextureView,
    terrain_depth: &wgpu::TextureView,
    skyview_lut: &wgpu::TextureView,
    weather_2d: &wgpu::TextureView,
    repeat_sampler: &wgpu::Sampler,
    clamp_sampler: &wgpu::Sampler,
    depth_sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    use std::num::NonZeroU64;
    let [c0, c1, c2] = cascades;
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("osm water env bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: atmo_uniform_buf,
                    offset: 0,
                    size: NonZeroU64::new(atmo_uniform_bytes),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(c0),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(c1),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(c2),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(scene_pre_water),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(terrain_depth),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(skyview_lut),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::TextureView(weather_2d),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: wgpu::BindingResource::Sampler(repeat_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: wgpu::BindingResource::Sampler(clamp_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 10,
                resource: wgpu::BindingResource::Sampler(depth_sampler),
            },
        ],
    })
}
