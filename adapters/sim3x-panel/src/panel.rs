//! The panel and the hands on it.

use std::time::Duration;

use sim_glass::{Faces, Point, SHEETS, SceneSlot, Sheet, TouchPhase, UnitFrame};
use sim_glass_maps::GlassMaps;
use sim_glass_view::UnitView;
use sim_render::OverlayQuad;
use sim3x::DisplayUnit;
use sim3x::face::{FACE_PX, Face, Worked};
use sim3x::unit::SCREEN_PX;
use sim3x_avionics::Suite;
use sim3x_avionics::command::Command;
use sim3x_avionics::navdata::NavDb;
use sim3x_avionics::sensed::Yoke;
use sim3x_avionics::suite::afcs::AfcsKey;
use tracing::{debug, warn};
use web_time::Instant;

use crate::crew::CrewAction;
use crate::error::{PanelError, reasons};
use crate::placement::{GlassSize, Placement};

/// The avionics a panel shows, and the database it looks things up in.
pub type Shown<'a> = (&'a Suite, &'a dyn NavDb);

/// The display in its bezel and the mode controller, and all they are drawn with.
pub struct Panel {
    face: Face,
    face_view: UnitView,
    display: DisplayUnit,
    screen_view: UnitView,
    maps: Option<GlassMaps>,
    /// Nobody has said yet what draws the maps.
    wants_maps: bool,
    /// Rows of the mouse wheel not yet turned into detents.
    wheel_owed: f64,
    /// Why the last drawing failed, if it did.
    failure: Option<String>,
    placement: Placement,
    yoke: Yoke,
    clock: Instant,
}

impl Panel {
    /// The panel as its power comes on.
    ///
    /// # Errors
    ///
    /// When the lettering cannot be read, or the device cannot draw it.
    pub async fn new(device: &wgpu::Device) -> Result<Self, PanelError> {
        let faces = Faces::load()?;
        Ok(Self {
            face: Face::new(faces),
            face_view: UnitView::new(device, faces, FACE_PX).await?,
            display: DisplayUnit::new(faces),
            screen_view: UnitView::new(device, faces, SCREEN_PX).await?,
            maps: None,
            wants_maps: true,
            wheel_owed: 0.0,
            failure: None,
            placement: Placement::default(),
            yoke: Yoke::default(),
            clock: Instant::now(),
        })
    }

    /// Goes on from the start-up page, which the crew passed before.
    pub fn pass_startup(&mut self) {
        self.display.pass_startup();
    }

    /// Whether the crew asked for a picture of the screen since this was last asked. The
    /// host saves [`screen`](Self::screen) and then says so with
    /// [`screenshot_saved`](Self::screenshot_saved).
    pub const fn take_screenshot_request(&mut self) -> bool {
        self.display.take_screenshot_request()
    }

    /// Has the display tell the crew that their picture was saved.
    pub const fn screenshot_saved(&mut self) {
        self.display.screenshot_saved();
    }

    /// The display's screen as it was last drawn, without the bezel, and its size, pixels.
    #[must_use]
    pub fn screen(&self) -> (&wgpu::TextureView, [u32; 2]) {
        (self.screen_view.screen(), self.screen_view.size())
    }

    /// Whether it waits to be told what draws its maps.
    #[must_use]
    pub const fn wants_maps(&self) -> bool {
        self.wants_maps
    }

    /// Forgets the maps, whose engine is gone, and waits for others.
    pub fn drop_maps(&mut self) {
        self.maps = None;
        self.wants_maps = true;
    }

    /// Draws the maps with `maps`, or none.
    pub fn use_maps(&mut self, maps: Option<GlassMaps>) {
        self.wants_maps = false;
        self.maps = maps;
        self.display.set_terrain(self.maps.is_some());
        self.face.credit(&self.attribution().join("  "));
    }

    /// Stands in a window of `window_px`, clear of the left, top, right and bottom
    /// `margins`, pixels.
    pub fn stand_in(&mut self, window_px: [u32; 2], margins: [f32; 4]) {
        self.placement = self.placement.on(window_px, margins);
    }

    fn now(&self) -> Duration {
        self.clock.elapsed()
    }

    /// Draws the panel. What cannot be drawn keeps its last picture, and
    /// [`failure`](Self::failure) says why.
    pub fn draw(&mut self, gpu: (&wgpu::Device, &wgpu::Queue), shown: Shown<'_>) {
        let failure = self.draw_views(gpu, shown).err().map(|e| reasons(&e));
        if let Some(error) = failure.as_ref().filter(|_| failure != self.failure) {
            warn!(error, "the glass panel keeps its last picture");
        }
        self.failure = failure;
    }

    fn draw_views(
        &mut self,
        (device, queue): (&wgpu::Device, &wgpu::Queue),
        (suite, database): Shown<'_>,
    ) -> Result<(), PanelError> {
        let now = self.now();
        let frame = self.display.draw(suite, database, now)?;
        self.screen_view
            .resize(device, self.placement.screen_px())?;
        let scale = f64::from(self.placement.scale());
        if let Some(maps) = &mut self.maps
            && let Err(error) = maps.draw(now, &frame, scale)
        {
            debug!(%error, "a map of the glass panel keeps its last picture");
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
    #[must_use]
    pub fn quads(&self) -> [OverlayQuad<'_>; 2] {
        let face = OverlayQuad::vector_overlay(self.placement.face_rect(), self.face_view.screen());
        let screen = OverlayQuad::vector_panel(
            self.placement.screen_rect(),
            self.screen_view.screen(),
            true,
            false,
        );
        [face, screen]
    }

    /// Whether a finger is the panel's: it goes down on it, or did.
    #[must_use]
    pub fn takes(&self, id: u32, phase: TouchPhase, at_px: [f64; 2]) -> bool {
        if phase == TouchPhase::Down {
            return self.covers(at_px);
        }
        self.face.holds(id)
    }

    /// Whether a pixel of the window is on the panel.
    #[must_use]
    pub fn covers(&self, at_px: [f64; 2]) -> bool {
        let Point { x, y } = self.placement.on_face(at_px);
        let [width, height] = FACE_PX.map(|px| px as f32);
        (0.0..width).contains(&x) && (0.0..height).contains(&y)
    }

    /// Takes a finger, or the mouse with its button down, at a pixel of the window.
    pub fn finger(
        &mut self,
        id: u32,
        phase: TouchPhase,
        at_px: [f64; 2],
        shown: Shown<'_>,
    ) -> Vec<CrewAction> {
        let at = self.placement.on_face(at_px);
        let now = self.now();
        let worked = self.face.finger(id, phase, at, now);
        self.work(worked, shown)
    }

    /// Turns the knob or the wheel under a pixel of the window by `rows` of the mouse
    /// wheel, away from the hand positive.
    pub fn scroll(&mut self, at_px: [f64; 2], rows: f64, shown: Shown<'_>) -> Vec<CrewAction> {
        self.wheel_owed += rows;
        let whole = self.wheel_owed.trunc();
        self.wheel_owed -= whole;
        if whole == 0.0 {
            return Vec::new();
        }
        let worked = self
            .face
            .scroll(self.placement.on_face(at_px), whole as i32);
        self.work(worked, shown)
    }

    /// What a key asks for that has just been held long enough to count as held.
    pub fn held(&mut self, shown: Shown<'_>) -> Vec<CrewAction> {
        let now = self.now();
        let worked = self.face.held(now);
        self.work(worked, shown)
    }

    fn work(&mut self, worked: Option<Worked>, (suite, database): Shown<'_>) -> Vec<CrewAction> {
        let commands = match worked {
            None => return Vec::new(),
            Some(Worked::Autopilot(key)) => vec![Command::Afcs(key)],
            Some(Worked::Select(select)) => vec![Command::Select(select)],
            Some(Worked::Disconnect(held)) => {
                let off = held.then_some(CrewAction::Command(Command::Afcs(AfcsKey::Disconnect)));
                self.yoke.disconnect = held;
                let hold = CrewAction::Hold(self.yoke);
                return off.into_iter().chain([hold]).collect();
            }
            Some(Worked::Trim(trim)) => {
                self.yoke.trim = trim;
                return vec![CrewAction::Hold(self.yoke)];
            }
            Some(Worked::Display(input)) => {
                let now = self.now();
                self.display.handle(&input, suite, database, now)
            }
        };
        commands.into_iter().map(CrewAction::Command).collect()
    }

    /// How large the panel is shown.
    #[must_use]
    pub const fn size(&self) -> GlassSize {
        self.placement.size()
    }

    /// Shows the panel at `size`.
    pub const fn set_size(&mut self, size: GlassSize) {
        self.placement.set_size(size);
    }

    /// Shows the panel larger or smaller, and returns how large it now is.
    pub fn next_size(&mut self) -> GlassSize {
        self.placement.next_size()
    }

    /// Why the panel was not drawn at the last attempt.
    #[must_use]
    pub fn failure(&self) -> Option<&str> {
        self.failure.as_deref()
    }

    /// Whether every map shown has all its tiles.
    #[must_use]
    pub fn settled(&self) -> bool {
        self.maps.as_ref().is_none_or(GlassMaps::settled)
    }

    /// The pixel of the window over a place on the display's screen.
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
