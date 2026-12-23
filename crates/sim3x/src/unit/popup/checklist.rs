//! A checklist.

use sim_glass::{ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::command::{CheckCommand, Command};

use super::super::View;
use super::super::act::{Act, ListId, Popup};
use super::super::forms::{self, Tile};
use super::super::style::{bold, plain};

/// A checklist: pressing an item ticks it.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, index: usize) {
    let suite = view.suite;
    let Some(list) = suite.aircraft.checklists.get(index) else {
        let inside = ui.window(window, "Checklist", Some(Act::Nothing));
        forms::nothing(ui, inside, "No such checklist");
        return;
    };
    let inside = ui.window(window, &list.title, Some(Act::Nothing));
    let ticks = suite.checked.get(index);
    let done = |item: usize| {
        ticks
            .and_then(|ticks| ticks.get(item))
            .copied()
            .unwrap_or(false)
    };
    let send = |command| Act::Send(Command::Check(command));
    let next = index.wrapping_add(1);
    let more = next < suite.aircraft.checklists.len();
    let tiles = vec![
        Tile::new("Reset", send(CheckCommand::ResetList(index))),
        Tile::new("Next\nChecklist", Act::Instead(Popup::Checklist(next))).enabled(more),
    ];
    let body = super::footer(ui, inside, tiles);
    let place = (ListId::Popup, body, 46.0);
    forms::list(ui, view.state, place, list.items.len(), |ui, item, cell| {
        let Some(check) = list.items.get(item) else {
            return;
        };
        let cell = cell.inset(2.0);
        let ticked = done(item);
        ui.button_body(cell, ButtonLook::default());
        let square = Rect::centred(pt(cell.x + 22.0, cell.centre().y), 22.0, 22.0);
        ui.canvas.frame(square, 2.0, Theme::WHITE);
        if ticked {
            let tick = [
                pt(square.x + 4.0, square.y + 11.0),
                pt(square.x + 9.0, square.y + 17.0),
                pt(square.x + 18.0, square.y + 4.0),
            ];
            ui.canvas.path(&tick, 3.0, Theme::GREEN);
        }
        let colour = if ticked { Theme::GREEN } else { Theme::WHITE };
        let y = cell.centre().y;
        ui.canvas.text_within(
            pt(cell.x + 44.0, y),
            plain(12.5, colour).left(),
            cell.w * 0.46,
            &check.challenge,
        );
        ui.canvas.text_within(
            pt(cell.right() - 10.0, y),
            bold(11.5, colour).right(),
            cell.w * 0.42,
            &check.response,
        );
        ui.hit(cell, send(CheckCommand::Item(index, item, !ticked)));
    });
}
