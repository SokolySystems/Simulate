//! Why a panel could not be drawn.

use indicate_instrument_glyphs::typeface::TypefaceError;
use indicate_instrument_scene::SceneError;

/// Why a panel could not be drawn.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
#[non_exhaustive]
pub enum GlassError {
    /// A drawing command did not fit the scene or was not finite.
    #[error("the scene refused a drawing command: {0:?}")]
    Scene(SceneError),
    /// An embedded face could not be read, or lacks a character.
    #[error("the face refused a text run: {0}")]
    Face(#[from] TypefaceError),
    /// The assembled scene is larger than a backend accepts.
    #[error("the scene needs {bytes} bytes; a backend accepts {limit}")]
    SceneTooLarge {
        /// Bytes the scene needs.
        bytes: usize,
        /// The most a backend accepts.
        limit: usize,
    },
}

// The scene crate's error carries no `std::error::Error`, so it is told, not chained.
impl From<SceneError> for GlassError {
    fn from(refused: SceneError) -> Self {
        Self::Scene(refused)
    }
}
