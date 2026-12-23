//! The display worked by a crew: every test touches what is drawn, as a finger would.

mod album;
mod bar;
mod bezel;
mod card;
mod choosing;
mod crew;
mod direct;
mod draft;
mod drawn;
mod engine;
mod entering;
mod hazards;
mod info;
mod ink;
mod instruments;
mod loading;
mod logs;
mod maps;
mod messages;
mod nearest;
mod pages;
mod painted;
mod plan_windows;
mod plans;
mod proximity;
mod radios;
mod setup;
mod waypoints;
mod windows;

use sim_glass::Knob;

use super::Key;
use super::act::{Act, MapAct, Page, Popup};
use crew::Crew;
use sim3x_avionics::command::{Command, Setting};

#[test]
fn power_comes_on_with_the_databases_and_goes_on_to_the_instruments() {
    let mut crew = Crew::at_startup();
    assert!(crew.unit.state.starting);
    crew.tap(&Act::Continue);
    assert!(!crew.unit.state.starting && crew.unit.state.split);
    assert!(crew.offers(|act| matches!(act, Act::Open(Popup::ModeController))));
}

#[test]
fn the_menu_key_goes_from_the_page_to_the_main_menu_and_out() {
    let mut crew = Crew::aboard();
    crew.key(Key::Menu);
    assert_eq!(crew.top(), Some(&Popup::PageMenu));
    crew.key(Key::Menu);
    assert_eq!(crew.top(), Some(&Popup::MainMenu));
    crew.key(Key::Menu);
    assert_eq!(crew.top(), None);
    crew.hold(Key::Back);
    crew.key(Key::Menu);
    assert_eq!(crew.top(), Some(&Popup::PfdOptions));
    crew.hold(Key::Menu);
    assert!(crew.unit.take_screenshot_request());
    assert!(!crew.unit.take_screenshot_request());
}

#[test]
fn the_back_key_closes_windows_and_splits_the_screen_when_held() {
    let mut crew = Crew::aboard();
    crew.key(Key::Menu);
    crew.key(Key::Back);
    assert_eq!(crew.top(), None);
    crew.hold(Key::Back);
    assert!(!crew.unit.state.split);
    crew.tap(&Act::ToggleSplit);
    assert!(crew.unit.state.split);
}

#[test]
fn the_nearest_key_goes_there_and_back() {
    let mut crew = Crew::aboard();
    crew.page_knob(4);
    let before = crew.unit.state.page;
    crew.key(Key::Nearest);
    assert!(matches!(crew.unit.state.page, Page::Nearest(_)));
    crew.key(Key::Nearest);
    assert_eq!(crew.unit.state.page, before);
}

#[test]
fn the_knobs_turn_the_bugs_and_the_pages() {
    let mut crew = Crew::aboard();
    let heading = crew.flier.suite.selections.heading_deg;
    crew.turn(Knob::Left, true, 5);
    assert!((crew.flier.suite.selections.heading_deg - heading - 5.0).abs() < 0.01);
    crew.turn(Knob::Left, false, 2);
    assert!((crew.flier.suite.selections.altitude_ft - 3_200.0).abs() < 0.01);
    crew.press(Knob::Left);
    let now = crew.flier.heading().round();
    assert!((crew.flier.suite.selections.heading_deg - now).abs() < 1.1);
    let range = crew.unit.state.map.range_nm();
    crew.turn(Knob::Right, true, 1);
    assert!(crew.unit.state.map.range_nm() < range);
    crew.turn(Knob::Right, false, 1);
    assert_eq!(crew.unit.state.page, Page::Charts);
}

#[test]
fn full_screen_gives_the_other_knob_the_course_and_the_altimeter() {
    let mut crew = Crew::aboard();
    crew.hold(Key::Back);
    let baro = crew.flier.suite.selections.baro_inhg;
    crew.turn(Knob::Right, false, 3);
    assert!((crew.flier.suite.selections.baro_inhg - baro - 0.03).abs() < 1e-6);
}

#[test]
fn the_knob_moves_over_a_menu_and_presses_what_it_is_on() {
    let mut crew = Crew::aboard();
    crew.key(Key::Menu);
    let before = crew.flier.suite.settings.map.layers.topography;
    crew.turn(Knob::Right, true, 1);
    let at = crew.unit.state.focus;
    let focused = at.and_then(|at| crew.unit.focusable().nth(at));
    let setting = focused.map(|hit| hit.action.clone());
    assert!(matches!(
        setting,
        Some(Act::Send(Command::Set(Setting::Map(_))))
    ));
    crew.press(Knob::Right);
    assert_ne!(crew.flier.suite.settings.map.layers.topography, before);
}

#[test]
fn a_flag_shows_where_a_failed_sensor_was() {
    let mut crew = Crew::aboard();
    let crossed = |crew: &Crew| {
        let ink = ink::Ink::of(crew.frame());
        ink.says(crew.unit.projection.unwrap().rect, "GPS")
    };
    assert!(!crossed(&crew));
    crew.flier.gps = false;
    crew.pass(3.0);
    assert!(crossed(&crew));
    // The map itself stays, and can be looked at.
    assert!(crew.offers(|act| *act == Act::Map(MapAct::Look)));
}
