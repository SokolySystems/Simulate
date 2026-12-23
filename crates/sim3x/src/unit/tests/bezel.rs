//! The knobs and the keys of the bezel.

use std::time::Duration;

use sim_glass::{Faces, Knob, TouchPhase, pt};
use sim3x_avionics::command::{Command, NavCommand, Setting};
use sim3x_avionics::suite::fms::PlanCommand;
use sim3x_avionics::suite::nav::NavSource;
use sim3x_avionics::suite::settings::{DisplaySetup, KnobAction, Side, StartupPage};

use super::crew::Crew;
use crate::face::{Face, Worked, layout};
use crate::unit::Key;
use crate::unit::act::{Act, Entry, MapAct, Page, PointFor, Popup, TextFor};

/// Changes the display's setup.
pub(super) fn set_display(crew: &mut Crew, change: impl FnOnce(&mut DisplaySetup)) {
    let mut display = crew.flier.suite.settings.display;
    change(&mut display);
    crew.flier.send(Command::Set(Setting::Display(display)));
    crew.pass(0.1);
}

/// Turns the inner ring of the right knob a quarter of a turn on the bezel, with a finger.
fn turn_on_the_bezel(crew: &mut Crew, clockwise: bool) {
    let mut face = Face::new(Faces::load().unwrap());
    let centre = layout::knob_centre(Knob::Right);
    let way = if clockwise { 1.0 } else { -1.0 };
    for step in 0..=12_u8 {
        let angle = way * f32::from(step) * 7.5_f32.to_radians();
        let at = pt(centre.x + 25.0 * angle.cos(), centre.y + 25.0 * angle.sin());
        let phase = if step == 0 {
            TouchPhase::Down
        } else {
            TouchPhase::Move
        };
        if let Some(Worked::Display(input)) = face.finger(1, phase, at, Duration::ZERO) {
            crew.input(input);
        }
    }
    crew.look();
}

#[test]
fn turning_the_small_knob_clockwise_zooms_in_or_out_when_reversed() {
    let mut crew = Crew::aboard();
    let range = |crew: &Crew| crew.unit.state.map.range_nm();
    let before = range(&crew);
    turn_on_the_bezel(&mut crew, true);
    let near = range(&crew);
    assert!(near < before, "{near} {before}");
    turn_on_the_bezel(&mut crew, false);
    assert!((range(&crew) - before).abs() < 1e-9);
    set_display(&mut crew, |display| display.zoom_reversed = true);
    turn_on_the_bezel(&mut crew, true);
    assert!(range(&crew) > before);
}

#[test]
fn the_back_key_returns_through_the_screens_before() {
    let mut crew = Crew::aboard();
    crew.page_knob(1);
    crew.page_knob(2);
    assert_eq!(crew.unit.state.page, Page::Plan);
    crew.key(Key::Nearest);
    let expected = [Page::Plan, Page::Charts, Page::Map, Page::Map];
    for page in expected {
        crew.key(Key::Back);
        assert_eq!((crew.unit.state.split, crew.unit.state.page), (true, page));
    }
}

#[test]
fn the_back_key_first_closes_a_window_and_a_moved_map() {
    let mut crew = Crew::aboard();
    crew.page_knob(3);
    crew.page_knob(-3);
    crew.unit
        .state
        .map
        .act(MapAct::Go(sim3x_avionics::demo::FIELD));
    crew.key(Key::Menu);
    crew.key(Key::Back);
    assert_eq!(crew.top(), None);
    assert!(crew.unit.state.map.cursor.is_some());
    crew.key(Key::Back);
    assert!(crew.unit.state.map.cursor.is_none());
    assert_eq!(crew.unit.state.page, Page::Map);
    crew.key(Key::Back);
    assert_eq!(crew.unit.state.page, Page::Plan);
}

#[test]
fn a_page_opened_from_the_full_screen_goes_back_to_it() {
    let mut crew = Crew::aboard();
    crew.hold(Key::Back);
    crew.key(Key::Nearest);
    assert!(crew.unit.state.split);
    crew.key(Key::Back);
    assert!(!crew.unit.state.split);
}

#[test]
fn a_press_of_the_back_key_splits_the_screen_when_it_is_set_to() {
    let mut crew = Crew::aboard();
    set_display(&mut crew, |display| display.back_splits = true);
    crew.page_knob(2);
    for split in [false, true] {
        crew.key(Key::Back);
        assert_eq!(crew.unit.state.split, split);
        assert_eq!(crew.unit.state.page, Page::Waypoint);
    }
    // Holding it does so whatever the setting.
    crew.hold(Key::Back);
    assert!(!crew.unit.state.split);
}

#[test]
fn the_legends_name_what_the_knobs_do_now() {
    let mut crew = Crew::aboard();
    let named = |crew: &Crew, words: &[&str]| {
        for word in words {
            assert!(crew.lettered(word) > 0, "{word}");
        }
    };
    named(&crew, &["Heading", "Altitude", "Zoom Map", "Select Page"]);
    // The flight plan gives the course by itself, so only the outer ring has work.
    crew.hold(Key::Back);
    named(&crew, &["Heading", "Altitude", "Baro"]);
    let courses = crew.lettered("Course");
    crew.flier
        .send(Command::Nav(NavCommand::Source(NavSource::Vloc(0))));
    crew.pass(0.2);
    assert_eq!(crew.lettered("Course"), courses + 1);
    crew.flier
        .send(Command::Nav(NavCommand::Source(NavSource::Gps)));
    crew.pass(0.2);
    assert_eq!(crew.lettered("Course"), courses);
    crew.flier.send(Command::Plan(PlanCommand::Obs(Some(80.0))));
    crew.pass(0.2);
    assert_eq!(crew.lettered("Course"), courses + 1);

    let mut pfd = crew.flier.suite.settings.pfd;
    pfd.other_knob = KnobAction::DirectorBaro;
    crew.flier.send(Command::Set(Setting::Pfd(pfd)));
    crew.pass(0.2);
    assert_eq!(crew.lettered("FD Bug"), 0);
    crew.flier.send(Command::Afcs(
        sim3x_avionics::suite::afcs::AfcsKey::Director,
    ));
    crew.pass(0.2);
    assert_eq!(crew.lettered("FD Bug"), 1);
}

#[test]
fn the_knob_enters_characters_and_moves_the_cursor_over_them() {
    let mut crew = Crew::aboard();
    let end = crew.flier.suite.fms.plan.points.len();
    let entry = Entry::Point(PointFor::Insert(end));
    crew.open(Popup::Pad(crate::unit::act::Pad::new(
        entry,
        &crew.flier.suite,
        crate::unit::planning::Worked::Active,
    )));
    let typed = |crew: &Crew| match crew.top() {
        Some(Popup::Pad(pad)) => (pad.typed.clone(), pad.cursor),
        other => panic!("{other:?}"),
    };
    // K, F, A, S
    for (index, turns) in [11, 6, 1, 19].into_iter().enumerate() {
        if index > 0 {
            crew.page_knob(1);
        }
        crew.turn(Knob::Right, true, 1);
        crew.turn(Knob::Right, true, turns - 1);
    }
    assert_eq!(typed(&crew), ("KFAS".to_owned(), 3));
    // Back over the A without taking anything away, and mended to KFAR.
    crew.page_knob(-1);
    assert_eq!(typed(&crew), ("KFAS".to_owned(), 2));
    crew.page_knob(1);
    crew.turn(Knob::Right, true, -1);
    assert_eq!(typed(&crew), ("KFAR".to_owned(), 3));
    crew.press(Knob::Right);
    let last = crew.flier.suite.fms.plan.points.last().unwrap();
    assert_eq!(last.point.ident, "KFAR");
}

#[test]
fn a_present_value_is_changed_in_one_place() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Enter(Entry::Altitude));
    // 3000 becomes 3500: the cursor stands on the first figure when it wakes.
    crew.page_knob(1);
    crew.page_knob(1);
    crew.turn(Knob::Right, true, 5);
    crew.press(Knob::Right);
    assert!((crew.flier.suite.selections.altitude_ft - 3_500.0).abs() < 0.01);
    // Typing at the cursor replaces what is there, and backspace takes what is before it.
    let flight = Entry::Text(TextFor::FlightId);
    let mut pad = crate::unit::act::Pad::new(
        flight,
        &crew.flier.suite,
        crate::unit::planning::Worked::Active,
    );
    pad.typed = "N12345".to_owned();
    pad.step(1);
    pad.step(2);
    pad.press(crate::unit::act::KeyCap::Type('9'));
    assert_eq!((pad.typed.as_str(), pad.cursor), ("N19345", 3));
    pad.press(crate::unit::act::KeyCap::Backspace);
    assert_eq!((pad.typed.as_str(), pad.cursor), ("N1345", 2));
}

#[test]
fn the_display_begins_with_the_page_and_the_layout_the_pilot_chose() {
    for (page, first) in [
        (StartupPage::Auto, Page::Map),
        (StartupPage::Plan, Page::Plan),
        (StartupPage::Terrain, Page::Terrain),
    ] {
        for split in [true, false] {
            let mut crew = Crew::at_startup();
            set_display(&mut crew, |display| {
                display.startup_page = page;
                display.starts_split = split;
            });
            crew.tap(&Act::Continue);
            let state = &crew.unit.state;
            assert_eq!((state.page, state.split), (first, split));
        }
    }
    let mut crew = Crew::at_startup();
    set_display(&mut crew, |display| {
        display.startup_page = StartupPage::Info
    });
    crew.unit.pass_startup();
    crew.look();
    assert_eq!(crew.unit.state.page, Page::Info);
}

#[test]
fn the_engine_strip_stands_on_the_side_that_was_chosen() {
    let mut crew = Crew::aboard();
    let strip = |crew: &Crew| crew.place(|act| *act == Act::Show(Page::Engine)).unwrap().x;
    assert!(strip(&crew) < 158.0);
    set_display(&mut crew, |display| display.engine_side = Side::Right);
    assert!(strip(&crew) > 1_280.0 - 158.0);
    // A window still lies over the page and not over the strip.
    crew.key(Key::Menu);
    assert!(strip(&crew) > 1_280.0 - 158.0);
    let window = crate::unit::popup::area(&crew.flier.suite);
    assert!((window.right() - (1_280.0 - 158.0)).abs() < 0.5);
}

#[test]
fn every_page_can_be_picked_by_its_sign() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Open(Popup::SelectPage));
    let pages = [Page::Charts, Page::Waypoint, Page::Plan, Page::Info];
    assert!(
        pages
            .iter()
            .all(|page| crew.offers(|act| *act == Act::Show(*page)))
    );
    crew.tap(&Act::Show(Page::Weather));
    assert_eq!(crew.unit.state.page, Page::Weather);
}
