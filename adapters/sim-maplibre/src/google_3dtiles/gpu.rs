//! GPU state of the OGC 3D Tiles pass: textured pipeline, resident tile meshes, and per-slot draws.

mod pipeline;

use std::{collections::BTreeMap, num::NonZeroU64};

use bytemuck::{Pod, Zeroable};
use maplibre::{
    context::MapContext,
    headless::ViewSlotId,
    render::{Renderer, eye_covering::CurrentViewSlot, settings::Msaa, upload_queue::UploadQueue},
};

use super::{
    SHADER, SharedSlotFrames, SharedTilesManager,
    glb::{DecodedGlbTile, DecodedPrimitive},
    manager::{DrawnTile, GpuSyncBatch, SlotProjection, SlotTilesFrame},
};
use pipeline::{build_pipeline, upload_rgba_texture};

pub(super) const DRAW_BYTES: usize = 192;
pub(super) const DRAW_STRIDE: u64 = 256;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TileDrawUniform {
    clip_from_tile: [[f32; 4]; 4],
    enu_from_tile: [[f32; 4]; 4],
    sun: [f32; 4],
    fog_color: [f32; 4],
    sun_color: [f32; 4],
    cloud_weather: [f32; 4],
}

pub(super) struct GpuPrimitive {
    pub(super) vertices: wgpu::Buffer,
    pub(super) indices: wgpu::Buffer,
    pub(super) count: u32,
    pub(super) texture: wgpu::Texture,
    pub(super) bind_group: wgpu::BindGroup,
}

impl Drop for GpuPrimitive {
    fn drop(&mut self) {
        self.vertices.destroy();
        self.indices.destroy();
        self.texture.destroy();
    }
}

pub(super) struct TileDrawCmd {
    pub(super) gpu_id: u64,
    pub(super) prim_idx: usize,
    pub(super) offset: u32,
}

pub(super) struct SlotTilesGpu {
    pub(super) bind_group: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    capacity: u64,
    scratch_uniforms: Vec<u8>,
    pub(super) commands: Vec<TileDrawCmd>,
}

impl Drop for SlotTilesGpu {
    fn drop(&mut self) {
        self.uniforms.destroy();
    }
}

pub(super) struct Tiles3dPassGpu {
    pub(super) pipeline: wgpu::RenderPipeline,
    draw_layout: wgpu::BindGroupLayout,
    tex_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pub(super) tiles: BTreeMap<u64, Vec<GpuPrimitive>>,
    pub(super) slots: BTreeMap<ViewSlotId, SlotTilesGpu>,
}

#[derive(Default)]
pub(super) struct Tiles3dPassState {
    pub(super) gpu: Option<Tiles3dPassGpu>,
}

/// Prepare-stage system uploading new 3D tiles, destroying evicted ones, and packing slot uniforms.
pub(super) fn prepare(
    ctx: &mut MapContext,
    manager: &SharedTilesManager,
    slots: &SharedSlotFrames,
) {
    let slot = ctx
        .world
        .resources
        .get::<CurrentViewSlot>()
        .and_then(|current| current.0);
    let Some(slot) = slot else {
        return;
    };
    let Renderer {
        device,
        queue,
        resources,
        settings,
        ..
    } = &ctx.renderer;
    let Some(state) = ctx.world.resources.get_mut::<Tiles3dPassState>() else {
        return;
    };
    let gpu = state.gpu.get_or_insert_with(|| {
        let samples = if resources.surface.is_multisampling_supported(settings.msaa) {
            settings.msaa
        } else {
            Msaa { samples: 1 }
        };
        Tiles3dPassGpu::new(
            device,
            resources.surface.surface_format(),
            settings.depth_texture_format,
            samples.samples,
        )
    });

    let Ok(mut mgr) = manager.try_borrow_mut() else {
        return;
    };
    let GpuSyncBatch {
        clear,
        evictions,
        uploads,
        drawn,
        vertical_offset_m,
    } = mgr.take_gpu_sync();
    if clear {
        gpu.tiles.clear();
    }
    for evicted in evictions {
        gpu.tiles.remove(&evicted);
    }
    for (gpu_id, decoded) in uploads {
        gpu.upload_tile(device, queue, gpu_id, &decoded);
    }

    let Ok(slot_frames) = slots.try_borrow() else {
        return;
    };
    let frame = slot_frames.get(&slot).copied();
    gpu.upload_slot(device, queue, slot, frame, &drawn, vertical_offset_m);
}

impl Tiles3dPassGpu {
    fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let draw_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("google 3dtiles draw"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: NonZeroU64::new(DRAW_BYTES as u64),
                },
                count: None,
            }],
        });
        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("google 3dtiles texture"),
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
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("google 3dtiles sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 8,
            ..Default::default()
        });
        let source = format!(
            "const TARGET_ENCODES: bool = {};\n{SHADER}",
            format.is_srgb()
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("google 3dtiles"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("google 3dtiles"),
            bind_group_layouts: &[Some(&draw_layout), Some(&tex_layout)],
            immediate_size: 0,
        });
        let pipeline = build_pipeline(
            device,
            &pipeline_layout,
            &module,
            format,
            depth_format,
            samples,
        );
        Self {
            pipeline,
            draw_layout,
            tex_layout,
            sampler,
            tiles: BTreeMap::new(),
            slots: BTreeMap::new(),
        }
    }

    fn upload_tile(
        &mut self,
        device: &wgpu::Device,
        queue: &UploadQueue,
        gpu_id: u64,
        decoded: &DecodedGlbTile,
    ) {
        let mut prims = Vec::with_capacity(decoded.primitives.len());
        for prim in &decoded.primitives {
            if let Some(gpu_prim) = self.upload_primitive(device, queue, prim) {
                prims.push(gpu_prim);
            }
        }
        if !prims.is_empty() {
            self.tiles.insert(gpu_id, prims);
        }
    }

    fn upload_primitive(
        &self,
        device: &wgpu::Device,
        queue: &UploadQueue,
        prim: &DecodedPrimitive,
    ) -> Option<GpuPrimitive> {
        let count = u32::try_from(prim.indices.len()).ok()?;
        if count == 0 || prim.vertices.is_empty() {
            return None;
        }
        let vertices = queue.create_buffer_init(
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("google 3dtile vertices"),
                contents: bytemuck::cast_slice(&prim.vertices),
                usage: wgpu::BufferUsages::VERTEX,
            },
        );
        let indices = queue.create_buffer_init(
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some("google 3dtile indices"),
                contents: bytemuck::cast_slice(&prim.indices),
                usage: wgpu::BufferUsages::INDEX,
            },
        );
        let (texture, bind_group) =
            upload_rgba_texture(device, queue, &self.tex_layout, &self.sampler, prim);
        Some(GpuPrimitive {
            vertices,
            indices,
            count,
            texture,
            bind_group,
        })
    }

    fn upload_slot(
        &mut self,
        device: &wgpu::Device,
        queue: &UploadQueue,
        slot: ViewSlotId,
        frame: Option<SlotTilesFrame>,
        drawn: &[DrawnTile],
        vertical_offset_m: f64,
    ) {
        let total_prims: usize = drawn.iter().map(|t| t.primitive_anchors.len()).sum();
        let needed = (total_prims as u64).max(1).saturating_mul(DRAW_STRIDE);
        let stale = self.slots.get(&slot).is_none_or(|s| s.capacity < needed);
        if stale {
            let fresh = self.new_slot(device, needed);
            self.slots.insert(slot, fresh);
        }
        let Some(slot_gpu) = self.slots.get_mut(&slot) else {
            return;
        };
        slot_gpu.commands.clear();
        let Some(frame) = frame else {
            return;
        };
        if total_prims == 0 {
            return;
        }
        let Some(proj) = SlotProjection::from_stamp(&frame.stamp, vertical_offset_m) else {
            return;
        };
        let sun = [
            frame.sun_enu.x as f32,
            frame.sun_enu.y as f32,
            frame.sun_enu.z as f32,
            frame.daylight,
        ];
        let atmo = crate::water::atmosphere_colors(
            frame.sun_enu,
            frame.moon_enu,
            frame.daylight,
            frame.sun_visible_fraction,
            frame.weather,
        );
        let fog_color = [
            atmo.horizon_rgb[0],
            atmo.horizon_rgb[1],
            atmo.horizon_rgb[2],
            atmo.extinction_per_m,
        ];
        let sun_color = [
            atmo.sun_rgb[0],
            atmo.sun_rgb[1],
            atmo.sun_rgb[2],
            frame.weather.turbidity,
        ];
        let cloud_weather = [
            frame.weather.cloud_cover,
            frame.weather.fog_extinction_per_m,
            frame.stamp.anchor.altitude_msl_m as f32,
            0.0,
        ];
        let byte_cap = total_prims.saturating_mul(DRAW_STRIDE as usize);
        if slot_gpu.scratch_uniforms.len() < byte_cap {
            slot_gpu.scratch_uniforms.resize(byte_cap, 0);
        }
        let draw_idx = pack_slot_draws(
            slot_gpu,
            drawn,
            &proj,
            sun,
            fog_color,
            sun_color,
            cloud_weather,
        );
        if draw_idx > 0 {
            let len = draw_idx.saturating_mul(DRAW_STRIDE as usize);
            if let Some(used) = slot_gpu.scratch_uniforms.get(..len) {
                queue.write_buffer(&slot_gpu.uniforms, 0, used);
            }
        }
    }

    fn new_slot(&self, device: &wgpu::Device, needed: u64) -> SlotTilesGpu {
        let capacity = needed.next_power_of_two().max(DRAW_STRIDE * 16);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("google 3dtiles slot uniforms"),
            size: capacity,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("google 3dtiles slot"),
            layout: &self.draw_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &uniforms,
                    offset: 0,
                    size: NonZeroU64::new(DRAW_BYTES as u64),
                }),
            }],
        });
        SlotTilesGpu {
            bind_group,
            uniforms,
            capacity,
            scratch_uniforms: Vec::new(),
            commands: Vec::new(),
        }
    }
}

fn pack_slot_draws(
    slot_gpu: &mut SlotTilesGpu,
    drawn: &[DrawnTile],
    proj: &SlotProjection,
    sun: [f32; 4],
    fog_color: [f32; 4],
    sun_color: [f32; 4],
    cloud_weather: [f32; 4],
) -> usize {
    let mut draw_idx = 0_usize;
    for tile in drawn {
        for (prim_idx, &anchor) in tile.primitive_anchors.iter().enumerate() {
            let Some((clip_from_tile, enu_from_tile)) = proj.tile_transforms(anchor) else {
                continue;
            };
            let uniform = TileDrawUniform {
                clip_from_tile: clip_from_tile.to_cols_array_2d(),
                enu_from_tile: enu_from_tile.to_cols_array_2d(),
                sun,
                fog_color,
                sun_color,
                cloud_weather,
            };
            let byte_offset = draw_idx.saturating_mul(DRAW_STRIDE as usize);
            let Some(dst) = slot_gpu
                .scratch_uniforms
                .get_mut(byte_offset..byte_offset.saturating_add(DRAW_BYTES))
            else {
                break;
            };
            dst.copy_from_slice(bytemuck::bytes_of(&uniform));
            let Ok(offset) = u32::try_from(byte_offset) else {
                break;
            };
            slot_gpu.commands.push(TileDrawCmd {
                gpu_id: tile.gpu_id,
                prim_idx,
                offset,
            });
            draw_idx = draw_idx.wrapping_add(1);
        }
    }
    draw_idx
}
