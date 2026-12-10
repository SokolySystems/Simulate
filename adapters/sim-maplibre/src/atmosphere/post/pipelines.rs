//! Pipeline and bind-group-layout builders for unified HDR post-processing and bloom.

use std::num::NonZeroU64;

use super::super::{gpu::UNIFORM_BYTES, sky_pass::build_fullscreen_pipe};

const POST_COMBINE_SHADER: &str = include_str!("../post_combine.wgsl");
const BLOOM_SHADER: &str = include_str!("../bloom.wgsl");
const TONEMAP_SHADER: &str = include_str!("../tonemap.wgsl");

pub(crate) struct PostPassPipelines {
    pub(crate) combine_layout: wgpu::BindGroupLayout,
    pub(crate) combine_pipe: wgpu::RenderPipeline,
    pub(crate) bloom_layout: wgpu::BindGroupLayout,
    pub(crate) bloom_prefilter_pipe: wgpu::RenderPipeline,
    pub(crate) bloom_down_pipe: wgpu::RenderPipeline,
    pub(crate) bloom_up_pipe: wgpu::RenderPipeline,
    pub(crate) tonemap_layout: wgpu::BindGroupLayout,
    pub(crate) tonemap_pipe: wgpu::RenderPipeline,
    pub(crate) bloom_param_bufs: [wgpu::Buffer; 9],
}

impl Drop for PostPassPipelines {
    fn drop(&mut self) {
        for b in &self.bloom_param_bufs {
            b.destroy();
        }
    }
}

impl PostPassPipelines {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat, samples: u32) -> Self {
        let (combine_layout, combine_pipe) = build_combine(device, format);
        let (bloom_layout, bloom_prefilter_pipe, bloom_down_pipe, bloom_up_pipe) =
            build_bloom(device);
        let (tonemap_layout, tonemap_pipe) = build_tonemap(device, format, samples);
        let bloom_param_bufs = std::array::from_fn(|_| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("atmo bloom params"),
                size: 16,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        });
        Self {
            combine_layout,
            combine_pipe,
            bloom_layout,
            bloom_prefilter_pipe,
            bloom_down_pipe,
            bloom_up_pipe,
            tonemap_layout,
            tonemap_pipe,
            bloom_param_bufs,
        }
    }

    pub(crate) fn update_bloom_params(
        &self,
        queue: &wgpu::Queue,
        size_px: [u32; 2],
        bloom_sizes: &[[u32; 2]; 5],
    ) {
        let [w_px, h_px] = size_px;
        let [w, h] = [w_px.max(1) as f32, h_px.max(1) as f32];
        let mut vals: [[f32; 4]; 9] = [[0.0; 4]; 9];
        if let Some(first) = vals.first_mut() {
            *first = [1.0 / w, 1.0 / h, 1.45, 0.35];
        }
        for (i, &[bw, bh]) in bloom_sizes.iter().take(4).enumerate() {
            if let Some(dst) = vals.get_mut(i.wrapping_add(1)) {
                *dst = [1.0 / bw.max(1) as f32, 1.0 / bh.max(1) as f32, 0.0, 0.0];
            }
        }
        for (i, &[bw, bh]) in bloom_sizes.iter().skip(1).take(4).rev().enumerate() {
            if let Some(dst) = vals.get_mut(i.wrapping_add(5)) {
                *dst = [1.0 / bw.max(1) as f32, 1.0 / bh.max(1) as f32, 0.0, 0.0];
            }
        }
        for (buf, val) in self.bloom_param_bufs.iter().zip(vals.iter()) {
            queue.write_buffer(buf, 0, bytemuck::cast_slice(val));
        }
    }
}

fn build_combine(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
) -> (wgpu::BindGroupLayout, wgpu::RenderPipeline) {
    let layout = combine_bind_group_layout(device);
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("atmo post combine"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let src = format!(
        "const TARGET_ENCODES: bool = {};\n{POST_COMBINE_SHADER}",
        format.is_srgb()
    );
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("atmo post combine"),
        source: wgpu::ShaderSource::Wgsl(src.into()),
    });
    let pipe = build_fullscreen_pipe(
        device,
        "atmo post combine",
        &pl,
        &module,
        wgpu::TextureFormat::Rgba16Float,
        1,
    );
    (layout, pipe)
}

fn build_bloom(
    device: &wgpu::Device,
) -> (
    wgpu::BindGroupLayout,
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
) {
    let layout = bloom_bind_group_layout(device);
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("atmo bloom"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("atmo bloom"),
        source: wgpu::ShaderSource::Wgsl(BLOOM_SHADER.into()),
    });
    (
        layout,
        build_bloom_pipe(device, &pl, &module, "fs_prefilter", false),
        build_bloom_pipe(device, &pl, &module, "fs_downsample", false),
        build_bloom_pipe(device, &pl, &module, "fs_upsample", true),
    )
}

fn build_tonemap(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    samples: u32,
) -> (wgpu::BindGroupLayout, wgpu::RenderPipeline) {
    let layout = tonemap_bind_group_layout(device);
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("atmo tonemap"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let src = format!(
        "const TARGET_ENCODES: bool = {};\n{TONEMAP_SHADER}",
        format.is_srgb()
    );
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("atmo tonemap"),
        source: wgpu::ShaderSource::Wgsl(src.into()),
    });
    let pipe = build_fullscreen_pipe(device, "atmo tonemap", &pl, &module, format, samples);
    (layout, pipe)
}

fn build_bloom_pipe(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    fs_entry: &str,
    additive: bool,
) -> wgpu::RenderPipeline {
    let blend = additive.then_some(wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent::OVER,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs_entry),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn combine_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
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
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("atmo combine"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(UNIFORM_BYTES as u64),
                },
                count: None,
            },
            tex_2d(1, true),
            tex_2d(2, true),
            tex_2d(3, false),
            tex_2d(4, false),
            tex_2d(5, true),
            wgpu::BindGroupLayoutEntry {
                binding: 6,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 7,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                count: None,
            },
            tex_2d(8, true),
        ],
    })
}

fn bloom_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("atmo bloom"),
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
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(16),
                },
                count: None,
            },
        ],
    })
}

fn tonemap_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let tex_2d = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("atmo tonemap"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(UNIFORM_BYTES as u64),
                },
                count: None,
            },
            tex_2d(1),
            tex_2d(2),
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}
