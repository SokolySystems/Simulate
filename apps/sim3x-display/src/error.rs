//! Why the display could not be shown.

use std::path::PathBuf;

/// Why the display could not be shown.
#[derive(Debug, thiserror::Error)]
pub enum DisplayError {
    /// The lettering could not be read, or a scene was too large.
    #[error("the display could not be drawn")]
    Glass(#[from] sim_glass::GlassError),
    /// The frame could not be drawn by the graphics processor.
    #[error("the frame could not be put on the screen")]
    View(#[from] sim_glass_view::GlassViewError),
    /// There is no usable graphics processor.
    #[error("no graphics processor")]
    Gpu(#[from] sim_render::RenderError),
    /// A picture could not be written.
    #[error("could not write {path}")]
    Picture {
        /// The file.
        path: PathBuf,
        /// Why.
        #[source]
        source: image::ImageError,
    },
}
