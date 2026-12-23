//! The foundation a touch glass panel is built on, independent of any host.
//!
//! A display unit draws itself as a [`UnitFrame`]: encoded Indicate scenes placed on the
//! screen, and the map views a host's map engine draws beneath them. What it draws and
//! where a finger can press come from one pass over the same layout: a widget paints
//! itself and registers its touch region together ([`Ui`]), so the two cannot disagree.
//! Fingers, knobs and keys come back as [`UnitInput`]; [`TouchTracker`] turns a finger's
//! path into presses, holds, drags and pinches.
//!
//! Nothing here opens a window, a socket or a file, so the same unit runs inside the
//! simulator, on a tablet and under a test.

mod canvas;
mod error;
mod faces;
mod frame;
mod geometry;
mod input;
mod mercator;
mod theme;
mod touch;
mod ui;

pub use canvas::{Align, Canvas, CanvasBuffers, Text};
pub use error::GlassError;
pub use faces::{FaceId, Faces};
pub use frame::{
    Chart, ChartView, ConformalView, MapContent, MapDetail, MapView, SHEETS, SceneSlot, Sheet,
    TopDownView, UnitFrame,
};
pub use geometry::{Point, Rect, polar, pt};
pub use indicate_instrument_scene::{LayerId, Rgba8};
pub use indicate_instrument_state::GroupId;
pub use input::{Knob, KnobRing, TouchPhase, UnitInput};
pub use mercator::{MapProjection, TILE_PX};
pub use theme::Theme;
pub use touch::{Gesture, TouchTracker};
pub use ui::{ButtonLook, HitRegion, ListLook, Ui};
