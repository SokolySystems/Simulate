//! Pipeline and bind-group-layout builders for `ATMOSPHERE_SKY_PASS` and depth resolve.

use std::num::NonZeroU64;

use super::super::gpu::UNIFORM_BYTES;

const DEPTH_RESOLVE_MS_SHADER: &str = include_str!("../depth_resolve_ms.wgsl");
const DEPTH_RESOLVE_1X_SHADER: &str = include_str!("../depth_resolve_1x.wgsl");
const SKY_TERRAIN_SHADER: &str = include_str!("../sky_terrain.wgsl");
const BLIT_SRGB_SHADER: &str = include_str!("../blit_srgb.wgsl");

/// Compiled GPU pipelines for `ATMOSPHERE_SKY_PASS` and shared depth resolve.
pub(crate) struct SkyPassPipelines {
    pub(crate) depth_resolve_ms_layout: wgpu::BindGroupLayout,
    pub(crate) depth_resolve_ms_pipe: wgpu::RenderPipeline,
    pub(crate) depth_resolve_1x_layout: wgpu::BindGroupLayout,
    pub(crate) depth_resolve_1x_pipe: wgpu::RenderPipeline,
    pub(crate) sky_layout: wgpu::BindGroupLayout,
    pub(crate) sky_pipe: wgpu::RenderPipeline,
    pub(crate) blit_layout: wgpu::BindGroupLayout,
    pub(crate) blit_pipe: wgpu::RenderPipeline,
}

impl SkyPassPipelines {
    pub(crate) fn new(device: &wgpu::Device, format: wgpu::TextureFormat, samples: u32) -> Self {
        let (depth_resolve_ms_layout, depth_resolve_ms_pipe) =
            build_depth_resolve(device, true, DEPTH_RESOLVE_MS_SHADER);
        let (depth_resolve_1x_layout, depth_resolve_1x_pipe) =
            build_depth_resolve(device, false, DEPTH_RESOLVE_1X_SHADER);

        let sky_layout = sky_bind_group_layout(device);
        let sky_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("atmo sky terrain"),
            bind_group_layouts: &[Some(&sky_layout)],
            immediate_size: 0,
        });
        let sky_src = format!(
            "const TARGET_ENCODES: bool = {};\n{SKY_TERRAIN_SHADER}",
            format.is_srgb()
        );
        let sky_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("atmo sky terrain"),
            source: wgpu::ShaderSource::Wgsl(sky_src.into()),
        });
        let sky_pipe = build_fullscreen_pipe(
            device,
            "atmo sky terrain",
            &sky_pipe_layout,
            &sky_mod,
            wgpu::TextureFormat::Rgba16Float,
            1,
        );

        let blit_layout = blit_bind_group_layout(device);
        let blit_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("atmo blit srgb"),
            bind_group_layouts: &[Some(&blit_layout)],
            immediate_size: 0,
        });
        let blit_src = format!(
            "const TARGET_ENCODES: bool = {};\n{BLIT_SRGB_SHADER}",
            format.is_srgb()
        );
        let blit_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("atmo blit srgb"),
            source: wgpu::ShaderSource::Wgsl(blit_src.into()),
        });
        let blit_pipe = build_fullscreen_pipe(
            device,
            "atmo blit srgb",
            &blit_pipe_layout,
            &blit_mod,
            format,
            samples,
        );

        Self {
            depth_resolve_ms_layout,
            depth_resolve_ms_pipe,
            depth_resolve_1x_layout,
            depth_resolve_1x_pipe,
            sky_layout,
            sky_pipe,
            blit_layout,
            blit_pipe,
        }
    }

    pub(crate) fn resolve_depth(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        depth_texture: &wgpu::Texture,
        dst_view: &wgpu::TextureView,
    ) {
        let depth_only_view = depth_texture.create_view(&wgpu::TextureViewDescriptor {
            aspect: wgpu::TextureAspect::DepthOnly,
            ..Default::default()
        });
        let msaa = depth_texture.sample_count() > 1;
        let (layout, pipe) = if msaa {
            (&self.depth_resolve_ms_layout, &self.depth_resolve_ms_pipe)
        } else {
            (&self.depth_resolve_1x_layout, &self.depth_resolve_1x_pipe)
        };
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atmo depth resolve"),
            layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&depth_only_view),
            }],
        });
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("atmo_depth_resolve"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, &bg, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn build_depth_resolve(
    device: &wgpu::Device,
    multisampled: bool,
    wgsl: &str,
) -> (wgpu::BindGroupLayout, wgpu::RenderPipeline) {
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("atmo depth resolve"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled,
            },
            count: None,
        }],
    });
    let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("atmo depth resolve"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("atmo depth resolve"),
        source: wgpu::ShaderSource::Wgsl(wgsl.into()),
    });
    let pipe = build_fullscreen_pipe(
        device,
        "atmo depth resolve",
        &pipe_layout,
        &module,
        wgpu::TextureFormat::R32Float,
        1,
    );
    (layout, pipe)
}

fn sky_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let tex_f = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let tex_nf = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: false },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let samp_f = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("atmo sky terrain"),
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
            tex_f(1),
            tex_nf(2),
            tex_f(3),
            tex_f(4),
            tex_f(5),
            samp_f(6),
            samp_f(7),
            samp_f(8),
            wgpu::BindGroupLayoutEntry {
                binding: 9,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                count: None,
            },
        ],
    })
}

fn blit_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("atmo blit srgb"),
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
        ],
    })
}

pub(crate) fn build_fullscreen_pipe(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    samples: u32,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState {
            count: samples,
            mask: !0,
            alpha_to_coverage_enabled: false,
        },
        multiview_mask: None,
        cache: None,
    })
}
