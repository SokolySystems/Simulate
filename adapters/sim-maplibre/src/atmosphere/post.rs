//! Unified HDR post-processing: bilateral cloud combine, god rays, precipitation streaks,
//! 5-level Dual-Kawase bloom, and AgX filmic tonemapping into the OTW target.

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
    WEATHER_POST_PASS,
    gpu::{AtmosphereGpu, AtmosphereState, SlotAtmosphereTargets, UNIFORM_BYTES},
};

mod pipelines;
pub(crate) use pipelines::PostPassPipelines;

#[derive(Default)]
pub(crate) struct PostPassState {
    pub(crate) pipelines: Option<PostPassPipelines>,
}

pub(crate) fn ensure_pipelines(
    world: &mut World,
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    samples: Msaa,
) -> bool {
    let Some(state) = world.resources.get_mut::<PostPassState>() else {
        return false;
    };
    if state.pipelines.is_none() {
        state.pipelines = Some(PostPassPipelines::new(device, format, samples.samples));
    }
    true
}

pub(crate) fn update_bloom_params(
    world: &World,
    queue: &wgpu::Queue,
    size_px: [u32; 2],
    bloom_sizes: &[[u32; 2]; 5],
) {
    if let Some(pipes) = world
        .resources
        .get::<PostPassState>()
        .and_then(|s| s.pipelines.as_ref())
    {
        pipes.update_bloom_params(queue, size_px, bloom_sizes);
    }
}

pub(crate) struct WeatherPostNode;

impl Node for WeatherPostNode {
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
            .get::<PostPassState>()
            .and_then(|s| s.pipelines.as_ref())
        else {
            return;
        };
        let Some(target) = gpu.slots.get(&slot).filter(|t| t.active) else {
            return;
        };
        let (Initialized(render_target), Initialized(multisampling_texture)) =
            (&state.render_target, &state.multisampling_texture)
        else {
            return;
        };

        let device = render_context.device;
        let encoder = &mut render_context.command_encoder;
        let combine_bg =
            create_combine_bg(&pipes.combine_layout, device, gpu, target, render_target);
        run_clear_pass(
            encoder,
            "atmo_hdr_combine",
            &pipes.combine_pipe,
            &combine_bg,
            &target.hdr_scene_view,
        );

        run_bloom_chain(device, encoder, pipes, gpu, target);

        let Some(bloom_top) = target.bloom_views.first() else {
            return;
        };
        let tonemap_bg = create_tonemap_bg(&pipes.tonemap_layout, device, gpu, target, bloom_top);
        run_final_tonemap(
            encoder,
            WEATHER_POST_PASS,
            &pipes.tonemap_pipe,
            &tonemap_bg,
            render_target,
            multisampling_texture.as_ref(),
        );
    }
}

fn run_bloom_chain(
    device: &wgpu::Device,
    encoder: &mut wgpu::CommandEncoder,
    pipes: &PostPassPipelines,
    gpu: &AtmosphereGpu,
    target: &SlotAtmosphereTargets,
) {
    let [v0, v1, v2, v3, v4] = &target.bloom_views;
    let [b0, b1, b2, b3, b4, b5, b6, b7, b8] = &pipes.bloom_param_bufs;

    let bg0 = bloom_bg(
        &pipes.bloom_layout,
        device,
        &target.hdr_scene_view,
        &gpu.clamp_sampler,
        b0,
    );
    run_clear_pass(
        encoder,
        "atmo_bloom_pre",
        &pipes.bloom_prefilter_pipe,
        &bg0,
        v0,
    );

    for (src, dst, buf) in [(v0, v1, b1), (v1, v2, b2), (v2, v3, b3), (v3, v4, b4)] {
        let bg = bloom_bg(&pipes.bloom_layout, device, src, &gpu.clamp_sampler, buf);
        run_clear_pass(encoder, "atmo_bloom_down", &pipes.bloom_down_pipe, &bg, dst);
    }
    for (src, dst, buf) in [(v4, v3, b5), (v3, v2, b6), (v2, v1, b7), (v1, v0, b8)] {
        let bg = bloom_bg(&pipes.bloom_layout, device, src, &gpu.clamp_sampler, buf);
        run_additive_pass(encoder, "atmo_bloom_up", &pipes.bloom_up_pipe, &bg, dst);
    }
}

fn run_clear_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    pipe: &wgpu::RenderPipeline,
    bg: &wgpu::BindGroup,
    dst: &wgpu::TextureView,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: dst,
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

fn run_additive_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    pipe: &wgpu::RenderPipeline,
    bg: &wgpu::BindGroup,
    dst: &wgpu::TextureView,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: dst,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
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

fn run_final_tonemap(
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

fn bloom_bg(
    layout: &wgpu::BindGroupLayout,
    device: &wgpu::Device,
    src_view: &wgpu::TextureView,
    sampler: &wgpu::Sampler,
    params_buf: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("atmo bloom bg"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(src_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: params_buf,
                    offset: 0,
                    size: NonZeroU64::new(16),
                }),
            },
        ],
    })
}

fn create_combine_bg(
    layout: &wgpu::BindGroupLayout,
    device: &wgpu::Device,
    gpu: &AtmosphereGpu,
    target: &SlotAtmosphereTargets,
    render_target: &wgpu::TextureView,
) -> wgpu::BindGroup {
    let cloud_idx = target.history_write_idx % 2;
    let cloud_view = target
        .clouds_history_views
        .get(cloud_idx)
        .unwrap_or(&target.clouds_raw_view);
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("atmo combine bg"),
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
                resource: wgpu::BindingResource::TextureView(cloud_view),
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
                resource: wgpu::BindingResource::TextureView(&gpu.luts.transmittance_view),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: wgpu::BindingResource::Sampler(&gpu.clamp_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: wgpu::BindingResource::Sampler(&gpu.depth_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: wgpu::BindingResource::TextureView(&target.scene_pre_water_view),
            },
        ],
    })
}

fn create_tonemap_bg(
    layout: &wgpu::BindGroupLayout,
    device: &wgpu::Device,
    gpu: &AtmosphereGpu,
    target: &SlotAtmosphereTargets,
    bloom_view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("atmo tonemap bg"),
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
                resource: wgpu::BindingResource::TextureView(&target.hdr_scene_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(bloom_view),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(&gpu.clamp_sampler),
            },
        ],
    })
}
