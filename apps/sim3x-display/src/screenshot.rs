//! Pictures of the screen that the crew saves by holding `MENU`.

use std::path::{Path, PathBuf};

use sim_core::SensorIntrinsics;
use sim_render::{
    APERTURE_COLOUR_FORMAT, CompositorPass, CompositorTarget, OffscreenAperture, OverlayQuad,
    PinholeProjection, ViewportRect,
};
use sim3x_panel::Panel;
use tracing::{info, warn};

use crate::error::DisplayError;

type Gpu<'a> = (&'a wgpu::Device, &'a wgpu::Queue);

/// Saves the screen of `panel` as it was last drawn to a file in `folder`, if the crew asked
/// for that, and has the display say so once it is there.
pub(crate) fn serve_blocking(panel: &mut Panel, gpu: Gpu<'_>, folder: &Path) {
    if !panel.take_screenshot_request() {
        return;
    }
    let (screen, size) = panel.screen();
    match save_blocking(gpu, screen, size, folder) {
        Ok(path) => {
            info!(path = %path.display(), "saved a picture of the screen");
            panel.screenshot_saved();
        }
        Err(error) => {
            let error = &error as &dyn std::error::Error;
            warn!(error, "no picture of the screen is saved");
        }
    }
}

/// Writes `screen` to the first free number in `folder`.
fn save_blocking(
    gpu: Gpu<'_>,
    screen: &wgpu::TextureView,
    size: [u32; 2],
    folder: &Path,
) -> Result<PathBuf, DisplayError> {
    std::fs::create_dir_all(folder).map_err(|source| DisplayError::Folder {
        folder: folder.to_owned(),
        source,
    })?;
    let mut paths = (1_u32..).map(|number| folder.join(format!("screenshot-{number:04}.png")));
    let path = paths.find(|path| !path.exists()).unwrap_or_default();
    let rows = pixels_blocking(gpu, screen, size)?;
    let [width, height] = size;
    let kind = image::ColorType::Rgba8;
    image::save_buffer(&path, &rows, width, height, kind).map_err(|source| {
        DisplayError::Picture {
            path: path.clone(),
            source,
        }
    })?;
    Ok(path)
}

/// The tightly packed RGBA rows of `screen`, which is `size` pixels large, top first. What
/// the graphics processor shows cannot be read itself, so it is shown to a camera that can.
pub(crate) fn pixels_blocking(
    (device, queue): Gpu<'_>,
    screen: &wgpu::TextureView,
    size: [u32; 2],
) -> Result<Vec<u8>, DisplayError> {
    let [width, height] = size;
    let intrinsics = SensorIntrinsics {
        width,
        height,
        fx: f64::from(width),
        fy: f64::from(width),
        cx: f64::from(width) / 2.0,
        cy: f64::from(height) / 2.0,
    };
    let camera = OffscreenAperture::new(device, PinholeProjection::new(intrinsics, 1.0)?)?;
    let pass = pollster::block_on(CompositorPass::new(device, APERTURE_COLOUR_FORMAT))?;
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("picture of the screen"),
    });
    // The camera copies its depth too, which nothing else here gives a value.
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
    pass.encode(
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
    Ok(camera.read_blocking(device, queue)?.rgba8)
}
