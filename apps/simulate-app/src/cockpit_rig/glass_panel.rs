//! The glass panel of the aircraft flown, over the outside view: the display with its
//! knobs and keys, and the autopilot's mode controller above it.
//!
//! What it shows it takes from the avionics on the flight; what the crew works on it comes
//! out as commands for them.

mod fitting;
mod in_cockpit;
mod placement;
#[cfg(test)]
mod tests;

use std::time::Duration;

use sim_glass::{
    Faces, GlassError, Point, SHEETS, SceneSlot, Sheet, TouchPhase, UnitFrame, UnitInput,
};
use sim_glass_maps::GlassMaps;
use sim_glass_view::{GlassViewError, UnitView};
use sim_render::OverlayQuad;
use sim3x::command::Command;
use sim3x::face::{FACE_PX, Face, Worked};
use sim3x::navdata::NavDb;
use sim3x::unit::{Key, SCREEN_PX};
use sim3x::{DisplayUnit, Suite};
use tracing::warn;
use web_time::Instant;

use super::safe_area::SafeAreaInsets;
pub(super) use fitting::Fitting;
pub use placement::GlassSize;
use placement::Placement;

/// The avionics have been on this long when a flight begins in the air: the crew passed
/// the start-up page long before.
const STARTED_LONG_AGO_S: f64 = 300.0;

/// Why the panel was not drawn.
#[derive(Debug, thiserror::Error)]
enum PanelError {
    /// The display or the face could not compose its picture.
    #[error("composing the glass panel failed")]
    Compose(#[from] GlassError),
    /// The picture could not be drawn.
    #[error("drawing the glass panel failed")]
    Draw(#[from] GlassViewError),
}

/// The panel and all it is drawn with.
pub struct GlassPanel {
    face: Face,
    face_view: UnitView,
    display: DisplayUnit,
    screen_view: UnitView,
    maps: Option<GlassMaps>,
    /// The maps were asked for, whether or not they could be had.
    asked_for_maps: bool,
    /// Rows of the mouse wheel not yet turned into detents.
    wheel_owed: f64,
    /// Why the last drawing failed, if it did.
    failure: Option<String>,
    placement: Placement,
    clock: Instant,
}

impl GlassPanel {
    /// The panel as the avionics come on, `uptime_s` seconds after their power.
    async fn new(device: wgpu::Device, uptime_s: f64) -> Result<Self, PanelError> {
        let faces = Faces::load()?;
        let mut display = DisplayUnit::new(faces);
        if uptime_s > STARTED_LONG_AGO_S {
            display.pass_startup();
        }
        Ok(Self {
            face: Face::new(faces),
            face_view: UnitView::new(&device, faces, FACE_PX).await?,
            display,
            screen_view: UnitView::new(&device, faces, SCREEN_PX).await?,
            maps: None,
            asked_for_maps: false,
            wheel_owed: 0.0,
            failure: None,
            placement: Placement::default(),
            clock: Instant::now(),
        })
    }

    fn now(&self) -> Duration {
        self.clock.elapsed()
    }

    /// Draws the panel for a window of `window_px`, showing `suite`. `maps` makes the maps
    /// the first time. What cannot be drawn keeps its last picture.
    pub(super) fn draw(
        &mut self,
        gpu: (&wgpu::Device, &wgpu::Queue),
        (window_px, insets): ([u32; 2], SafeAreaInsets),
        shown: (&Suite, &dyn NavDb),
        maps: impl FnOnce() -> Option<GlassMaps>,
    ) {
        self.placement = self.placement.on(window_px, insets);
        if !self.asked_for_maps {
            self.asked_for_maps = true;
            self.maps = maps();
            self.display.set_terrain(self.maps.is_some());
            self.face.credit(&self.attribution().join("  "));
        }
        let failure = self.draw_views(gpu, shown).err().map(|e| reasons(&e));
        if let Some(error) = failure.as_ref().filter(|_| failure != self.failure) {
            warn!(error, "the glass panel keeps its last picture");
        }
        self.failure = failure;
    }

    fn draw_views(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        (suite, database): (&Suite, &dyn NavDb),
    ) -> Result<(), PanelError> {
        let now = self.now();
        let frame = self.display.draw(suite, database, now)?;
        self.screen_view
            .resize(device, self.placement.screen_px())?;
        let scale = f64::from(self.placement.scale());
        if let Some(maps) = &mut self.maps
            && let Err(error) = maps.draw(now, &frame, scale)
        {
            tracing::debug!(%error, "a map of the glass panel keeps its last picture");
        }
        let pictures = self.maps.as_ref().map(GlassMaps::pictures);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("glass panel"),
        });
        self.screen_view.encode(
            device,
            queue,
            &mut encoder,
            &frame,
            pictures.as_deref().unwrap_or_default(),
        )?;
        let face_px = self.placement.face_px();
        let resized = self.face_view.size() != face_px;
        self.face_view.resize(device, face_px)?;
        if resized {
            self.face.forget_drawing();
        }
        if let Some(scene) = self.face.draw(&suite.afcs)? {
            self.face_view
                .encode(device, queue, &mut encoder, &face_frame(scene), &[])?;
        }
        queue.submit([encoder.finish()]);
        Ok(())
    }

    /// The panel's pictures, the lowest first.
    pub(super) fn quads(&self) -> [OverlayQuad<'_>; 2] {
        let face = OverlayQuad::vector_overlay(self.placement.face_rect(), self.face_view.screen());
        let screen = OverlayQuad::vector_panel(
            self.placement.screen_rect(),
            self.screen_view.screen(),
            true,
            false,
        );
        [face, screen]
    }

    /// Forgets the maps, whose engine is gone.
    pub(super) fn drop_maps(&mut self) {
        self.maps = None;
        self.asked_for_maps = false;
    }

    /// Whether a finger is the panel's: it goes down on it, or did.
    #[must_use]
    pub fn takes(&self, id: u32, phase: TouchPhase, at_px: [f64; 2]) -> bool {
        if phase == TouchPhase::Down {
            return self.covers(at_px);
        }
        self.face.holds(id)
    }

    /// Takes a finger, or the mouse with its button down, at a pixel of the window.
    pub fn finger(&mut self, id: u32, phase: TouchPhase, at_px: [f64; 2]) -> Option<Worked> {
        let at = self.placement.on_face(at_px);
        let now = self.now();
        self.face.finger(id, phase, at, now)
    }

    /// Whether a pixel of the window is on the panel.
    #[must_use]
    pub fn covers(&self, at_px: [f64; 2]) -> bool {
        let Point { x, y } = self.placement.on_face(at_px);
        let [width, height] = FACE_PX.map(|px| px as f32);
        (0.0..width).contains(&x) && (0.0..height).contains(&y)
    }

    /// Turns the knob or the wheel under a pixel of the window by `rows` of the mouse
    /// wheel, away from the hand positive.
    pub fn scroll(&mut self, at_px: [f64; 2], rows: f64) -> Option<Worked> {
        self.wheel_owed += rows;
        let whole = self.wheel_owed.trunc();
        self.wheel_owed -= whole;
        if whole == 0.0 {
            return None;
        }
        let at = self.placement.on_face(at_px);
        self.face.scroll(at, whole as i32)
    }

    /// A key that has just been held long enough to count as held.
    pub fn held(&mut self) -> Option<Worked> {
        let now = self.now();
        self.face.held(now)
    }

    /// What `input` to the display asks of the avionics.
    pub fn handle(
        &mut self,
        input: &UnitInput<Key>,
        suite: &Suite,
        database: &dyn NavDb,
    ) -> Vec<Command> {
        let now = self.now();
        self.display.handle(input, suite, database, now)
    }

    /// How large the panel is shown.
    #[must_use]
    pub const fn size(&self) -> GlassSize {
        self.placement.size()
    }

    /// Shows the panel larger or smaller, and returns how large it now is.
    pub fn next_size(&mut self) -> GlassSize {
        self.placement.next_size()
    }

    /// Why the panel was not drawn at the last attempt.
    #[cfg(test)]
    #[must_use]
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    /// Whether every map shown has all its tiles.
    #[cfg(test)]
    #[must_use]
    pub fn settled(&self) -> bool {
        self.maps.as_ref().is_none_or(GlassMaps::settled)
    }

    /// The pixel of the window over a place on the display's screen.
    #[cfg(test)]
    #[must_use]
    pub fn window_px_of(&self, on_screen: [f32; 2]) -> [f64; 2] {
        self.placement.window_px_of(on_screen)
    }

    /// Credits of the maps shown.
    #[must_use]
    pub fn attribution(&self) -> Vec<&'static str> {
        self.maps
            .as_ref()
            .map(GlassMaps::attribution)
            .unwrap_or_default()
    }
}

fn face_frame(scene: SceneSlot) -> UnitFrame {
    let mut sheets: [Sheet; SHEETS] = Default::default();
    if let Some(lowest) = sheets.first_mut() {
        lowest.scenes.push(scene);
    }
    UnitFrame {
        size: FACE_PX,
        brightness: 1.0,
        sheets,
    }
}

/// What went wrong, and in what.
fn reasons(error: &dyn std::error::Error) -> String {
    std::iter::successors(Some(error), |error| error.source())
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(": ")
}
