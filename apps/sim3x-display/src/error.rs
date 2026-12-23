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
    /// There is no folder for pictures of the screen.
    #[error("no folder for pictures of the screen at {folder}", folder = folder.display())]
    Folder {
        /// Where it was to be.
        folder: PathBuf,
        /// What the system says.
        source: std::io::Error,
    },
    /// A picture of the screen could not be written.
    #[error("no picture of the screen at {path}", path = path.display())]
    Picture {
        /// Where it was to be.
        path: PathBuf,
        /// What went wrong.
        source: image::ImageError,
    },
    /// The system has no windows to give.
    #[error("no event loop")]
    EventLoop(#[from] winit::error::EventLoopError),
    /// The window could not be opened.
    #[error("no window")]
    Window(#[from] winit::error::OsError),
}
