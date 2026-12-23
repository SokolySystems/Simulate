//! Every page, window, annunciation and flag of the display, one frame of each, to compare
//! with the pilot's guide.
//!
//! `SIM3X_FRAMES` names the folder they go to; `sim3x-display` draws the pictures.

use std::path::PathBuf;

use sim3x_avionics::Command;
use sim3x_avionics::command::Setting;
use sim3x_avionics::suite::settings::Settings;

use super::crew::Crew;
use crate::unit::act::Page;

mod autopilot;
mod engine;
mod flying;
mod hazards;
pub(super) mod instruments;
mod maps;
mod pages;
mod plans;
mod radios;
mod tools;
mod weather;
mod windows;

/// A name, and how to get there from the map with the instruments beside it.
type Shot = (&'static str, fn(&mut Crew));

/// Changes the flight display's setup.
fn set_pfd(crew: &mut Crew, change: impl FnOnce(&mut sim3x_avionics::suite::settings::PfdSetup)) {
    let mut pfd = settings(crew).pfd;
    change(&mut pfd);
    crew.flier.send(Command::Set(Setting::Pfd(pfd)));
}

/// Turns to `page` and gives it time to ask the database.
pub(super) fn show_page(crew: &mut Crew, page: Page) {
    crew.unit.state.show(page);
    crew.pass(0.5);
}

/// Changes the map's setup.
pub(super) fn set_map(
    crew: &mut Crew,
    change: impl FnOnce(&mut sim3x_avionics::suite::settings::MapSetup),
) {
    let mut map = settings(crew).map;
    change(&mut map);
    crew.flier.send(Command::Set(Setting::Map(map)));
}

fn settings(crew: &Crew) -> Settings {
    crew.flier.suite.settings.clone()
}

#[test]
#[ignore = "writes frames for pictures to look at"]
fn write_frames() {
    let folder = PathBuf::from(std::env::var_os("SIM3X_FRAMES").unwrap());
    let shots = [
        engine::SHOTS,
        flying::SHOTS,
        instruments::SHOTS,
        autopilot::SHOTS,
        hazards::SHOTS,
        maps::SHOTS,
        pages::SHOTS,
        plans::SHOTS,
        radios::SHOTS,
        tools::SHOTS,
        weather::SHOTS,
        windows::SHOTS,
    ]
    .concat();
    for (name, act) in shots {
        let mut crew = Crew::aboard();
        act(&mut crew);
        crew.look();
        let frame = postcard::to_stdvec(crew.frame()).unwrap();
        std::fs::write(folder.join(format!("{name}.frame")), frame).unwrap();
    }
}
