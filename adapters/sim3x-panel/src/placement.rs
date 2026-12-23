//! Where the panel stands in the window.

use sim_glass::{Point, pt};
use sim_render::ViewportRect;
use sim3x::face::{FACE_PX, SCREEN};

/// Space kept from the edges of the window, as a part of its height.
const MARGIN: f32 = 0.008;

/// The margin the panel keeps from every edge of a window where nothing else asks for more,
/// pixels.
#[must_use]
pub fn standard_margin_px([_, height]: [u32; 2]) -> f32 {
    height as f32 * MARGIN
}

/// How much of the window the panel takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlassSize {
    /// The lower part, below the outside view.
    #[default]
    Below,
    /// All that fits, to read and to work it.
    Whole,
}

impl GlassSize {
    const fn of_height(self) -> f32 {
        match self {
            Self::Below => 0.60,
            Self::Whole => 1.0,
        }
    }
}

/// The panel's place in a window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Placement {
    size: GlassSize,
    window_px: [f32; 2],
    /// Left and top edges, window pixels.
    at_px: [f32; 2],
    /// Window pixels for each pixel of the face.
    scale: f32,
}

impl Default for Placement {
    fn default() -> Self {
        Self {
            size: GlassSize::default(),
            window_px: FACE_PX.map(|px| px as f32),
            at_px: [0.0; 2],
            scale: 1.0,
        }
    }
}

impl Placement {
    /// The same panel in a window of `window_px`, clear of the left, top, right and bottom
    /// `margins`, pixels.
    pub(super) fn on(self, window_px: [u32; 2], margins: [f32; 4]) -> Self {
        let [width, height] = window_px.map(|px| px.max(1) as f32);
        let [left, top, right, bottom] = margins;
        let room = [
            (width - left - right).max(1.0),
            (height - top - bottom).max(1.0),
        ];
        let [face_w, face_h] = FACE_PX.map(|px| px as f32);
        let scale = (room[0] / face_w).min(room[1] * self.size.of_height() / face_h);
        let across = left + (room[0] - face_w * scale) / 2.0;
        let down = match self.size {
            GlassSize::Below => height - bottom - face_h * scale,
            GlassSize::Whole => top + (room[1] - face_h * scale) / 2.0,
        };
        Self {
            size: self.size,
            window_px: [width, height],
            at_px: [across.round(), down.round()],
            scale,
        }
    }

    pub(super) const fn size(&self) -> GlassSize {
        self.size
    }

    pub(super) const fn set_size(&mut self, size: GlassSize) {
        self.size = size;
    }

    pub(super) fn next_size(&mut self) -> GlassSize {
        self.size = match self.size {
            GlassSize::Below => GlassSize::Whole,
            GlassSize::Whole => GlassSize::Below,
        };
        self.size
    }

    pub(super) const fn scale(&self) -> f32 {
        self.scale
    }

    pub(super) fn face_px(&self) -> [u32; 2] {
        FACE_PX.map(|px| self.scaled(px as f32))
    }

    pub(super) fn screen_px(&self) -> [u32; 2] {
        [self.scaled(SCREEN.w), self.scaled(SCREEN.h)]
    }

    fn scaled(&self, px: f32) -> u32 {
        (px * self.scale).round().max(1.0) as u32
    }

    pub(super) fn face_rect(&self) -> ViewportRect {
        self.rect(self.at_px, self.face_px())
    }

    pub(super) fn screen_rect(&self) -> ViewportRect {
        let [x, y] = self.at_px;
        // Whole pixels, so that the screen's picture is shown one to one.
        let at = [
            (x + SCREEN.x * self.scale).round(),
            (y + SCREEN.y * self.scale).round(),
        ];
        self.rect(at, self.screen_px())
    }

    fn rect(&self, [x, y]: [f32; 2], [w, h]: [u32; 2]) -> ViewportRect {
        let [width, height] = self.window_px;
        ViewportRect {
            x: x / width,
            y: y / height,
            width: w as f32 / width,
            height: h as f32 / height,
        }
    }

    /// The pixel of the window over a place on the display's screen.
    pub(super) fn window_px_of(&self, [x, y]: [f32; 2]) -> [f64; 2] {
        let [left, top] = self.at_px;
        [
            f64::from(left + (SCREEN.x + x) * self.scale),
            f64::from(top + (SCREEN.y + y) * self.scale),
        ]
    }

    /// The place on the face at a pixel of the window.
    pub(super) fn on_face(&self, [x, y]: [f64; 2]) -> Point {
        let [left, top] = self.at_px;
        pt(
            (x as f32 - left) / self.scale,
            (y as f32 - top) / self.scale,
        )
    }
}
