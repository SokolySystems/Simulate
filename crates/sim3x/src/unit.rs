//! The display: a touch screen with two knobs and four keys.
//!
//! It draws from a copy of the avionics and hands back commands, so it runs as well
//! beside them as at the far end of a network. What it remembers for itself is only
//! which page and windows are up.

mod act;
mod cache;
mod data_bar;
mod detail;
mod draft;
mod drum;
mod eis;
mod fields;
mod forms;
mod input;
mod inset;
mod level;
mod notice;
mod pad;
mod page;
mod painter;
mod pfd;
mod planning;
mod popup;
mod position;
mod reduce;
mod screen;
mod state;
mod style;
mod symbols;
mod user_symbols;

#[cfg(test)]
mod tests;

use std::time::Duration;

use sim_glass::{
    CanvasBuffers, Faces, GlassError, HitRegion, MapProjection, TouchTracker, UnitFrame,
};

use sim3x_avionics::Suite;
use sim3x_avionics::navdata::NavDb;

use act::{Act, Dragging};
use cache::Cache;
use state::State;

/// Width and height of the screen, pixels.
pub const SCREEN_PX: [u32; 2] = [1_280, 768];

/// A key on the bezel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Key {
    /// What is nearest.
    Nearest,
    /// Direct to a waypoint.
    DirectTo,
    /// The page's menu, and then the main menu.
    Menu,
    /// Back to the screen before. Holding it splits the screen or joins it.
    Back,
}

/// The display.
#[derive(Debug)]
pub struct DisplayUnit {
    buffers: CanvasBuffers,
    touch: TouchTracker,
    dragging: Dragging,
    /// The ratio the fingers have spread by since the last change of range.
    spread: f32,
    hits: Vec<HitRegion<Act>>,
    /// Where the regions of the topmost window or the page begin.
    top_from: usize,
    state: State,
    cache: Cache,
    projection: Option<MapProjection>,
    screenshot: bool,
    /// What tells that the picture was saved.
    saved: notice::Saved,
}

/// What drawing and pressing work with.
#[derive(Clone, Copy)]
pub(crate) struct View<'a> {
    pub(crate) suite: &'a Suite,
    pub(crate) db: &'a dyn NavDb,
    pub(crate) state: &'a State,
    pub(crate) cache: &'a Cache,
    /// The display's clock, seconds.
    pub(crate) now_s: f64,
}

impl DisplayUnit {
    /// A display as power comes on, lettered in `faces`.
    #[must_use]
    pub fn new(faces: Faces) -> Self {
        Self {
            buffers: CanvasBuffers::new(faces),
            touch: TouchTracker::default(),
            dragging: Dragging::Nothing,
            spread: 1.0,
            hits: Vec::new(),
            top_from: 0,
            state: State::new(),
            cache: Cache::default(),
            projection: None,
            screenshot: false,
            saved: notice::Saved::Not,
        }
    }

    /// Tells the display whether its host draws the [`sim_glass::MapContent::Conformal`]
    /// view. Without one it paints the sky and the ground itself.
    pub const fn set_terrain(&mut self, drawn: bool) {
        self.state.terrain = drawn;
    }

    /// Passes the start-up page, as pressing its button does.
    pub const fn pass_startup(&mut self) {
        self.state.passing = true;
    }

    /// Whether the crew asked for a picture of the screen since this was last asked.
    pub const fn take_screenshot_request(&mut self) -> bool {
        std::mem::replace(&mut self.screenshot, false)
    }

    /// Tells the crew that the picture they asked for has been saved.
    pub const fn screenshot_saved(&mut self) {
        self.saved = notice::Saved::Just;
    }

    /// Draws the display at `now`, counted from any fixed moment.
    ///
    /// # Errors
    ///
    /// When a scene is larger than one can be.
    pub fn draw(
        &mut self,
        suite: &Suite,
        db: &dyn NavDb,
        now: Duration,
    ) -> Result<UnitFrame, GlassError> {
        screen::draw(self, suite, db, now.as_secs_f64())
    }
}
