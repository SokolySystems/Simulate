//! The windows about the hazards.

use sim_glass::{Rect, Ui};

use super::super::View;
use super::super::act::{Act, HazardWindow};
use super::super::page;

/// Size of the window, pixels.
pub(super) const fn size(window: HazardWindow) -> [f32; 2] {
    match window {
        HazardWindow::Sensitivity => [440.0, 210.0],
    }
}

pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, about: HazardWindow) {
    match about {
        HazardWindow::Sensitivity => page::sensitivity(ui, view, window),
    }
}
