//! GPU pipelines, shared cloud-grid vertex/index buffers, and per-slot uniform buffers.

use std::{collections::BTreeMap, num::NonZeroU64};

use maplibre::{
    context::MapContext,
    headless::ViewSlotId,
    render::{Renderer, eye_covering::CurrentViewSlot, settings::Msaa, upload_queue::UploadQueue},
};

use super::{
    CLOUD_GRID_CELLS, PRECIP_STREAK_COUNT, SLICES_PER_LAYER, SlotWeatherDraws,
    WEATHER_UNIFORM_BYTES,
};

const SHADER: &str = include_str!("weather.wgsl");

/// Shader source specialized for linear (`false`) or sRGB-encoding (`true`) colour targets.
pub(super) fn shader_source(format: wgpu::TextureFormat) -> String {
    format!(
        "const TARGET_ENCODES: bool = {};\n{SHADER}",
        format.is_srgb()
    )
}

pub(super) struct SlotWeatherGpu {
    pub(super) active: bool,
    pub(super) cloud_instances: u32,
    pub(super) precip_instances: u32,
    pub(super) uniform_buf: wgpu::Buffer,
    pub(super) bind_group: wgpu::BindGroup,
}

impl Drop for SlotWeatherGpu {
    fn drop(&mut self) {
        self.uniform_buf.destroy();
    }
}

pub(super) struct WeatherPassGpu {
    pub(super) cloud_pipeline: wgpu::RenderPipeline,
    pub(super) precip_pipeline: wgpu::RenderPipeline,
    pub(super) screen_pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    pub(super) cloud_vbo: wgpu::Buffer,
    pub(super) cloud_ibo: wgpu::Buffer,
    pub(super) cloud_indices: u32,
    pub(super) slots: BTreeMap<ViewSlotId, SlotWeatherGpu>,
}

impl Drop for WeatherPassGpu {
    fn drop(&mut self) {
        self.cloud_vbo.destroy();
        self.cloud_ibo.destroy();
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
    let gpu = state.gpu.get_or_insert_with(|| {
        let samples = if resources.surface.is_multisampling_supported(settings.msaa) {
            settings.msaa
        } else {
            Msaa { samples: 1 }
        };
        WeatherPassGpu::new(
            device,
            queue,
            resources.surface.surface_format(),
            settings.depth_texture_format,
            samples.samples,
        )
    });
    if let Some(frame) = frame.filter(|_| !is_clear) {
        gpu.upload_slot(device, queue, slot, frame);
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
        samples: u32,
    ) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("weather pass uniform layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(WEATHER_UNIFORM_BYTES as u64),
                },
                count: None,
            }],
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("weather pass shader"),
            source: wgpu::ShaderSource::Wgsl(shader_source(format).into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("weather pass pipeline layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let (cloud_vbo, cloud_ibo, cloud_indices) = create_cloud_grid(device, queue);
        Self {
            cloud_pipeline: build_cloud_pipeline(
                device,
                &pipeline_layout,
                &module,
                format,
                depth_format,
                samples,
            ),
            precip_pipeline: build_fullscreen_or_precip(
                device,
                &pipeline_layout,
                &module,
                ("vs_precip", "fs_precip", true),
                format,
                depth_format,
                samples,
            ),
            screen_pipeline: build_fullscreen_or_precip(
                device,
                &pipeline_layout,
                &module,
                ("vs_screen", "fs_screen", false),
                format,
                depth_format,
                samples,
            ),
            layout,
            cloud_vbo,
            cloud_ibo,
            cloud_indices,
            slots: BTreeMap::new(),
        }
    }

    fn upload_slot(
        &mut self,
        device: &wgpu::Device,
        queue: &UploadQueue,
        slot: ViewSlotId,
        frame: &super::WeatherSlotFrame,
    ) {
        let slot_gpu = self.slots.entry(slot).or_insert_with(|| {
            let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("weather slot uniform"),
                size: WEATHER_UNIFORM_BYTES as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("weather slot bind group"),
                layout: &self.layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: &uniform_buf,
                        offset: 0,
                        size: NonZeroU64::new(WEATHER_UNIFORM_BYTES as u64),
                    }),
                }],
            });
            SlotWeatherGpu {
                active: false,
                cloud_instances: 0,
                precip_instances: 0,
                uniform_buf,
                bind_group,
            }
        });
        slot_gpu.active = !frame.weather.is_clear();
        slot_gpu.cloud_instances = frame
            .weather
            .cloud_count
            .min(4)
            .saturating_mul(SLICES_PER_LAYER);
        slot_gpu.precip_instances =
            if frame.weather.precip_kind > 0 && frame.weather.precip_rate_mm_h > 0.05 {
                PRECIP_STREAK_COUNT
            } else {
                0
            };
        queue.write_buffer(&slot_gpu.uniform_buf, 0, &frame.uniform);
    }
}

fn create_cloud_grid(
    device: &wgpu::Device,
    queue: &UploadQueue,
) -> (wgpu::Buffer, wgpu::Buffer, u32) {
    let n = CLOUD_GRID_CELLS;
    let stride = n.saturating_add(1);
    let mut verts: Vec<[f32; 2]> = Vec::with_capacity((stride * stride) as usize);
    for iy in 0..stride {
        let v = (iy as f32 / n as f32) * 2.0 - 1.0;
        for ix in 0..stride {
            let u = (ix as f32 / n as f32) * 2.0 - 1.0;
            verts.push([u, v]);
        }
    }
    let mut indices: Vec<u16> = Vec::with_capacity((n * n * 6) as usize);
    for iy in 0..n {
        for ix in 0..n {
            let i00 = (iy * stride + ix) as u16;
            let i10 = i00.saturating_add(1);
            let i01 = i00.saturating_add(stride as u16);
            let i11 = i01.saturating_add(1);
            indices.extend([i00, i10, i11, i00, i11, i01]);
        }
    }
    let v_bytes: Vec<u8> = verts
        .into_iter()
        .flat_map(|[x, y]| [x.to_le_bytes(), y.to_le_bytes()])
        .flatten()
        .collect();
    let i_bytes: Vec<u8> = indices.iter().flat_map(|i| i.to_le_bytes()).collect();
    let vbo = queue.create_buffer_init(
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("weather cloud grid vbo"),
            contents: &v_bytes,
            usage: wgpu::BufferUsages::VERTEX,
        },
    );
    let ibo = queue.create_buffer_init(
        device,
        &wgpu::util::BufferInitDescriptor {
            label: Some("weather cloud grid ibo"),
            contents: &i_bytes,
            usage: wgpu::BufferUsages::INDEX,
        },
    );
    (vbo, ibo, indices.len() as u32)
}

fn build_cloud_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
) -> wgpu::RenderPipeline {
    let attrs = [wgpu::VertexAttribute {
        format: wgpu::VertexFormat::Float32x2,
        offset: 0,
        shader_location: 0,
    }];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("weather cloud slices"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_cloud"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: 8,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &attrs,
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some("fs_cloud"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: None,
            ..wgpu::PrimitiveState::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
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

fn build_fullscreen_or_precip(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    (vs_entry, fs_entry, depth_test): (&str, &str, bool),
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    samples: u32,
) -> wgpu::RenderPipeline {
    let compare = if depth_test {
        wgpu::CompareFunction::GreaterEqual
    } else {
        wgpu::CompareFunction::Always
    };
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
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(compare),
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
