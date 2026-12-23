//! The rows that set up the terrain and traffic alerts.

use sim_glass::{Rect, Ui};

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::suite::settings::{HazardSetup, Sensitivity};

use super::super::View;
use super::super::act::{Act, ListId};
use super::super::forms::{self, Row};

fn send(setup: HazardSetup) -> Command {
    Command::Set(Setting::Hazards(setup))
}

/// A choice among values of the setup.
pub(super) fn choice<T: Copy + PartialEq>(
    setup: HazardSetup,
    name: &str,
    now: T,
    values: &[(&str, T)],
    put: impl Fn(&mut HazardSetup, T),
) -> Row {
    let chosen = values.iter().position(|(_, value)| *value == now);
    let options = values
        .iter()
        .map(|(label, value)| {
            let mut changed = setup;
            put(&mut changed, *value);
            ((*label).to_owned(), Act::SendClose(send(changed)))
        })
        .collect();
    Row::choice(name, chosen.unwrap_or(0), options)
}

/// Turns one of the switches, which reads `names` when it is on and when it is off.
pub(super) fn switch(
    setup: HazardSetup,
    name: &str,
    [on, off]: [&str; 2],
    get: fn(&mut HazardSetup) -> &mut bool,
) -> Row {
    let mut changed = setup;
    let switch = get(&mut changed);
    let word = if *switch { on } else { off };
    *switch = !*switch;
    Row::Value(name.to_owned(), word.to_owned(), Act::Send(send(changed)))
}

/// Whether alerts are given at all.
pub(super) const ALERTS: [&str; 2] = ["Enabled", "Inhibited"];

/// The window that chooses among the terrain alerts.
pub(crate) fn sensitivity(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect) {
    const LEVELS: [(&str, Sensitivity); 4] = [
        ("Off", Sensitivity::Off),
        ("Low", Sensitivity::Low),
        ("Medium", Sensitivity::Medium),
        ("High", Sensitivity::High),
    ];
    let inside = ui.window(window, "Alert Sensitivity", Some(Act::Nothing));
    let setup = view.suite.settings.hazards;
    let terrain = setup.terrain;
    let rows = [
        choice(setup, "Terrain", terrain.ground, &LEVELS, |s, v| {
            s.terrain.ground = v;
        }),
        choice(setup, "Obstacles", terrain.obstacles, &LEVELS, |s, v| {
            s.terrain.obstacles = v;
        }),
        choice(
            setup,
            "Descent Rate",
            terrain.descent_rate,
            &LEVELS,
            |s, v| {
                s.terrain.descent_rate = v;
            },
        ),
    ];
    forms::form(ui, view.state, ListId::Popup, inside, &rows);
}
