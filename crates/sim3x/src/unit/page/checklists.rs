//! The aircraft's checklists.

use sim_glass::{ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::command::{CheckCommand, Command};

use super::super::View;
use super::super::act::{Act, ListId, Popup};
use super::super::forms::{self, Row};
use super::super::style::{bold, plain};

/// The page.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let lists = &view.suite.aircraft.checklists;
    if lists.is_empty() {
        forms::nothing(ui, area, "No Checklists");
        return;
    }
    let place = (ListId::Page, area.inset(6.0), 50.0);
    forms::list(ui, view.state, place, lists.len(), |ui, index, cell| {
        let Some(list) = lists.get(index) else { return };
        let cell = cell.inset(2.0);
        ui.button_body(cell, ButtonLook::default());
        let ticks = view.suite.checked.get(index).map_or(&[][..], Vec::as_slice);
        let done = ticks.iter().filter(|tick| **tick).count();
        let whole = done == list.items.len();
        let emergency = list.group == "Emergency";
        let colour = if emergency {
            Theme::YELLOW
        } else {
            Theme::WHITE
        };
        ui.canvas.text_within(
            pt(cell.x + 12.0, cell.centre().y),
            bold(13.0, colour).left(),
            cell.w - 190.0,
            &list.title,
        );
        ui.canvas.text(
            pt(cell.right() - 66.0, cell.centre().y),
            plain(11.0, Theme::LABEL).right(),
            &list.group,
        );
        let text = format!("{done}/{}", list.items.len());
        let colour = if whole { Theme::GREEN } else { Theme::CYAN };
        ui.canvas.text(
            pt(cell.right() - 12.0, cell.centre().y),
            bold(12.0, colour).right(),
            &text,
        );
        ui.hit(cell, Act::Open(Popup::Checklist(index)));
    });
}

/// The page's menu.
pub(super) fn menu() -> Vec<Row> {
    let reset = Command::Check(CheckCommand::ResetAll);
    vec![Row::Button(
        "Reset All Checklists".to_owned(),
        Act::SendClose(reset),
    )]
}
