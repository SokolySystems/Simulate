//! Why a display unit's frame could not be drawn.

use sim_indicate::PanelError;
use sim_render::RenderError;

/// Why a display unit's frame could not be drawn.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum GlassViewError {
    /// A scene could not be turned into triangles.
    #[error("a display unit's scene could not be tessellated")]
    Scene(#[source] PanelError),
    /// The GPU refused a pipeline, a texture or a buffer.
    #[error("the GPU refused a display unit's frame")]
    Render(#[from] RenderError),
    /// The frame has no area.
    #[error("a display unit's frame is {width}x{height} pixels")]
    EmptyFrame {
        /// Width, pixels.
        width: u32,
        /// Height, pixels.
        height: u32,
    },
    /// The unit's picture could not be read back from the GPU.
    #[error("reading a display unit's picture back failed: {detail}")]
    Readback {
        /// What went wrong.
        detail: String,
    },
}
