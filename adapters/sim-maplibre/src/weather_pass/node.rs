//! Draw-graph node issuing volumetric clouds, precipitation streaks, and cockpit weather overlays.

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

use super::WEATHER_SCENE_PASS;
use super::gpu::WeatherPassState;

pub(super) struct WeatherPassNode;

impl Node for WeatherPassNode {
    fn run(&self, render_context: &mut RenderContext, state: &RenderResources, world: &World) {
        let Some(slot) = world.resources.get::<CurrentViewSlot>().and_then(|c| c.0) else {
            return;
        };
        let Some(gpu) = world
            .resources
            .get::<WeatherPassState>()
            .and_then(|s| s.gpu.as_ref())
        else {
            return;
        };
        let Some(slot_gpu) = gpu.slots.get(&slot).filter(|s| s.active) else {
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
        let mut pass = begin_pass(
            &mut render_context.command_encoder,
            render_target,
            multisampling_texture.as_ref(),
            depth_texture,
        );
        pass.set_bind_group(0, &slot_gpu.bind_group, &[]);
        if slot_gpu.cloud_instances > 0 {
            pass.set_pipeline(&gpu.cloud_pipeline);
            pass.set_vertex_buffer(0, gpu.cloud_vbo.slice(..));
            pass.set_index_buffer(gpu.cloud_ibo.slice(..), wgpu::IndexFormat::Uint16);
            pass.draw_indexed(0..gpu.cloud_indices, 0, 0..slot_gpu.cloud_instances);
        }
        if slot_gpu.precip_instances > 0 {
            pass.set_pipeline(&gpu.precip_pipeline);
            pass.draw(0..6, 0..slot_gpu.precip_instances);
        }
        pass.set_pipeline(&gpu.screen_pipeline);
        pass.draw(0..3, 0..1);
    }
}

fn begin_pass<'e>(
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
    let keep_depth = wgpu::Operations {
        load: wgpu::LoadOp::Load,
        store: wgpu::StoreOp::Store,
    };
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        multiview_mask: None,
        label: Some(WEATHER_SCENE_PASS),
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
            depth_ops: Some(keep_depth),
            stencil_ops: has_stencil.then_some(wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            }),
        }),
        timestamp_writes: None,
        occlusion_query_set: None,
    })
}
