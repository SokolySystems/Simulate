//! Hillaire (2020) Transmittance, Multi-Scattering, and Sky-View LUT textures and pipelines.

use std::{
    num::NonZeroU64,
    sync::atomic::{AtomicU64, Ordering},
};

const LUT_SHADER: &str = include_str!("luts.wgsl");

const TRANSMITTANCE_SIZE: [u32; 2] = [256, 64];
const MULTISCATTER_SIZE: [u32; 2] = [32, 32];
const SKYVIEW_SIZE: [u32; 2] = [192, 108];

/// Cached GPU resources for the three Hillaire (2020) atmosphere lookup tables.
pub(crate) struct AtmosphereLuts {
    pub(crate) transmittance: wgpu::Texture,
    pub(crate) transmittance_view: wgpu::TextureView,
    pub(crate) multiscatter: wgpu::Texture,
    pub(crate) multiscatter_view: wgpu::TextureView,
    pub(crate) skyview: wgpu::Texture,
    pub(crate) skyview_view: wgpu::TextureView,
    dummy_view: wgpu::TextureView,
    dummy_tex: wgpu::Texture,
    layout: wgpu::BindGroupLayout,
    transmittance_pipe: wgpu::RenderPipeline,
    multiscatter_pipe: wgpu::RenderPipeline,
    skyview_pipe: wgpu::RenderPipeline,
    cached_static_key: AtomicU64,
}

impl Drop for AtmosphereLuts {
    fn drop(&mut self) {
        self.transmittance.destroy();
        self.multiscatter.destroy();
        self.skyview.destroy();
        self.dummy_tex.destroy();
    }
}

impl AtmosphereLuts {
    /// Allocates the three `Rgba16Float` LUT textures and compiles their fullscreen pipelines.
    pub(crate) fn new(device: &wgpu::Device, uniform_bytes: u64) -> Self {
        let transmittance = make_lut_tex(device, "atmo transmittance lut", TRANSMITTANCE_SIZE);
        let multiscatter = make_lut_tex(device, "atmo multiscatter lut", MULTISCATTER_SIZE);
        let skyview = make_lut_tex(device, "atmo skyview lut", SKYVIEW_SIZE);
        let dummy_tex = make_lut_tex(device, "atmo lut dummy", [1, 1]);

        let transmittance_view = transmittance.create_view(&wgpu::TextureViewDescriptor::default());
        let multiscatter_view = multiscatter.create_view(&wgpu::TextureViewDescriptor::default());
        let skyview_view = skyview.create_view(&wgpu::TextureViewDescriptor::default());
        let dummy_view = dummy_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let layout = create_lut_bind_group_layout(device, uniform_bytes);
        let pipe_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("atmosphere lut layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("atmosphere luts"),
            source: wgpu::ShaderSource::Wgsl(LUT_SHADER.into()),
        });
        let transmittance_pipe = build_lut_pipe(device, &pipe_layout, &module, "fs_transmittance");
        let multiscatter_pipe = build_lut_pipe(device, &pipe_layout, &module, "fs_multiscatter");
        let skyview_pipe = build_lut_pipe(device, &pipe_layout, &module, "fs_skyview");

        Self {
            transmittance,
            transmittance_view,
            multiscatter,
            multiscatter_view,
            skyview,
            skyview_view,
            dummy_view,
            dummy_tex,
            layout,
            transmittance_pipe,
            multiscatter_pipe,
            skyview_pipe,
            cached_static_key: AtomicU64::new(u64::MAX),
        }
    }

    /// Recomputes Transmittance/Multi-Scattering when turbidity or body radius changes, and
    /// updates SkyViewLUT for the current observer altitude and solar elevation.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn record_passes(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        uniform_buffer: &wgpu::Buffer,
        uniform_bytes: u64,
        clamp_sampler: &wgpu::Sampler,
        haze_density: f32,
        planet_radius_m: f32,
    ) {
        let haze_q = u64::from((haze_density.clamp(0.0, 1.0) * 100.0).round() as u32);
        let rad_q = u64::from(planet_radius_m.max(1000.0).round() as u32);
        let static_key = (haze_q << 32) | rad_q;
        if self.cached_static_key.load(Ordering::Relaxed) != static_key {
            let bg_tr = self.bind_group(
                device,
                uniform_buffer,
                uniform_bytes,
                &self.dummy_view,
                &self.dummy_view,
                clamp_sampler,
            );
            run_lut_pass(
                encoder,
                "atmo_transmittance_lut",
                &self.transmittance_view,
                &self.transmittance_pipe,
                &bg_tr,
            );
            let bg_ms = self.bind_group(
                device,
                uniform_buffer,
                uniform_bytes,
                &self.transmittance_view,
                &self.dummy_view,
                clamp_sampler,
            );
            run_lut_pass(
                encoder,
                "atmo_multiscatter_lut",
                &self.multiscatter_view,
                &self.multiscatter_pipe,
                &bg_ms,
            );
            self.cached_static_key.store(static_key, Ordering::Relaxed);
        }

        let bg_sv = self.bind_group(
            device,
            uniform_buffer,
            uniform_bytes,
            &self.transmittance_view,
            &self.multiscatter_view,
            clamp_sampler,
        );
        run_lut_pass(
            encoder,
            "atmo_skyview_lut",
            &self.skyview_view,
            &self.skyview_pipe,
            &bg_sv,
        );
    }

    fn bind_group(
        &self,
        device: &wgpu::Device,
        uniform_buffer: &wgpu::Buffer,
        uniform_bytes: u64,
        tr_view: &wgpu::TextureView,
        ms_view: &wgpu::TextureView,
        clamp_sampler: &wgpu::Sampler,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("atmosphere lut bg"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                        buffer: uniform_buffer,
                        offset: 0,
                        size: NonZeroU64::new(uniform_bytes),
                    }),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(tr_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(ms_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(clamp_sampler),
                },
            ],
        })
    }
}

fn make_lut_tex(device: &wgpu::Device, label: &str, [w, h]: [u32; 2]) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba16Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    })
}

fn create_lut_bind_group_layout(
    device: &wgpu::Device,
    uniform_bytes: u64,
) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("atmosphere lut bg layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: NonZeroU64::new(uniform_bytes),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
        ],
    })
}

fn build_lut_pipe(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    fs_entry: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(fs_entry),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some("vs_fullscreen"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(fs_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: wgpu::TextureFormat::Rgba16Float,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    })
}

fn run_lut_pass(
    encoder: &mut wgpu::CommandEncoder,
    label: &str,
    target_view: &wgpu::TextureView,
    pipeline: &wgpu::RenderPipeline,
    bind_group: &wgpu::BindGroup,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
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
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, bind_group, &[]);
    pass.draw(0..3, 0..1);
}
