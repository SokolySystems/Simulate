//! Draw-graph nodes issuing the OSM water cutout and PBR surface passes on OTW view slots.

use maplibre::{
    render::{
        RenderResources,
        eventually::Eventually::Initialized,
        eye_covering::CurrentViewSlot,
        graph::{Node, RenderContext},
        resource::Texture,
    },
    tcs::world::World,
};

use super::{OSM_WATER_CUTOUT_PASS, OSM_WATER_SURFACE_PASS, gpu::WaterPassState};

pub(super) struct OsmWaterCutoutNode;

impl Node for OsmWaterCutoutNode {
    fn has_active_work(&self, state: &RenderResources, world: &World) -> bool {
        let Initialized(depth_texture) = &state.depth_texture else {
            return false;
        };
        if !depth_texture.texture().format().has_stencil_aspect() {
            return false;
        }
        let Some(slot) = world
            .resources
            .get::<CurrentViewSlot>()
            .and_then(|current| current.0)
        else {
            return false;
        };
        world
            .resources
            .get::<WaterPassState>()
            .and_then(|pass| pass.gpu.as_ref())
            .and_then(|gpu| gpu.slots.get(&slot))
            .is_some_and(|s| s.google_cutout_active && !s.commands.is_empty())
    }

    fn run(&self, render_context: &mut RenderContext, state: &RenderResources, world: &World) {
        let Some(slot) = world
            .resources
            .get::<CurrentViewSlot>()
            .and_then(|current| current.0)
        else {
            return;
        };
        let Some(gpu) = world
            .resources
            .get::<WaterPassState>()
            .and_then(|pass| pass.gpu.as_ref())
        else {
            return;
        };
        let Some(cutout_pipeline) = gpu.pipelines.cutout.as_ref() else {
            return;
        };
        let Some(slot_gpu) = gpu
            .slots
            .get(&slot)
            .filter(|s| s.google_cutout_active && !s.commands.is_empty())
        else {
            return;
        };
        let Initialized(depth_texture) = &state.depth_texture else {
            return;
        };
        let mut pass =
            render_context
                .command_encoder
                .begin_render_pass(&wgpu::RenderPassDescriptor {
                    multiview_mask: None,
                    label: Some(OSM_WATER_CUTOUT_PASS),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: depth_texture,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0),
                            store: wgpu::StoreOp::Store,
                        }),
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
        if let Some(bridge_pipe) = gpu.pipelines.bridge_stencil.as_ref() {
            draw_bridge_stencils(&mut pass, bridge_pipe, slot_gpu, gpu, true);
        }
        pass.set_pipeline(cutout_pipeline);
        pass.set_stencil_reference(1);
        for cmd in &slot_gpu.commands {
            let Some(offset) = cmd.cutout_offset else {
                continue;
            };
            let Some(tile) = gpu.tiles.get(&cmd.gpu_id) else {
                continue;
            };
            pass.set_bind_group(0, &slot_gpu.bind_group, &[offset]);
            pass.set_vertex_buffer(0, tile.vertices.slice(..));
            pass.set_index_buffer(tile.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..tile.count, 0, 0..1);
        }
    }
}

pub(super) struct OsmWaterSurfaceNode;

impl Node for OsmWaterSurfaceNode {
    fn has_active_work(&self, _resources: &RenderResources, world: &World) -> bool {
        let Some(slot) = world
            .resources
            .get::<CurrentViewSlot>()
            .and_then(|current| current.0)
        else {
            return false;
        };
        world
            .resources
            .get::<WaterPassState>()
            .and_then(|pass| pass.gpu.as_ref())
            .and_then(|gpu| gpu.slots.get(&slot))
            .is_some_and(|s| !s.commands.is_empty())
    }

    fn run(&self, render_context: &mut RenderContext, state: &RenderResources, world: &World) {
        let Some(slot) = world
            .resources
            .get::<CurrentViewSlot>()
            .and_then(|current| current.0)
        else {
            return;
        };
        let Some(gpu) = world
            .resources
            .get::<WaterPassState>()
            .and_then(|pass| pass.gpu.as_ref())
        else {
            return;
        };
        let Some(slot_gpu) = gpu.slots.get(&slot).filter(|s| !s.commands.is_empty()) else {
            return;
        };
        let (
            Initialized(render_target),
            Initialized(multisampling_texture),
            Initialized(depth_texture),
        ) = (
            &state.render_target,
            &state.multisampling_texture,
            &state.depth_texture,
        )
        else {
            return;
        };
        let has_stencil = depth_texture.texture().format().has_stencil_aspect();
        let use_cutout =
            slot_gpu.google_cutout_active && has_stencil && gpu.pipelines.surface_cutout.is_some();
        let pipeline = if use_cutout {
            gpu.pipelines
                .surface_cutout
                .as_ref()
                .unwrap_or(&gpu.pipelines.surface_esri)
        } else {
            &gpu.pipelines.surface_esri
        };

        gpu.spectrum
            .record_passes(&mut render_context.command_encoder);
        if !use_cutout && has_stencil {
            run_esri_bridge_stencil_pass(
                &mut render_context.command_encoder,
                depth_texture,
                gpu,
                slot_gpu,
            );
        }
        let env_bg = build_live_env_bg(render_context.device, gpu, world, slot);
        let mut pass = begin_surface_pass(
            &mut render_context.command_encoder,
            render_target,
            multisampling_texture.as_ref(),
            depth_texture,
        );
        pass.set_pipeline(pipeline);
        if use_cutout {
            pass.set_stencil_reference(1);
        } else if has_stencil {
            pass.set_stencil_reference(0);
        }
        pass.set_bind_group(1, env_bg.as_ref().unwrap_or(&gpu.fallback_env_bg), &[]);
        for cmd in &slot_gpu.commands {
            let Some(tile) = gpu.tiles.get(&cmd.gpu_id) else {
                continue;
            };
            pass.set_bind_group(0, &slot_gpu.bind_group, &[cmd.surface_offset]);
            pass.set_vertex_buffer(0, tile.vertices.slice(..));
            pass.set_index_buffer(tile.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..tile.count, 0, 0..1);
        }
    }
}

fn run_esri_bridge_stencil_pass(
    encoder: &mut wgpu::CommandEncoder,
    depth_texture: &Texture,
    gpu: &super::gpu::WaterPassGpu,
    slot_gpu: &super::gpu::SlotWaterGpu,
) {
    let mut pre_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        multiview_mask: None,
        label: Some("osm_water_bridge_stencil_prepass"),
        color_attachments: &[],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth_texture,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0),
                store: wgpu::StoreOp::Store,
            }),
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
    });
    if let Some(bridge_pipe) = gpu.pipelines.bridge_stencil.as_ref() {
        draw_bridge_stencils(&mut pre_pass, bridge_pipe, slot_gpu, gpu, false);
    }
}

fn draw_bridge_stencils<'a>(
    pass: &mut wgpu::RenderPass<'a>,
    bridge_pipe: &'a wgpu::RenderPipeline,
    slot_gpu: &'a super::gpu::SlotWaterGpu,
    gpu: &'a super::gpu::WaterPassGpu,
    cutout_mode: bool,
) {
    pass.set_pipeline(bridge_pipe);
    pass.set_stencil_reference(2);
    for cmd in &slot_gpu.commands {
        let Some(offset) = (if cutout_mode {
            cmd.cutout_offset
        } else {
            Some(cmd.surface_offset)
        }) else {
            continue;
        };
        let Some(tile) = gpu.tiles.get(&cmd.gpu_id) else {
            continue;
        };
        if tile.bridge_count == 0 {
            continue;
        }
        if let (Some(bv), Some(bi)) = (&tile.bridge_vertices, &tile.bridge_indices) {
            pass.set_bind_group(0, &slot_gpu.bind_group, &[offset]);
            pass.set_vertex_buffer(0, bv.slice(..));
            pass.set_index_buffer(bi.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..tile.bridge_count, 0, 0..1);
        }
    }
}

fn build_live_env_bg(
    device: &wgpu::Device,
    gpu: &super::gpu::WaterPassGpu,
    world: &World,
    slot: maplibre::headless::ViewSlotId,
) -> Option<wgpu::BindGroup> {
    let atmo_gpu = world
        .resources
        .get::<crate::atmosphere::gpu::AtmosphereState>()?
        .gpu
        .as_ref()?;
    let target = atmo_gpu.slots.get(&slot).filter(|t| t.active)?;
    Some(super::gpu::pipeline::create_env_bind_group(
        device,
        &gpu.env_layout,
        &target.uniform_buffer,
        crate::atmosphere::gpu::UNIFORM_BYTES as u64,
        &gpu.spectrum.cascade_views,
        &target.scene_pre_water_view,
        &target.terrain_depth_view,
        &atmo_gpu.luts.skyview_view,
        &atmo_gpu.noise.weather_2d_view,
        &gpu.repeat_sampler,
        &gpu.clamp_sampler,
        &gpu.depth_sampler,
    ))
}

fn begin_surface_pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    render_target: &'e wgpu::TextureView,
    multisampling_texture: Option<&'e Texture>,
    depth_texture: &'e Texture,
) -> wgpu::RenderPass<'e> {
    let has_stencil = depth_texture.texture().format().has_stencil_aspect();
    let (view, resolve_target) = match multisampling_texture {
        Some(texture) => (&**texture, Some(render_target)),
        None => (render_target, None),
    };
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        multiview_mask: None,
        label: Some(OSM_WATER_SURFACE_PASS),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            depth_slice: None,
            view,
            resolve_target,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth_texture,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: has_stencil.then_some(wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            }),
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}
