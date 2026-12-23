//! Draws a display unit's frame on the GPU.
//!
//! A [`UnitView`] owns one texture per display unit. The host's map engine renders each
//! map a frame asks for into a texture of its own and hands it back by name; the view
//! places them, draws the frame's Indicate scenes over them, and dims the whole to the
//! unit's backlight. The texture goes wherever the host shows the unit: a window, a dock
//! beside the outside view, or the panel of a modelled cockpit.

mod error;
mod readback;
#[cfg(test)]
mod tests;
mod view;

pub use error::GlassViewError;
pub use readback::Readback;
pub use view::{MapPicture, UnitView};
