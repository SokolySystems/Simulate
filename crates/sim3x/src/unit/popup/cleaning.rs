//! A dark half of the screen that no touch works, to wipe it clean.

use sim_glass::{Rect, Theme, Ui};

use super::super::act::Act;
use super::super::painter::SCREEN;
use super::super::style::bold;

/// Darkens the half on the right, or the one on the left, and takes every touch.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, right: bool) {
    ui.hit(SCREEN, Act::Nothing);
    let (left_half, right_half) = SCREEN.split_left(SCREEN.w / 2.0);
    let half: Rect = if right { right_half } else { left_half };
    ui.canvas.fill(half, Theme::BLACK);
    ui.canvas.frame(half, 2.0, Theme::EDGE);
    let words = "SCREEN CLEANING\n\nClean this side with a clean, lint-free cloth.\n\n\
        Press the MENU key to swap sides\nof the display.\n\nPress the BACK key to return to Tools.";
    ui.lines(half, words, bold(15.0, Theme::LABEL));
}
