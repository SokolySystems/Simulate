//! What the crew takes note of before it uses the weather of the data link.

use sim_glass::{Rect, Theme, Ui, pt};

use super::super::super::act::Act;
use super::super::super::forms;
use super::super::super::style::{bold, plain};

const WEATHER: &str = "Datalink weather information is subject to service interruptions, may \
    contain errors or inaccuracies, and should not be relied upon exclusively. You are urged to \
    check alternate weather information sources prior to making safety related decisions.";
const TERRAIN: &str = "All map and terrain data provided is only to be used as a general \
    reference to your surrounding and as an aid to situational awareness.";

/// The words above the button that acknowledges them.
pub(crate) fn draw(ui: &mut Ui<'_, '_, Act>, area: Rect) {
    const LINE: f32 = 18.0;
    let x = area.centre().x;
    let rule = |ui: &mut Ui<'_, '_, Act>, y: f32| {
        let ends = [pt(area.x + 8.0, y), pt(area.right() - 8.0, y)];
        let [from, to] = ends;
        ui.canvas.line(from, to, 1.0, Theme::RULE);
    };
    rule(ui, area.y + 2.0);
    let mut y = area.y + 18.0;
    let title = "CAUTION - ADVISORY ONLY";
    ui.canvas.text(pt(x, y), bold(12.5, Theme::WHITE), title);
    for (words, colour) in [(WEATHER, Theme::WHITE), (TERRAIN, Theme::YELLOW)] {
        let style = plain(12.5, colour);
        for line in forms::wrapped(ui, style, area.w - 40.0, words) {
            y += LINE;
            ui.canvas.text(pt(x, y), style, &line);
        }
        y += LINE * 0.7;
        if colour == Theme::WHITE {
            rule(ui, y);
        }
    }
}
