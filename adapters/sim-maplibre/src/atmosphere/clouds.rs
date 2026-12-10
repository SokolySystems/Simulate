//! Volumetric cloud raymarching and temporal reprojection draw-graph node.

use std::num::NonZeroU64;

use bytemuck::{Pod, Zeroable};
use maplibre::{
    render::{
        RenderResources,
        eventually::Eventually::Initialized,
        eye_covering::CurrentViewSlot,
        graph::{Node, RenderContext},
    },
    tcs::world::World,
};

use super::{
    VOLUMETRIC_CLOUDS_PASS,
    gpu::{AtmosphereGpu, AtmosphereState, SlotAtmosphereTargets, UNIFORM_BYTES},
    sky_pass::{SkyPassState, build_fullscreen_pipe},
};

const CLOUDS_RAYMARCH_SHADER: &str = include_str!("clouds_raymarch.wgsl");
const CLOUDS_TEMPORAL_SHADER: &str = include_str!("clouds_temporal.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct HistFlag {
    valid: [f32; 4],
}

pub(crate) struct CloudsPipelines {
    march_layout: wgpu::BindGroupLayout,
    march_pipe: wgpu::RenderPipeline,
    temporal_layout: wgpu::BindGroupLayout,
    temporal_pipe: wgpu::RenderPipeline,
    hist_valid_buf: wgpu::Buffer,
    hist_invalid_buf: wgpu::Buffer,
}

impl Drop for CloudsPipelines {
    fn drop(&mut self) {
        self.hist_valid_buf.destroy();
        self.hist_invalid_buf.destroy();
    }
}

#[derive(Default)]
pub(crate) struct CloudsPassState {
    pub(crate) pipelines: Option<CloudsPipelines>,
}

pub(crate) fn ensure_pipelines(world: &mut World, device: &wgpu::Device) {
    let Some(state) = world.resources.get_mut::<CloudsPassState>() else {
        return;
    };
    if state.pipelines.is_none() {
        state.pipelines = Some(CloudsPipelines::new(device));
    }
}

impl CloudsPipelines {
    fn new(device: &wgpu::Device) -> Self {
        use wgpu::util::DeviceExt;
        let march_layout = march_bind_group_layout(device);
        let march_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("atmo clouds march"),
            bind_group_layouts: &[Some(&march_layout)],
            immediate_size: 0,
        });
        let march_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("atmo clouds march"),
            source: wgpu::ShaderSource::Wgsl(CLOUDS_RAYMARCH_SHADER.into()),
        });
        let march_pipe = build_fullscreen_pipe(
            device,
            "atmo clouds march",
            &march_pipe_layout,
            &march_mod,
            wgpu::TextureFormat::Rgba16Float,
            1,
        );

        let temporal_layout = temporal_bind_group_layout(device);
        let temporal_pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("atmo clouds temporal"),
            bind_group_layouts: &[Some(&temporal_layout)],
            immediate_size: 0,
        });
        let temporal_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("atmo clouds temporal"),
            source: wgpu::ShaderSource::Wgsl(CLOUDS_TEMPORAL_SHADER.into()),
        });
        let temporal_pipe = build_fullscreen_pipe(
            device,
            "atmo clouds temporal",
            &temporal_pipe_layout,
            &temporal_mod,
            wgpu::TextureFormat::Rgba16Float,
            1,
        );
        let hist_valid_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("atmo cloud hist valid"),
            contents: bytemuck::bytes_of(&HistFlag { valid: [1.0; 4] }),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let hist_invalid_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("atmo cloud hist invalid"),
            contents: bytemuck::bytes_of(&HistFlag { valid: [0.0; 4] }),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        Self {
            march_layout,
            march_pipe,
            temporal_layout,
            temporal_pipe,
            hist_valid_buf,
            hist_invalid_buf,
        }
    }
}

pub(crate) struct VolumetricCloudsNode;

impl Node for VolumetricCloudsNode {
    fn writes_custom_scene_depth(&self) -> bool {
        false
    }

    fn has_active_work(&self, _resources: &RenderResources, world: &World) -> bool {
        let Some(slot) = world.resources.get::<CurrentViewSlot>().and_then(|c| c.0) else {
            return false;
        };
        world
            .resources
            .get::<AtmosphereState>()
            .and_then(|s| s.gpu.as_ref())
            .and_then(|g| g.slots.get(&slot))
            .is_some_and(|t| {
                t.active && (t.weather.cloud_cover > 0.01 || t.weather.cirrus_cover > 0.01)
            })
    }

    fn run(&self, render_context: &mut RenderContext, state: &RenderResources, world: &World) {
        let Some(slot) = world.resources.get::<CurrentViewSlot>().and_then(|c| c.0) else {
            return;
        };
        let Some(gpu) = world
            .resources
            .get::<AtmosphereState>()
            .and_then(|s| s.gpu.as_ref())
        else {
            return;
        };
        let Some(sky_pipes) = world
            .resources
            .get::<SkyPassState>()
            .and_then(|s| s.pipelines.as_ref())
        else {
            return;
        };
        let Some(pipes) = world
            .resources
            .get::<CloudsPassState>()
            .and_then(|s| s.pipelines.as_ref())
        else {
            return;
        };
        let Some(target) = gpu.slots.get(&slot).filter(|t| t.active) else {
            return;
        };
        if target.weather.cloud_cover <= 0.01 && target.weather.cirrus_cover <= 0.01 {
            return;
        }
        let Initialized(depth_texture) = &state.depth_texture else {
            return;
        };

        let device = render_context.device;
        let encoder = &mut render_context.command_encoder;
        encode_clouds_passes(
            device,
            encoder,
            depth_texture.texture(),
            sky_pipes,
            pipes,
            gpu,
            target,
        );
    }
}

fn encode_clouds_passes(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    depth_tex: &wgpu::Texture,
    sky_pipes: &super::sky_pass::SkyPassPipelines,
    pipes: &CloudsPipelines,
    gpu: &AtmosphereGpu,
    target: &SlotAtmosphereTargets,
) {
    sky_pipes.resolve_depth(device, encoder, depth_tex, &target.scene_depth_view);

    let march_bg = create_march_bg(&pipes.march_layout, device, gpu, target);
    run_half_pass(
        encoder,
        "atmo_clouds_march",
        &pipes.march_pipe,
        &march_bg,
        &target.clouds_raw_view,
    );

    let write_idx = target.history_write_idx % 2;
    let read_idx = 1_usize.saturating_sub(write_idx);
    let (Some(prev_view), Some(dst_view)) = (
        target.clouds_history_views.get(read_idx),
        target.clouds_history_views.get(write_idx),
    ) else {
        return;
    };
    let hist_buf = if target.history_valid {
        &pipes.hist_valid_buf
    } else {
        &pipes.hist_invalid_buf
    };
    let temporal_bg = create_temporal_bg(
        &pipes.temporal_layout,
        device,
        gpu,
        target,
        prev_view,
        hist_buf,
    );
    run_half_pass(
        encoder,
        VOLUMETRIC_CLOUDS_PASS,
        &pipes.temporal_pipe,
        &temporal_bg,
        dst_view,
    );
}

fn run_half_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    pipe: &wgpu::RenderPipeline,
    bg: &wgpu::BindGroup,
    dst_view: &wgpu::TextureView,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: dst_view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    });
    pass.set_pipeline(pipe);
    pass.set_bind_group(0, bg, &[]);
    pass.draw(0..3, 0..1);
}

fn create_march_bg(
    layout: &wgpu::BindGroupLayout,
    device: &wgpu::Device,
    gpu: &AtmosphereGpu,
    target: &SlotAtmosphereTargets,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("atmo clouds march bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &target.uniform_buffer,
                    offset: 0,
                    size: NonZeroU64::new(UNIFORM_BYTES as u64),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&target.terrain_depth_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&target.scene_depth_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&gpu.luts.transmittance_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&gpu.luts.skyview_view),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::TextureView(&gpu.noise.weather_2d_view),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::TextureView(&gpu.noise.base_3d_view),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::TextureView(&gpu.noise.detail_3d_view),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: wgpu::BindingResource::Sampler(&gpu.clamp_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: wgpu::BindingResource::Sampler(&gpu.repeat_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 10,
                resource: wgpu::BindingResource::Sampler(&gpu.skyview_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 11,
                resource: wgpu::BindingResource::Sampler(&gpu.depth_sampler),
            },
        ],
    })
}

fn create_temporal_bg(
    layout: &wgpu::BindGroupLayout,
    device: &wgpu::Device,
    gpu: &AtmosphereGpu,
    target: &SlotAtmosphereTargets,
    prev_view: &wgpu::TextureView,
    hist_buf: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("atmo clouds temporal bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &target.uniform_buffer,
                    offset: 0,
                    size: NonZeroU64::new(UNIFORM_BYTES as u64),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&target.clouds_raw_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(prev_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&target.terrain_depth_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: wgpu::BindingResource::TextureView(&target.scene_depth_view),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: wgpu::BindingResource::Sampler(&gpu.clamp_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::Sampler(&gpu.depth_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: hist_buf,
                    offset: 0,
                    size: NonZeroU64::new(16),
                }),
            },
        ],
    })
}

fn march_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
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
    let tex_3d = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D3,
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
        label: Some("atmo clouds march"),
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
            tex_2d(1, false),
            tex_2d(2, false),
            tex_2d(3, true),
            tex_2d(4, true),
            tex_2d(5, true),
            tex_3d(6),
            tex_3d(7),
            samp(8, wgpu::SamplerBindingType::Filtering),
            samp(9, wgpu::SamplerBindingType::Filtering),
            samp(10, wgpu::SamplerBindingType::Filtering),
            samp(11, wgpu::SamplerBindingType::NonFiltering),
        ],
    })
}

fn temporal_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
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
        label: Some("atmo clouds temporal"),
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
            wgpu::BindGroupLayoutEntry {
                binding: 5,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 6,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::NonFiltering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 7,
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
