//! GPU 3-cascade directional JONSWAP ocean wave spectrum baker (`240m`, `48m`, `9m` cascades).

use std::num::NonZeroU64;

use bytemuck::{Pod, Zeroable};

const SPECTRUM_SHADER: &str = include_str!("spectrum.wgsl");
const SPECTRUM_TEX_SIZE: u32 = 128;
pub(super) const CASCADE_SIZES_M: [f32; 3] = [240.0, 48.0, 9.0];
const CASCADE_AMP_SCALES: [f32; 3] = [0.42, 0.24, 0.11];

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SpectrumUniformGpu {
    params: [f32; 4],
    flags: [f32; 4],
}

/// Seamless periodic `128×128 Rgba16Float` 3-cascade JONSWAP wave height/slope/Jacobian maps.
pub(crate) struct WaterSpectrumGpu {
    pub(crate) cascade_textures: [wgpu::Texture; 3],
    pub(crate) cascade_views: [wgpu::TextureView; 3],
    pub(crate) dummy_tex: wgpu::Texture,
    pub(crate) dummy_view: wgpu::TextureView,
    pub(crate) dummy_depth_tex: wgpu::Texture,
    pub(crate) dummy_depth_view: wgpu::TextureView,
    uniform_bufs: [wgpu::Buffer; 3],
    bind_groups: [wgpu::BindGroup; 3],
    pipe: wgpu::RenderPipeline,
}

impl Drop for WaterSpectrumGpu {
    fn drop(&mut self) {
        for tex in &self.cascade_textures {
            tex.destroy();
        }
        self.dummy_tex.destroy();
        self.dummy_depth_tex.destroy();
        for buf in &self.uniform_bufs {
            buf.destroy();
        }
    }
}

impl WaterSpectrumGpu {
    /// Allocates the 3 cascade `Rgba16Float` targets, dummy fallback textures, and baking pipeline.
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let make_cascade = |label: &str| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: SPECTRUM_TEX_SIZE,
                    height: SPECTRUM_TEX_SIZE,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba16Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let t0 = make_cascade("water jonswap c0");
        let t1 = make_cascade("water jonswap c1");
        let t2 = make_cascade("water jonswap c2");
        let v0 = t0.create_view(&wgpu::TextureViewDescriptor::default());
        let v1 = t1.create_view(&wgpu::TextureViewDescriptor::default());
        let v2 = t2.create_view(&wgpu::TextureViewDescriptor::default());

        let dummy_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("water dummy env"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_view = dummy_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let dummy_depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("water dummy depth"),
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let dummy_depth_view = dummy_depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let (layout, pipe) = build_spectrum_pipeline(device);
        let [u0, u1, u2] = [
            make_spectrum_uniform_buf(device, "water spec u0"),
            make_spectrum_uniform_buf(device, "water spec u1"),
            make_spectrum_uniform_buf(device, "water spec u2"),
        ];
        let bind_groups = [
            make_spectrum_bg(device, &layout, &u0),
            make_spectrum_bg(device, &layout, &u1),
            make_spectrum_bg(device, &layout, &u2),
        ];

        Self {
            cascade_textures: [t0, t1, t2],
            cascade_views: [v0, v1, v2],
            dummy_tex,
            dummy_view,
            dummy_depth_tex,
            dummy_depth_view,
            uniform_bufs: [u0, u1, u2],
            bind_groups,
            pipe,
        }
    }

    /// Uploads current wind/time/chop uniforms for all three wave cascades.
    pub(super) fn update_uniforms(
        &self,
        queue: &wgpu::Queue,
        wind_speed_m_s: f32,
        wind_from_deg: f32,
        elapsed_s: f32,
        chop_scale: f32,
    ) {
        let w_rad = wind_from_deg.to_radians();
        for (idx, ((buf, &size_m), &amp_scale)) in self
            .uniform_bufs
            .iter()
            .zip(CASCADE_SIZES_M.iter())
            .zip(CASCADE_AMP_SCALES.iter())
            .enumerate()
        {
            let u = SpectrumUniformGpu {
                params: [wind_speed_m_s, w_rad, elapsed_s, size_m],
                flags: [chop_scale, amp_scale, idx as f32, 0.0],
            };
            queue.write_buffer(buf, 0, bytemuck::bytes_of(&u));
        }
    }

    /// Renders all 3 seamless JONSWAP wave cascades (`128×128 Rgba16Float`).
    pub(super) fn record_passes(&self, encoder: &mut wgpu::CommandEncoder) {
        for (view, bg) in self.cascade_views.iter().zip(self.bind_groups.iter()) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("water_jonswap_cascade"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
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
            pass.set_pipeline(&self.pipe);
            pass.set_bind_group(0, bg, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

fn build_spectrum_pipeline(device: &wgpu::Device) -> (wgpu::BindGroupLayout, wgpu::RenderPipeline) {
    let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("water spectrum"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: NonZeroU64::new(32),
            },
            count: None,
        }],
    });
    let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("water spectrum"),
        bind_group_layouts: &[Some(&layout)],
        immediate_size: 0,
    });
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("water spectrum"),
        source: wgpu::ShaderSource::Wgsl(SPECTRUM_SHADER.into()),
    });
    let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("water spectrum"),
        layout: Some(&pl),
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: Default::default(),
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
    });
    (layout, pipe)
}

fn make_spectrum_uniform_buf(device: &wgpu::Device, label: &str) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: 32,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn make_spectrum_bg(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    buf: &wgpu::Buffer,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("water spec bg"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: buf,
                offset: 0,
                size: NonZeroU64::new(32),
            }),
        }],
    })
}
