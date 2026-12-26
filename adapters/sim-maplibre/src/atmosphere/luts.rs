//! Hillaire (2020) Transmittance, Multi-Scattering, and Sky-View LUT textures and pipelines.

use std::{cell::Cell, num::NonZeroU64};

use super::gpu::AtmosphereUniformGpu;

const LUT_SHADER: &str = concat!(include_str!("uniform.wgsl"), include_str!("luts.wgsl"));

const TRANSMITTANCE_SIZE: [u32; 2] = [256, 64];
/// The width covers the cosine of the solar zenith angle. In twilight the light halves with every
/// degree or so of the sun, and a table of 32 columns, 3.6 degrees apart near the horizon,
/// gave more than twice the light at 4 degrees below it.
const MULTISCATTER_SIZE: [u32; 2] = [128, 32];
const SKYVIEW_SIZE: [u32; 2] = [192, 108];

/// Every varying input read by fs_skyview and its optical helpers, taken
/// from the actual packed uniform. Camera heading and time do not enter it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct SkyInputs {
    height: u32,
    radius: u32,
    haze: u32,
    sun: [u32; 4],
}

impl From<&AtmosphereUniformGpu> for SkyInputs {
    fn from(uniform: &AtmosphereUniformGpu) -> Self {
        let [height, radius, ..] = uniform.observer_and_time;
        let [_, haze, ..] = uniform.weather_params;
        Self {
            height: height.to_bits(),
            radius: radius.to_bits(),
            haze: haze.to_bits(),
            sun: uniform.sun_dir_and_vis.map(f32::to_bits),
        }
    }
}

impl SkyInputs {
    // Preserve the existing update cadence of the expensive source tables.
    // SkyView additionally depends on the unrounded haze and radius.
    fn source_key(self) -> (u32, u32) {
        let haze = f32::from_bits(self.haze).clamp(0.0, 1.0);
        let radius = f32::from_bits(self.radius).max(1000.0);
        ((haze * 100.0).round() as u32, radius.round() as u32)
    }
}

#[derive(Default)]
struct Residency {
    sources: Cell<Option<(u32, u32)>>,
    generation: Cell<u64>,
    sky: Cell<Option<(SkyInputs, u64)>>,
}

impl Residency {
    fn sources_recorded(&self, inputs: SkyInputs) {
        self.sources.set(Some(inputs.source_key()));
        self.generation.set(self.generation.get().wrapping_add(1));
    }

    fn record_sky(&self, inputs: SkyInputs, draw: impl FnOnce()) {
        let key = (inputs, self.generation.get());
        if self.sky.get() != Some(key) {
            draw();
            self.sky.set(Some(key));
        }
    }
}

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
    residency: Residency,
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
            residency: Residency::default(),
        }
    }

    /// Recomputes Transmittance/Multi-Scattering when turbidity or body radius changes, and
    /// updates SkyViewLUT for the current observer altitude and solar elevation.
    pub(super) fn record_passes(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        target: &super::gpu::SlotAtmosphereTargets,
        clamp_sampler: &wgpu::Sampler,
    ) {
        let uniform_buffer = &target.uniform_buffer;
        let uniform_bytes = super::gpu::UNIFORM_BYTES as u64;
        let inputs = target.sky_inputs;
        if self.residency.sources.get() != Some(inputs.source_key()) {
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
            self.residency.sources_recorded(inputs);
        }

        self.residency.record_sky(inputs, || {
            let bg_sv = target.bindings.skyview.get_or_init(|| {
                self.bind_group(
                    device,
                    uniform_buffer,
                    uniform_bytes,
                    &self.transmittance_view,
                    &self.multiscatter_view,
                    clamp_sampler,
                )
            });
            run_lut_pass(
                encoder,
                "atmo_skyview_lut",
                &self.skyview_view,
                &self.skyview_pipe,
                bg_sv,
            );
        });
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

#[cfg(test)]
mod tests {
    use super::*;
    use bytemuck::Zeroable;

    /// Between two columns the table is read in a straight line, but twilight falls off
    /// exponentially, by half with each degree or so.
    #[test]
    fn multiscatter_columns_are_finer_than_a_degree_at_the_horizon() {
        let column_deg = (2.0 / f64::from(MULTISCATTER_SIZE[0])).asin().to_degrees();
        assert!(column_deg < 1.0, "{column_deg}");
    }

    #[test]
    fn skyview_tracks_packed_eye_sun_and_source_generation() {
        let cache = Residency::default();
        let mut u = AtmosphereUniformGpu {
            observer_and_time: [18.0, 6_371_000.0, 13.0, 0.5],
            sun_dir_and_vis: [0.2, 0.5, 0.3, 1.0],
            weather_params: [0.0, 0.25, 0.01, 0.0],
            ..AtmosphereUniformGpu::zeroed()
        };
        let a = SkyInputs::from(&u);
        cache.sources_recorded(a);
        let draws = Cell::new(0_u32);
        let draw = || draws.set(draws.get().wrapping_add(1));
        cache.record_sky(a, draw);
        u.observer_and_time = [18.0, 6_371_000.0, 55.0, 0.6];
        cache.record_sky(SkyInputs::from(&u), draw);
        assert_eq!(draws.get(), 1);
        for change in [
            SkyInputs {
                height: 18_f32.next_up().to_bits(),
                ..a
            },
            SkyInputs {
                radius: 6_371_001_f32.to_bits(),
                ..a
            },
            SkyInputs {
                haze: 0.25_f32.next_up().to_bits(),
                ..a
            },
            SkyInputs {
                sun: [0.5, 0.2, 0.3, 1.0].map(f32::to_bits),
                ..a
            },
            SkyInputs {
                sun: [0.2, 0.5, 0.3, 0.5].map(f32::to_bits),
                ..a
            },
        ] {
            let before = draws.get();
            cache.record_sky(change, draw);
            cache.record_sky(change, draw);
            cache.record_sky(a, draw);
            assert_eq!(draws.get(), before + 2);
        }
        let before = draws.get();
        cache.sources_recorded(a);
        cache.record_sky(a, draw);
        assert_eq!(draws.get(), before + 1);
    }
}
