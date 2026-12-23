//! The messages of the system.

use sim_glass::{Rect, Theme, Ui};

use super::super::super::View;
use super::super::super::act::{Act, ListId};
use super::super::super::forms;
use super::super::super::style::{bold, plain};

/// Distance between two lines of a message.
const LINE: f32 = 19.0;

/// The messages whose cause lasts or that have not been read yet, latest first.
pub(crate) fn messages(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    let inside = ui.window(window, "Messages", Some(Act::Nothing));
    let messages = &view.suite.alerts.messages;
    if messages.is_empty() {
        forms::nothing(ui, inside, "No Messages");
        return;
    }
    let place = (ListId::Popup, inside, 48.0);
    forms::list(ui, view.state, place, messages.len(), |ui, index, cell| {
        let Some(message) = messages.iter().rev().nth(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        ui.canvas.fill(cell, Theme::PANEL);
        let ink = if message.seen {
            Theme::WHITE
        } else {
            Theme::YELLOW
        };
        let room = cell.w - 20.0;
        if ui.canvas.width(bold(13.0, ink), &message.text) <= room {
            ui.lines(cell, &message.text, bold(13.0, ink));
            return;
        }
        let mut lines = forms::wrapped(ui, plain(12.0, ink), room, &message.text);
        lines.truncate((cell.h / LINE) as usize);
        ui.lines(cell, &lines.join("\n"), plain(12.0, ink));
    });
}
