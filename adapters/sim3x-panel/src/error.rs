//! Why the panel was not drawn.

use sim_glass::GlassError;
use sim_glass_view::GlassViewError;

/// Why the panel was not drawn.
#[derive(Debug, thiserror::Error)]
pub enum PanelError {
    /// The display or the face could not compose its picture.
    #[error("composing the glass panel failed")]
    Compose(#[from] GlassError),
    /// The picture could not be drawn.
    #[error("drawing the glass panel failed")]
    Draw(#[from] GlassViewError),
}

/// What went wrong, and in what.
pub(crate) fn reasons(error: &dyn std::error::Error) -> String {
    std::iter::successors(Some(error), |error| error.source())
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(": ")
}
