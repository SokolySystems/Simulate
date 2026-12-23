//! The crew's own frequencies, to be added, changed and forgotten.

use sim_glass::{ButtonLook, Rect, Ui};

use sim3x_avionics::command::{Command, RadioCommand, TunerId};
use sim3x_avionics::suite::radios::{UserFrequencyCommand, written};

use super::super::super::View;
use super::super::super::act::{Act, Entry, ListId, Popup, TextFor};
use super::super::super::forms::{self, GAP, Tile};
use super::find::band;

pub(super) fn edit(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, id: TunerId) {
    let band = band(id);
    let own = |command| Act::Send(Command::Radio(RadioCommand::User(command)));
    let inside = ui.window(window, "Edit User Frequencies", Some(Act::Nothing));
    let tiles = vec![
        Tile::new("Back", Act::Close),
        Tile::new("Add User\nFrequency", own(UserFrequencyCommand::Add(band))),
    ];
    let body = super::super::footer(ui, inside, tiles);
    let kept: Vec<_> = view.suite.radios.user.iter().enumerate().collect();
    let kept: Vec<_> = kept
        .into_iter()
        .filter(|(_, one)| one.band == band)
        .collect();
    if kept.is_empty() {
        forms::nothing(ui, body, "No User Frequencies");
        return;
    }
    let place = (ListId::Popup, body, 62.0);
    let look = ButtonLook::default().sized(12.0);
    forms::list(ui, view.state, place, kept.len(), |ui, row, cell| {
        let Some((index, one)) = kept.get(row) else {
            return;
        };
        let cell = cell.inset(2.0);
        let wide = (cell.w - 92.0 - 2.0 * GAP) / 2.0;
        let blank = |text: String| {
            if text.is_empty() {
                "____".to_owned()
            } else {
                text
            }
        };
        let name = Rect::new(cell.x, cell.y, wide, cell.h);
        let enter = Act::Enter(Entry::Text(TextFor::FrequencyName(*index)));
        ui.setting(name, "Name", &blank(one.name.clone()), look, enter);
        let khz = one.khz.map_or_else(String::new, |khz| written(khz, band));
        let place = Rect::new(name.right() + GAP, cell.y, wide, cell.h);
        let enter = Act::Enter(Entry::OwnFrequency(*index, band));
        ui.setting(place, "Frequency", &blank(khz), look, enter);
        let last = Rect::new(place.right() + GAP, cell.y, 92.0, cell.h);
        let ask = Popup::Confirm {
            question: format!("Delete {}?", blank(one.name.clone())),
            act: Box::new(own(UserFrequencyCommand::Delete(*index))),
        };
        ui.button(last, "Delete", look, Act::Open(ask));
    });
}
