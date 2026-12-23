//! Reading a unit's picture back from the GPU, for pictures on disk and tests.

use std::sync::mpsc;

use crate::GlassViewError;

/// Bytes of one pixel.
const PIXEL_BYTES: u32 = 4;

/// A copy of a picture on its way back from the GPU.
pub struct Readback {
    buffer: wgpu::Buffer,
    size: [u32; 2],
    row_bytes: u32,
}

fn failed(detail: impl ToString) -> GlassViewError {
    GlassViewError::Readback {
        detail: detail.to_string(),
    }
}

impl Readback {
    /// Records the copy of `texture`.
    #[must_use]
    pub fn record(
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
    ) -> Self {
        let size = [texture.width(), texture.height()];
        let row_bytes =
            (size[0] * PIXEL_BYTES).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glass unit readback"),
            size: u64::from(row_bytes) * u64::from(size[1]),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row_bytes),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
        );
        Self {
            buffer,
            size,
            row_bytes,
        }
    }

    /// Waits for the copy, after its encoder was submitted, and returns the picture's
    /// tightly packed RGBA8 rows, top first.
    pub fn wait_blocking(self, device: &wgpu::Device) -> Result<Vec<u8>, GlassViewError> {
        let (sent, received) = mpsc::channel();
        let slice = self.buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |outcome| {
            // The receiver outlives the wait below.
            sent.send(outcome).ok();
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(failed)?;
        received.recv().map_err(failed)?.map_err(failed)?;
        let width = (self.size[0] * PIXEL_BYTES) as usize;
        let mapped = slice.get_mapped_range().map_err(failed)?;
        let rows = mapped
            .chunks(self.row_bytes as usize)
            .flat_map(|row| row.iter().take(width).copied())
            .collect();
        drop(mapped);
        self.buffer.unmap();
        Ok(rows)
    }
}
