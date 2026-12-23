//! The setup pages.

use sim_glass::{Rect, Ui};

mod alarms;
mod bar;
mod display;
mod flying;
mod units;

pub(crate) use units::position_menu;

use sim3x_avionics::command::{Command, Setting};

use super::super::View;
use super::super::act::{Act, ListId, Setup};
use super::super::forms::{self, Row};
use super::super::page;

/// Draws a page of the setup.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, page: Setup) {
    let (title, rows) = match page {
        Setup::DataBar => ("Data Bar Setup", bar::rows(view)),
        Setup::Display => ("Display Setup", display::rows(view)),
        Setup::Sound => ("Sound Setup", display::sound(view)),
        Setup::Units => ("Units Setup", units::rows(view)),
        Setup::Time => ("Time Setup", units::time(view)),
        Setup::Map => ("Map Setup", Vec::new()),
        Setup::Position => ("Position Setup", units::position(view)),
        Setup::Alarms => ("Alarms Setup", alarms::rows(view)),
        Setup::Airspace => ("Airspace Alarms", alarms::airspace(view)),
        Setup::Pfd => ("PFD Setup", flying::pfd(view)),
        Setup::Transponder => ("Transponder Setup", flying::transponder(view)),
        Setup::Autopilot => ("Autopilot Setup", flying::autopilot(view)),
        Setup::Director => ("Flight Director Setup", flying::director(view)),
        Setup::Navigation => ("Navigation Setup", flying::navigation(view)),
        Setup::Keyboard => ("Keyboard Setup", flying::keyboard(view)),
    };
    let inside = ui.window(window, title, Some(Act::Nothing));
    if page == Setup::Map {
        page::map_setup(ui, view, inside);
        return;
    }
    forms::form(ui, view.state, ListId::Popup, inside, &rows);
}

fn set(setting: Setting) -> Act {
    Act::Send(Command::Set(setting))
}

/// A setting that is one of two things, each with a button of its own.
fn either<G: Clone>(
    group: &G,
    name: &'static str,
    first: bool,
    names: [&'static str; 2],
    put: impl Fn(&mut G, bool) -> Setting,
) -> Row {
    let sides = [true, false].into_iter().zip(names).map(|(value, side)| {
        let mut changed = group.clone();
        let act = set(put(&mut changed, value));
        (side.to_owned(), value == first, act)
    });
    Row::Buttons(name.to_owned(), sides.collect())
}

/// A choice among the values of a group of settings.
fn choice<G: Clone, T: Copy + PartialEq>(
    group: &G,
    name: &str,
    now: T,
    values: &[(&str, T)],
    put: impl Fn(&mut G, T) -> Setting,
) -> Row {
    let chosen = values.iter().position(|(_, value)| *value == now);
    let options = values
        .iter()
        .map(|(label, value)| {
            let mut changed = group.clone();
            let setting = put(&mut changed, *value);
            ((*label).to_owned(), Act::SendClose(Command::Set(setting)))
        })
        .collect();
    Row::choice(name, chosen.unwrap_or(0), options)
}
