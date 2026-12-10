//! Hillaire sky, sun/moon/stars, terrain self-shadowing, and aerial perspective draw node.

use std::num::NonZeroU64;

use maplibre::{
    render::{
        RenderResources,
        eventually::Eventually::Initialized,
        eye_covering::CurrentViewSlot,
        graph::{Node, RenderContext},
        resource::Texture,
        settings::Msaa,
    },
    tcs::world::World,
};

use super::{
    ATMOSPHERE_SKY_PASS,
    gpu::{AtmosphereGpu, AtmosphereState, UNIFORM_BYTES},
};

mod pipelines;
pub(crate) use pipelines::{SkyPassPipelines, build_fullscreen_pipe};

#[derive(Default)]
pub(crate) struct SkyPassState {
    pub(crate) pipelines: Option<SkyPassPipelines>,
}

pub(crate) fn ensure_pipelines(
    world: &mut World,
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    samples: Msaa,
) {
    let Some(state) = world.resources.get_mut::<SkyPassState>() else {
        return;
    };
    if state.pipelines.is_none() {
        state.pipelines = Some(SkyPassPipelines::new(device, format, samples.samples));
    }
}

pub(crate) struct AtmosphereSkyNode;

impl Node for AtmosphereSkyNode {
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
            .is_some_and(|t| t.active)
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
        let Some(pipes) = world
            .resources
            .get::<SkyPassState>()
            .and_then(|s| s.pipelines.as_ref())
        else {
            return;
        };
        let Some(target) = gpu.slots.get(&slot).filter(|t| t.active) else {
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

        let device = render_context.device;
        let encoder = &mut render_context.command_encoder;
        gpu.luts.record_passes(
            device,
            encoder,
            &target.uniform_buffer,
            UNIFORM_BYTES as u64,
            &gpu.clamp_sampler,
            target.weather.haze_density,
            target.planet_radius_m,
        );
        pipes.resolve_depth(
            device,
            encoder,
            depth_texture.texture(),
            &target.terrain_depth_view,
        );

        let sky_bg = create_sky_bind_group(&pipes.sky_layout, device, gpu, target, render_target);
        run_hdr_sky_pass(
            encoder,
            &pipes.sky_pipe,
            &sky_bg,
            &target.scene_pre_water_view,
        );

        let blit_bg = create_blit_bind_group(&pipes.blit_layout, device, gpu, target);
        run_blit_to_target(
            encoder,
            ATMOSPHERE_SKY_PASS,
            &pipes.blit_pipe,
            &blit_bg,
            render_target,
            multisampling_texture.as_ref(),
        );
    }
}

fn create_blit_bind_group(
    layout: &wgpu::BindGroupLayout,
    device: &wgpu::Device,
    gpu: &AtmosphereGpu,
    target: &super::gpu::SlotAtmosphereTargets,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("atmo blit srgb"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&target.scene_pre_water_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&gpu.clamp_sampler),
            },
        ],
    })
}

fn create_sky_bind_group(
    layout: &wgpu::BindGroupLayout,
    device: &wgpu::Device,
    gpu: &AtmosphereGpu,
    target: &super::gpu::SlotAtmosphereTargets,
    render_target: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("atmo sky terrain bg"),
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
                resource: wgpu::BindingResource::TextureView(render_target),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&target.terrain_depth_view),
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
                resource: wgpu::BindingResource::Sampler(&gpu.clamp_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::Sampler(&gpu.skyview_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: wgpu::BindingResource::Sampler(&gpu.repeat_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: wgpu::BindingResource::Sampler(&gpu.depth_sampler),
            },
        ],
    })
}

fn run_hdr_sky_pass(
    encoder: &mut wgpu::CommandEncoder,
    pipe: &wgpu::RenderPipeline,
    bg: &wgpu::BindGroup,
    target_view: &wgpu::TextureView,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("atmo_sky_terrain_hdr"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target_view,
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
    pass.set_bind_group(0, bg, &[]);
    pass.draw(0..3, 0..1);
}

fn run_blit_to_target(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    pipe: &wgpu::RenderPipeline,
    bg: &wgpu::BindGroup,
    render_target: &wgpu::TextureView,
    multisampling_texture: Option<&Texture>,
) {
    let (view, resolve_target) = match multisampling_texture {
        Some(tex) => (&**tex, Some(render_target)),
        None => (render_target, None),
    };
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target,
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
    pass.set_bind_group(0, bg, &[]);
    pass.draw(0..3, 0..1);
}
