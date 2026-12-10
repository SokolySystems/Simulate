//! GPU buffers, per-slot uniform packing, and prepare system for OSM water passes.

mod pack;
pub(super) mod pipeline;

use std::{collections::BTreeMap, num::NonZeroU64};

use bytemuck::{Pod, Zeroable};
use maplibre::{
    context::MapContext,
    headless::ViewSlotId,
    render::{Renderer, eye_covering::CurrentViewSlot, settings::Msaa, upload_queue::UploadQueue},
    tcs::tiles::Tiles,
    terrain::{DemDetail, TerrainCoverageIndex},
};

use super::{
    SHADER, SharedWaterManager, SharedWaterSlotFrames, SlotWaterFrame, WaterCutoutSlots,
    atmosphere_colors,
    manager::{DrawnWaterTile, WaterGpuSyncBatch},
    spectrum::WaterSpectrumGpu,
    triangulate::DecodedWaterTile,
};
use crate::atmosphere::gpu::UNIFORM_BYTES as ATMO_UNIFORM_BYTES;
use pack::{WaterProjection, pack_slot_draws, upload_water_tile};
use pipeline::{
    WaterPipelines, build_pipelines, build_water_samplers, create_env_bind_group,
    env_bind_group_layout,
};

pub(super) const WATER_CUTOUT_HEIGHT_M: f64 = 3.50;
const WATER_ESRI_HEIGHT_M: f64 = 1.15;
const WATER_SURFACE_HEIGHT_M: f64 = 0.0;

pub(super) const DRAW_BYTES: usize = 240;
pub(super) const DRAW_STRIDE: u64 = 256;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(super) struct WaterDrawUniform {
    clip_from_tile: [[f32; 4]; 4],
    enu_from_tile: [[f32; 4]; 4],
    sun: [f32; 4],
    moon: [f32; 4],
    sky_zenith: [f32; 4],
    sky_horizon: [f32; 4],
    sun_color: [f32; 4],
    weather: [f32; 4],
    water_opt: [f32; 4],
}

pub(super) struct GpuWaterTile {
    pub(super) vertices: wgpu::Buffer,
    pub(super) indices: wgpu::Buffer,
    pub(super) count: u32,
    pub(super) bridge_vertices: Option<wgpu::Buffer>,
    pub(super) bridge_indices: Option<wgpu::Buffer>,
    pub(super) bridge_count: u32,
}

impl Drop for GpuWaterTile {
    fn drop(&mut self) {
        self.vertices.destroy();
        self.indices.destroy();
        if let Some(buf) = &self.bridge_vertices {
            buf.destroy();
        }
        if let Some(buf) = &self.bridge_indices {
            buf.destroy();
        }
    }
}

pub(super) struct WaterDrawCmd {
    pub(super) gpu_id: u64,
    pub(super) cutout_offset: Option<u32>,
    pub(super) surface_offset: u32,
}

pub(super) struct SlotWaterGpu {
    pub(super) bind_group: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    capacity: u64,
    scratch_uniforms: Vec<u8>,
    pub(super) google_cutout_active: bool,
    pub(super) commands: Vec<WaterDrawCmd>,
}

impl Drop for SlotWaterGpu {
    fn drop(&mut self) {
        self.uniforms.destroy();
    }
}

pub(super) struct WaterPassGpu {
    pub(super) pipelines: WaterPipelines,
    draw_layout: wgpu::BindGroupLayout,
    pub(super) env_layout: wgpu::BindGroupLayout,
    pub(super) spectrum: WaterSpectrumGpu,
    pub(super) repeat_sampler: wgpu::Sampler,
    pub(super) clamp_sampler: wgpu::Sampler,
    pub(super) depth_sampler: wgpu::Sampler,
    pub(super) dummy_uniform_buf: wgpu::Buffer,
    pub(super) fallback_env_bg: wgpu::BindGroup,
    pub(super) tiles: BTreeMap<u64, GpuWaterTile>,
    pub(super) slots: BTreeMap<ViewSlotId, SlotWaterGpu>,
}

impl Drop for WaterPassGpu {
    fn drop(&mut self) {
        self.dummy_uniform_buf.destroy();
    }
}

#[derive(Default)]
pub(super) struct WaterPassState {
    pub(super) gpu: Option<WaterPassGpu>,
}

pub(super) fn prepare(
    ctx: &mut MapContext,
    manager: &SharedWaterManager,
    slots: &SharedWaterSlotFrames,
) {
    let Some(slot) = ctx
        .world
        .resources
        .get::<CurrentViewSlot>()
        .and_then(|current| current.0)
    else {
        return;
    };
    let Ok(mut mgr) = manager.try_borrow_mut() else {
        return;
    };
    let WaterGpuSyncBatch {
        clear,
        evictions,
        uploads,
        drawn,
    } = mgr.take_gpu_sync();
    drop(mgr);

    let tile_dem_msl = collect_tile_dem_msl(
        &drawn,
        ctx.world.resources.get::<TerrainCoverageIndex>(),
        &ctx.world.tiles,
    );

    let has_stencil = ctx
        .renderer
        .settings
        .depth_texture_format
        .has_stencil_aspect();
    let Some(state) = ctx.world.resources.get_mut::<WaterPassState>() else {
        return;
    };
    let gpu = ensure_water_gpu(state, &ctx.renderer);
    let device = &ctx.renderer.device;
    let queue = &ctx.renderer.queue;

    if clear {
        gpu.tiles.clear();
    }
    sync_tiles(gpu, device, queue, evictions, uploads);
    let Ok(slot_frames) = slots.try_borrow() else {
        return;
    };
    let frame = slot_frames.get(&slot).copied();
    if let Some(f) = frame {
        let w = f.weather.sanitized();
        gpu.spectrum.update_uniforms(
            queue.inner(),
            w.wind_speed_m_s,
            w.wind_from_deg,
            f.elapsed_s,
            w.chop_scale,
        );
    }
    let cutout_active = gpu.upload_slot(
        device,
        queue,
        slot,
        frame,
        &drawn,
        has_stencil,
        &tile_dem_msl,
    );
    if let Some(cutouts) = ctx.world.resources.get_mut::<WaterCutoutSlots>() {
        cutouts.active.insert(slot, cutout_active);
    }
}

fn ensure_water_gpu<'a>(
    state: &'a mut WaterPassState,
    renderer: &Renderer,
) -> &'a mut WaterPassGpu {
    let Renderer {
        device,
        resources,
        settings,
        ..
    } = renderer;
    state.gpu.get_or_insert_with(|| {
        let samples = if resources.surface.is_multisampling_supported(settings.msaa) {
            settings.msaa
        } else {
            Msaa { samples: 1 }
        };
        WaterPassGpu::new(
            device,
            resources.surface.surface_format(),
            settings.depth_texture_format,
            samples.samples,
        )
    })
}

fn sync_tiles(
    gpu: &mut WaterPassGpu,
    device: &wgpu::Device,
    queue: &UploadQueue,
    evictions: Vec<u64>,
    uploads: Vec<(u64, DecodedWaterTile)>,
) {
    for evicted in evictions {
        gpu.tiles.remove(&evicted);
    }
    for (gpu_id, decoded) in uploads {
        gpu.upload_tile(device, queue, gpu_id, &decoded);
    }
}

fn collect_tile_dem_msl(
    drawn: &[DrawnWaterTile],
    coverage: Option<&TerrainCoverageIndex>,
    world_tiles: &Tiles,
) -> BTreeMap<u64, f64> {
    let mut out = BTreeMap::new();
    let Some(coverage) = coverage else {
        return out;
    };
    for tile in drawn {
        let sample = tile.sample_geo;
        let lat_rad = sample.lat_rad;
        let mx = ((sample.lon_deg() + 180.0) / 360.0).rem_euclid(1.0);
        let sin_lat = lat_rad.sin().clamp(-0.999999, 0.999999);
        let my = (0.5 - ((1.0 + sin_lat) / (1.0 - sin_lat)).ln() / (4.0 * std::f64::consts::PI))
            .clamp(0.0, 1.0 - 1e-7);
        if let Some(h) = coverage.loaded_ground_cached(world_tiles, mx, my, DemDetail::Finest)
            && h.is_finite()
        {
            out.insert(tile.gpu_id, h);
        }
    }
    out
}

impl WaterPassGpu {
    pub(super) fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let draw_layout = build_draw_layout(device);
        let env_layout = env_bind_group_layout(device, ATMO_UNIFORM_BYTES as u64);
        let spectrum = WaterSpectrumGpu::new(device);
        let (repeat_sampler, clamp_sampler, depth_sampler) = build_water_samplers(device);
        let dummy_uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("water dummy atmo uniform"),
            size: ATMO_UNIFORM_BYTES as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fallback_env_bg = create_env_bind_group(
            device,
            &env_layout,
            &dummy_uniform_buf,
            ATMO_UNIFORM_BYTES as u64,
            &spectrum.cascade_views,
            &spectrum.dummy_view,
            &spectrum.dummy_depth_view,
            &spectrum.dummy_view,
            &spectrum.dummy_view,
            &repeat_sampler,
            &clamp_sampler,
            &depth_sampler,
        );
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("osm water"),
            source: wgpu::ShaderSource::Wgsl(
                format!(
                    "const TARGET_ENCODES: bool = {};\n{SHADER}",
                    format.is_srgb()
                )
                .into(),
            ),
        });
        let cutout_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("osm water cutout"),
            bind_group_layouts: &[Some(&draw_layout)],
            immediate_size: 0,
        });
        let surface_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("osm water surface"),
            bind_group_layouts: &[Some(&draw_layout), Some(&env_layout)],
            immediate_size: 0,
        });
        let pipelines = build_pipelines(
            device,
            &cutout_layout,
            &surface_layout,
            &module,
            format,
            depth_format,
            samples,
        );
        Self {
            pipelines,
            draw_layout,
            env_layout,
            spectrum,
            repeat_sampler,
            clamp_sampler,
            depth_sampler,
            dummy_uniform_buf,
            fallback_env_bg,
            tiles: BTreeMap::new(),
            slots: BTreeMap::new(),
        }
    }

    fn upload_tile(
        &mut self,
        device: &wgpu::Device,
        queue: &UploadQueue,
        gpu_id: u64,
        decoded: &DecodedWaterTile,
    ) {
        if let Some(gpu_tile) = upload_water_tile(device, queue, decoded) {
            self.tiles.insert(gpu_id, gpu_tile);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn upload_slot(
        &mut self,
        device: &wgpu::Device,
        queue: &UploadQueue,
        slot: ViewSlotId,
        frame: Option<SlotWaterFrame>,
        drawn: &[DrawnWaterTile],
        has_stencil: bool,
        tile_dem_msl: &BTreeMap<u64, f64>,
    ) -> bool {
        let total_slots = drawn.len().saturating_mul(2).max(1);
        let needed = (total_slots as u64).saturating_mul(DRAW_STRIDE);
        let stale = self.slots.get(&slot).is_none_or(|s| s.capacity < needed);
        if stale {
            let fresh = self.new_slot(device, needed);
            self.slots.insert(slot, fresh);
        }
        let Some(slot_gpu) = self.slots.get_mut(&slot) else {
            return false;
        };
        slot_gpu.commands.clear();
        slot_gpu.google_cutout_active = false;
        let Some(frame) = frame else {
            return false;
        };
        if drawn.is_empty() {
            return false;
        }
        let Some(proj) = WaterProjection::from_stamp(&frame.stamp) else {
            return false;
        };
        let cutout_active = frame.google_active && has_stencil;
        slot_gpu.google_cutout_active = cutout_active;
        let surface_height_m = if cutout_active {
            WATER_SURFACE_HEIGHT_M
        } else {
            WATER_ESRI_HEIGHT_M
        };

        let atmo = atmosphere_colors(
            frame.sun_enu,
            frame.moon_enu,
            frame.daylight,
            frame.sun_visible_fraction,
            frame.weather,
        );
        let weather = frame.weather.sanitized();
        let draw_slots = drawn
            .len()
            .saturating_mul(if cutout_active { 2 } else { 1 });
        let byte_cap = draw_slots.saturating_mul(DRAW_STRIDE as usize);
        if slot_gpu.scratch_uniforms.len() < byte_cap {
            slot_gpu.scratch_uniforms.resize(byte_cap, 0);
        }
        let draw_idx = pack_slot_draws(
            slot_gpu,
            drawn,
            &proj,
            &frame,
            atmo,
            weather,
            cutout_active,
            surface_height_m,
            tile_dem_msl,
        );
        if draw_idx > 0 {
            let len = draw_idx.saturating_mul(DRAW_STRIDE as usize);
            if let Some(used) = slot_gpu.scratch_uniforms.get(..len) {
                queue.write_buffer(&slot_gpu.uniforms, 0, used);
            }
        }
        cutout_active && !slot_gpu.commands.is_empty()
    }

    fn new_slot(&self, device: &wgpu::Device, needed: u64) -> SlotWaterGpu {
        let capacity = needed.next_power_of_two().max(DRAW_STRIDE * 16);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("osm water slot uniforms"),
            size: capacity,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("osm water slot"),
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
        SlotWaterGpu {
            bind_group,
            uniforms,
            capacity,
            scratch_uniforms: Vec::new(),
            google_cutout_active: false,
            commands: Vec::new(),
        }
    }
}

fn build_draw_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("osm water draw"),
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
    })
}
