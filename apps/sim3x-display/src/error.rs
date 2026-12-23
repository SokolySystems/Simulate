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
    /// The panel could not be made.
    #[error("there is no panel to show")]
    Panel(#[from] sim3x_panel::PanelError),
    /// The graphics processor cannot be used.
    #[error("the graphics processor cannot be used")]
    Gpu(#[from] sim_render::RenderError),
    /// The map engine could not be started.
    #[error("the map engine could not be started")]
    MapEngine(#[from] sim_maplibre::MapAdapterError),
    /// The maps could not be made.
    #[error("the maps could not be made")]
    Maps(#[from] sim_glass_maps::GlassMapError),
    /// The link to a simulator cannot be prepared.
    #[error("the link to a simulator cannot be prepared")]
    Link(#[from] sim_glass_link::LinkError),
    /// The system has no windows to give.
    #[error("no event loop")]
    EventLoop(#[from] winit::error::EventLoopError),
    /// The window could not be opened.
    #[error("no window")]
    Window(#[from] winit::error::OsError),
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
