//! Draw-graph node issuing OGC 3D Tiles draws into the active OTW view slot.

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

use super::GOOGLE_3DTILES_PASS;
use super::gpu::Tiles3dPassState;
use crate::water::WaterCutoutSlots;

pub(super) struct Google3dTilesNode;

impl Node for Google3dTilesNode {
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
            .get::<Tiles3dPassState>()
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
            .get::<Tiles3dPassState>()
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

        let cutout_active = world
            .resources
            .get::<WaterCutoutSlots>()
            .and_then(|cutouts| cutouts.active.get(&slot).copied())
            .unwrap_or(false)
            && depth_texture.texture().format().has_stencil_aspect();

        let mut pass = begin_pass(
            &mut render_context.command_encoder,
            render_target,
            multisampling_texture.as_ref(),
            depth_texture,
            cutout_active,
        );
        pass.set_pipeline(&gpu.pipeline);
        if depth_texture.texture().format().has_stencil_aspect() {
            pass.set_stencil_reference(0);
        }
        for cmd in &slot_gpu.commands {
            let Some(prim) = gpu
                .tiles
                .get(&cmd.gpu_id)
                .and_then(|prims| prims.get(cmd.prim_idx))
            else {
                continue;
            };
            pass.set_bind_group(0, &slot_gpu.bind_group, &[cmd.offset]);
            pass.set_bind_group(1, &prim.bind_group, &[]);
            pass.set_vertex_buffer(0, prim.vertices.slice(..));
            pass.set_index_buffer(prim.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..prim.count, 0, 0..1);
        }
    }
}

fn begin_pass<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    render_target: &'e wgpu::TextureView,
    multisampling_texture: Option<&'e Texture>,
    depth_texture: &'e Texture,
    cutout_active: bool,
) -> wgpu::RenderPass<'e> {
    let has_stencil = depth_texture.texture().format().has_stencil_aspect();
    let (view, resolve_target) = match multisampling_texture {
        Some(texture) => (&**texture, Some(render_target)),
        None => (render_target, None),
    };
    // `SCENE_3D_PASS` draws coarse AWS Terrarium DEM (`+3..+20 m` coastal/water height bias around
    // harbors such as NY Belt Pkwy). When `OSM_WATER_CUTOUT_PASS` already cleared depth to `0.0`
    // and stamped `+1.35 m` MSL water polygons with `stencil = 1`, load depth & stencil so flat
    // sea-level photogrammetry fails depth (`stencil` stays `1`) while bridges, towers, and ships
    // pass and clear `stencil` to `0`. Otherwise clear depth to `0.0` here.
    let depth_ops = wgpu::Operations {
        load: if cutout_active {
            wgpu::LoadOp::Load
        } else {
            wgpu::LoadOp::Clear(0.0)
        },
        store: wgpu::StoreOp::Store,
    };
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        multiview_mask: None,
        label: Some(GOOGLE_3DTILES_PASS),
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
            depth_ops: Some(depth_ops),
            stencil_ops: has_stencil.then_some(wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            }),
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}
