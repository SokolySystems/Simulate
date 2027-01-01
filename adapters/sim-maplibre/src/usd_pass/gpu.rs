//! GPU state of the aircraft pass: three pipelines, static part meshes of every airframe
//! built so far (shared by every slot), and one dynamically offset uniform buffer per slot.

mod bounds;
mod cabin;
mod dials;
pub(crate) use dials::DialLayer;
mod pipeline;

use std::{collections::BTreeMap, num::NonZeroU64};

use maplibre::{
    context::MapContext,
    headless::ViewSlotId,
    render::{Renderer, eye_covering::CurrentViewSlot, settings::Msaa, upload_queue::UploadQueue},
};

use super::live_faces::LiveFacesGpu;
use super::shadow::{
    ShadowFrame,
    gpu::{Attachments, ShadowGpu, SlotShadow},
};
use super::sky::SkyLight;
use super::textures::AssetTexturesGpu;
use super::{AircraftLibrary, AssetKey, DRAW_BYTES, DRAW_STRIDE, SharedAircraftLibrary, SlotDraws};
use crate::UsdAircraftAsset;

const SHADER: &str = concat!(
    include_str!("shading.wgsl"),
    include_str!("relief.wgsl"),
    include_str!("mirror_view.wgsl"),
    include_str!("rain.wgsl"),
    include_str!("aircraft.wgsl"),
    include_str!("shadow.wgsl"),
    include_str!("sky.wgsl")
);

/// The pass's shader for a colour target of `format`: a target that does not encode sRGB
/// on write is given encoded colour by the shader instead (see `display` in
/// `shading.wgsl`).
pub(super) fn shader_source(format: wgpu::TextureFormat) -> String {
    format!(
        "const TARGET_ENCODES: bool = {};\nconst SURVEY_LIGHT: bool = {};\n{SHADER}",
        format.is_srgb(),
        cfg!(feature = "survey-light")
    )
}

/// One part's static vertex and index buffers.
pub(crate) struct PartMesh {
    bounds: bounds::Bounds,
    pub(crate) vertices: wgpu::Buffer,
    pub(crate) indices: wgpu::Buffer,
    pub(crate) count: u32,
}

impl Drop for PartMesh {
    fn drop(&mut self) {
        self.vertices.destroy();
        self.indices.destroy();
    }
}

/// One draw recorded for the node: which part, which pipeline, which uniform offset.
pub(crate) struct DrawCommand {
    pub(crate) asset: AssetKey,
    pub(crate) part_index: usize,
    pub(super) pipeline: PipelineKind,
    pub(crate) offset: u32,
    pub(super) casts_shadow: bool,
    pub(super) dial_detail: bool,
    pub(super) cabin_occluder: bool,
    pub(crate) exterior_windshield: bool,
    pub(super) post_weather: bool,
}

/// Pipeline variants of the pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PipelineKind {
    Opaque,
    OpaqueDoubleSided,
    Translucent,
    /// Opaque parts away from the eye, shaded once per sample (see `pipeline::Fine`).
    Fine,
    FineDoubleSided,
}

/// A slot's own uniform buffer and the draws it holds this frame.
pub(crate) struct SlotGpu {
    pub(crate) bind_group: wgpu::BindGroup,
    uniforms: wgpu::Buffer,
    capacity: u64,
    pub(crate) commands: Vec<DrawCommand>,
    staging: Vec<u8>,
    pub(super) shadow: SlotShadow,
    /// Whether this frame's slot has a light volume, so its casters fill the map.
    pub(super) shadowed: bool,
    /// Whether the ground receiver under ownship is drawn.
    pub(super) ground_shadow: bool,
}

impl Drop for SlotGpu {
    fn drop(&mut self) {
        self.uniforms.destroy();
    }
}

/// Pipelines, layouts, and meshes, built once the render target exists.
pub(crate) struct UsdPassGpu {
    attachments: Attachments,
    module: wgpu::ShaderModule,
    pub(super) opaque: wgpu::RenderPipeline,
    pub(super) cabin: wgpu::RenderPipeline,
    pub(super) opaque_double_sided: wgpu::RenderPipeline,
    pub(super) translucent: wgpu::RenderPipeline,
    fine: Option<pipeline::Fine>,
    pub(super) shadow: ShadowGpu,
    shadow_map_size: u32,
    layout: wgpu::BindGroupLayout,
    pub(crate) meshes: BTreeMap<AssetKey, Vec<Option<PartMesh>>>,
    /// The textures of each asset with a skin or a display atlas; dropped before `textures`.
    pub(super) texture_groups: BTreeMap<AssetKey, wgpu::BindGroup>,
    live_faces: LiveFacesGpu,
    textures: AssetTexturesGpu,
    pub(crate) slots: BTreeMap<ViewSlotId, SlotGpu>,
}

/// World resource holding the pass's GPU state once it is initialized.
#[derive(Default)]
pub(crate) struct UsdPassState {
    pub(crate) gpu: Option<UsdPassGpu>,
}

/// Prepare-stage system: builds the GPU state once, uploads airframes selected since the
/// last frame, then uploads the executing slot's draws.
pub(super) fn prepare(
    ctx: &mut MapContext,
    library: &SharedAircraftLibrary,
    draws: &SlotDraws,
    shadow_map_size: u32,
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
    let Some(state) = ctx.world.resources.get_mut::<UsdPassState>() else {
        return;
    };
    let gpu = state.gpu.get_or_insert_with(|| {
        let samples = if resources.surface.is_multisampling_supported(settings.msaa) {
            settings.msaa
        } else {
            Msaa { samples: 1 }
        };
        UsdPassGpu::new(
            device,
            resources.surface.surface_format(),
            settings.depth_texture_format,
            samples.samples,
            shadow_map_size,
        )
    });
    if let Ok(library) = library.try_borrow() {
        gpu.upload_new_assets(device, queue, &library);
        gpu.live_faces.refresh(device, queue, &library);
    }
    let Ok(frames) = draws.try_borrow() else {
        return;
    };
    let scene = frames.get(&slot);
    let slot_draws = scene.map_or(&[][..], |scene| scene.draws.as_slice());
    let shadow = scene.and_then(|scene| scene.shadow.as_ref());
    let sky = scene.map_or_else(|| SkyLight::new(glam::DVec3::Z, 1.0), |scene| scene.sky);
    gpu.upload_slot(device, queue, slot, slot_draws, (shadow, &sky));
}

/// Shared uniform bind group layout for per-part OpenUSD draws (`@group(3)` in weather pass).
pub(crate) fn create_draw_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("usd aircraft draw"),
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

/// True for ownship exterior canopy/windshield glazing, excluding interior instrument dial glass.
pub(crate) fn is_exterior_windshield(ownship: bool, part: &crate::UsdMeshPart) -> bool {
    ownship
        && part.role == crate::PartRole::CabinGlass
        && !part.prim_path.contains("InstrumentPanel")
        && !part.prim_path.contains("CoverGlass")
}

impl UsdPassGpu {
    fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        samples: u32,
        shadow_map_size: u32,
    ) -> Self {
        let shadow_map_size = shadow_map_size.max(1);
        let layout = create_draw_bind_group_layout(device);
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("usd aircraft"),
            source: wgpu::ShaderSource::Wgsl(shader_source(format).into()),
        });
        let shadow = ShadowGpu::new(
            device,
            &layout,
            &module,
            Attachments {
                color: format,
                depth: depth_format,
                samples,
            },
            shadow_map_size,
        );
        let textures = AssetTexturesGpu::new(device);
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("usd aircraft"),
            bind_group_layouts: &[
                Some(&layout),
                Some(&shadow.receiver_layout),
                Some(&textures.layout),
            ],
            immediate_size: 0,
        });
        let build = |kind| {
            pipeline::build(
                device,
                &pipeline_layout,
                &module,
                kind,
                Attachments {
                    color: format,
                    depth: depth_format,
                    samples,
                },
                false,
            )
        };
        Self {
            attachments: Attachments {
                color: format,
                depth: depth_format,
                samples,
            },
            opaque: build(PipelineKind::Opaque),
            cabin: cabin::pipeline(device, &layout, &module),
            opaque_double_sided: build(PipelineKind::OpaqueDoubleSided),
            translucent: build(PipelineKind::Translucent),
            fine: pipeline::Fine::new(
                device,
                &pipeline_layout,
                Attachments {
                    color: format,
                    depth: depth_format,
                    samples,
                },
            ),
            module,
            shadow,
            shadow_map_size,
            meshes: BTreeMap::new(),
            texture_groups: BTreeMap::new(),
            live_faces: LiveFacesGpu::default(),
            layout,
            textures,
            slots: BTreeMap::new(),
        }
    }

    /// The textures `asset` samples, or blanks.
    pub(super) fn textures(&self, asset: AssetKey) -> &wgpu::BindGroup {
        self.texture_groups
            .get(&asset)
            .unwrap_or(&self.textures.blank)
    }

    /// Uploads the meshes of every airframe in `library` not yet on the GPU.
    fn upload_new_assets(
        &mut self,
        device: &wgpu::Device,
        queue: &UploadQueue,
        library: &AircraftLibrary,
    ) {
        for (key, asset) in library.resident() {
            if self.meshes.contains_key(&key) {
                continue;
            }
            self.meshes.insert(key, upload_asset(device, queue, asset));
            if asset.skin().is_some() || asset.display_atlas().is_some() || asset.gloss.is_some() {
                let uploaded = self.textures.upload(
                    device,
                    queue,
                    asset.skin().map(AsRef::as_ref),
                    asset.display_atlas().map(AsRef::as_ref),
                    asset.gloss.as_ref().map(|field| field.atlas()),
                );
                self.texture_groups.insert(key, uploaded.group);
                if let Some(atlas) = uploaded.atlas {
                    self.live_faces.track(key, atlas);
                }
            }
        }
    }

    fn upload_slot(
        &mut self,
        device: &wgpu::Device,
        queue: &UploadQueue,
        slot: ViewSlotId,
        draws: &[super::PackedDraw],
        (shadow, sky): (Option<&ShadowFrame>, &SkyLight),
    ) {
        let needed = (draws.len() as u64).max(1).saturating_mul(DRAW_STRIDE);
        let stale = self.slots.get(&slot).is_none_or(|s| s.capacity < needed);
        if stale {
            let fresh = self.new_slot(device, needed);
            self.slots.insert(slot, fresh);
        }
        let Some(slot_gpu) = self.slots.get_mut(&slot) else {
            return;
        };
        slot_gpu.commands.clear();
        queue.write_buffer(
            &slot_gpu.shadow.block,
            0,
            &ShadowFrame::block(shadow, self.shadow_map_size),
        );
        queue.write_buffer(&slot_gpu.shadow.sky, 0, &sky.block());
        slot_gpu.shadowed = shadow.is_some() && draws.iter().any(|d| d.casts_shadow);
        slot_gpu.ground_shadow = slot_gpu.shadowed && shadow.is_some_and(|s| s.ground.is_some());
        if draws.is_empty() {
            return;
        }
        let byte_len = draws.len().saturating_mul(DRAW_STRIDE as usize);
        slot_gpu.staging.resize(byte_len, 0);
        for (index, (draw, block)) in draws
            .iter()
            .zip(
                slot_gpu
                    .staging
                    .as_chunks_mut::<{ DRAW_STRIDE as usize }>()
                    .0
                    .iter_mut(),
            )
            .enumerate()
        {
            if let Some(dst) = block.get_mut(..DRAW_BYTES) {
                dst.copy_from_slice(&draw.uniform.to_le_bytes());
            }
            let pipeline = PipelineKind::of(draw);
            let Ok(offset) = u32::try_from((index as u64).saturating_mul(DRAW_STRIDE)) else {
                break;
            };
            slot_gpu.commands.push(DrawCommand {
                asset: draw.asset,
                part_index: draw.part_index,
                pipeline,
                offset,
                casts_shadow: draw.casts_shadow,
                dial_detail: draw.dial_detail,
                cabin_occluder: draw.cabin_occluder,
                exterior_windshield: draw.exterior_windshield,
                post_weather: draw.post_weather,
            });
        }
        queue.write_buffer(&slot_gpu.uniforms, 0, &slot_gpu.staging);
    }

    /// A slot's uniform buffer, sized for at least `needed` bytes of draws, and its groups.
    fn new_slot(&self, device: &wgpu::Device, needed: u64) -> SlotGpu {
        let capacity = needed.next_power_of_two().max(DRAW_STRIDE * 8);
        let (uniforms, bind_group) = self.uniform_binding(device, capacity);
        SlotGpu {
            uniforms,
            capacity,
            bind_group,
            commands: Vec::new(),
            staging: Vec::new(),
            shadow: self.shadow.slot(device),
            shadowed: false,
            ground_shadow: false,
        }
    }

    fn uniform_binding(
        &self,
        device: &wgpu::Device,
        capacity: u64,
    ) -> (wgpu::Buffer, wgpu::BindGroup) {
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("usd aircraft slot uniforms"),
            size: capacity,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("usd aircraft slot"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &uniforms,
                    offset: 0,
                    size: NonZeroU64::new(DRAW_BYTES as u64),
                }),
            }],
        });
        (uniforms, bind_group)
    }

    pub(super) fn pipeline(&self, kind: PipelineKind) -> &wgpu::RenderPipeline {
        let fine = self.fine.as_ref();
        match kind {
            PipelineKind::Opaque => &self.opaque,
            PipelineKind::OpaqueDoubleSided => &self.opaque_double_sided,
            PipelineKind::Translucent => &self.translucent,
            PipelineKind::Fine => fine.map_or(&self.opaque, |f| &f.single),
            PipelineKind::FineDoubleSided => fine.map_or(&self.opaque_double_sided, |f| &f.double),
        }
    }
}

fn upload_asset(
    device: &wgpu::Device,
    queue: &UploadQueue,
    asset: &UsdAircraftAsset,
) -> Vec<Option<PartMesh>> {
    asset
        .parts()
        .iter()
        .map(|part| upload_mesh(device, queue, &part.vertices, &part.indices))
        .collect()
}

fn upload_mesh(
    device: &wgpu::Device,
    queue: &UploadQueue,
    vertices: &[crate::UsdMeshVertex],
    indices: &[u32],
) -> Option<PartMesh> {
    let (index_bytes, count) = super::vertex::index_bytes(indices)?;
    let buffer = |label, contents: &[u8], usage| {
        queue.create_buffer_init(
            device,
            &wgpu::util::BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            },
        )
    };
    Some(PartMesh {
        bounds: bounds::Bounds::of(vertices),
        vertices: buffer(
            "usd part vertices",
            &super::vertex::vertex_bytes(vertices),
            wgpu::BufferUsages::VERTEX,
        ),
        indices: buffer("usd part indices", &index_bytes, wgpu::BufferUsages::INDEX),
        count,
    })
}
