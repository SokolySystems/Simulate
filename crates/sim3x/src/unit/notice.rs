//! What the display says of its own doing, over whatever it shows.

use sim_glass::{GlassError, LayerId, Rect, Theme, UnitFrame, pt};

use super::DisplayUnit;
use super::data_bar;
use super::painter::{Painter, SCREEN};
use super::style::bold;

/// How long it says so, seconds.
const SHOWN_S: f64 = 3.0;

/// Whether a picture of the screen was saved.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Saved {
    /// None was, or it has been said for long enough.
    Not,
    /// Since the last frame.
    Just,
    /// It is being said since then, seconds on the display's clock.
    Since(f64),
}

/// Says over `frame` that a picture of the screen was saved, for a while after it was. The
/// touches go to what lies beneath.
pub(super) fn draw(
    unit: &mut DisplayUnit,
    frame: UnitFrame,
    now_s: f64,
) -> Result<UnitFrame, GlassError> {
    let since = match unit.saved {
        Saved::Not => return Ok(frame),
        Saved::Just => now_s,
        Saved::Since(since) => since,
    };
    if now_s - since >= SHOWN_S {
        unit.saved = Saved::Not;
        return Ok(frame);
    }
    unit.saved = Saved::Since(since);
    let mut p = Painter::over(&mut unit.buffers, frame);
    p.scene(|ui| {
        let y = SCREEN.bottom() - data_bar::STATUS_H - 40.0;
        let plate = Rect::centred(pt(SCREEN.centre().x, y), 330.0, 48.0);
        ui.canvas.layer(LayerId::Annunciation);
        let edge = Some((2.0, Theme::EDGE));
        ui.canvas.rounded(plate, 8.0, Some(Theme::WINDOW), edge);
        let style = bold(16.0, Theme::WHITE);
        ui.canvas
            .text(plate.centre(), style, "Screenshot saved to card");
    })?;
    Ok(p.frame)
}
