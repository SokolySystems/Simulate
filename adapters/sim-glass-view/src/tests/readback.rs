//! A display unit's picture on the CPU.
//!
//! What the program shows is for the screen alone, so [`UnitView`](sim_glass_view) offers no
//! copy of its picture. A test shows it to a camera that can be read.

use sim_core::SensorIntrinsics;
use sim_render::{
    APERTURE_COLOUR_FORMAT, CompositorPass, CompositorTarget, HeadlessGpu, OffscreenAperture,
    OverlayQuad, PinholeProjection, ViewportRect,
};

/// The tightly packed RGBA rows of `screen`, which is `size` pixels large, top first.
pub(super) fn rgba(gpu: &HeadlessGpu, screen: &wgpu::TextureView, size: [u32; 2]) -> Vec<u8> {
    let [width, height] = size;
    let intrinsics = SensorIntrinsics {
        width,
        height,
        fx: f64::from(width),
        fy: f64::from(width),
        cx: f64::from(width) / 2.0,
        cy: f64::from(height) / 2.0,
    };
    let (device, queue) = (&gpu.device, &gpu.queue);
    let projection = PinholeProjection::new(intrinsics, 1.0).expect("a camera");
    let camera = OffscreenAperture::new(device, projection).expect("a target");
    let pass = pollster::block_on(CompositorPass::new(device, APERTURE_COLOUR_FORMAT));
    let mut encoder = device.create_command_encoder(&Default::default());
    // Only frames the target, for the reader copies its depth too.
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: camera.depth_view(),
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(0.0),
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    });
    pass.expect("a compositor").encode(
        device,
        queue,
        &mut encoder,
        CompositorTarget {
            view: camera.colour_view(),
            clear: Some(wgpu::Color::BLACK),
            size_px: size,
        },
        &[OverlayQuad::vector_overlay(ViewportRect::FULL, screen)],
    );
    queue.submit([encoder.finish()]);
    let image = camera.read_blocking(device, queue).expect("it reads back");
    image.rgba8
}
