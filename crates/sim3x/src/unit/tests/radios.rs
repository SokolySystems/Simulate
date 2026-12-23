//! Tuning the radios and setting the transponder.

use sim_glass::Knob;

use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{
    Act, Entry, KeyCap, PointFor, Popup, RadioWindow, Setup, Slider, Tabs, TextFor,
};
use crate::unit::level::Level;
use sim3x_avionics::command::{Command, RadioCommand, Setting, TunerId};
use sim3x_avionics::suite::radios::{
    Band, Operation, TransponderMode, Tuner, UserFrequencyCommand,
};

const COM: TunerId = TunerId::Com(0);
const NAV: TunerId = TunerId::Nav(0);

fn tuner(crew: &Crew, id: TunerId) -> &Tuner {
    crew.flier.suite.radios.tuner(id).unwrap()
}

/// Asks a radio for something, as a button does.
fn send(command: RadioCommand) -> Act {
    Act::Send(Command::Radio(command))
}

fn types(crew: &mut Crew, typed: &str) {
    for letter in typed.chars() {
        crew.tap(&Act::Key(KeyCap::Type(letter)));
    }
}

fn pads_open(crew: &Crew) -> usize {
    let popups = crew.unit.state.popups.iter();
    popups.filter(|one| matches!(one, Popup::Pad(_))).count()
}

#[test]
fn the_standby_frequency_opens_its_window_and_puts_it_away() {
    let mut crew = Crew::aboard();
    let boxed = crew.lettered("COM 2");
    crew.tap(&Act::Enter(Entry::Frequency(TunerId::Com(1))));
    assert_eq!(crew.lettered("COM 2"), boxed + 1, "the window has its name");
    // Another radio takes the place of the first.
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    assert_eq!(pads_open(&crew), 1);
    assert_eq!(crew.lettered("COM 2"), boxed);
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    assert_eq!(crew.top(), None);
}

#[test]
fn the_window_names_the_station_that_is_dialled() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    let before = crew.lettered("EMERGENCY");
    types(&mut crew, "1243");
    assert_eq!(crew.lettered("EMERGENCY"), before - 1);
    assert_eq!(crew.lettered("Cancel"), 1);
    crew.tap(&Act::Key(KeyCap::Backspace));
    crew.tap(&Act::Close);
    assert_eq!(tuner(&crew, COM).standby_khz, 121_500);
}

#[test]
fn a_transfer_puts_the_dialled_frequency_into_use() {
    let mut crew = Crew::aboard();
    let was = tuner(&crew, COM).active_khz;
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    types(&mut crew, "1243");
    crew.tap(&Act::Key(KeyCap::Transfer));
    let tuned = tuner(&crew, COM);
    assert_eq!([tuned.active_khz, tuned.standby_khz], [124_300, was]);
    assert_eq!(crew.top(), None);
}

#[test]
fn a_narrow_channel_is_typed_and_a_knob_dials_the_wide_ones() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    crew.enter("136990");
    assert_eq!(tuner(&crew, COM).standby_khz, 136_990);
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    crew.enter("121500");
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    crew.turn(Knob::Right, false, 2);
    crew.turn(Knob::Right, true, -1);
    crew.press(Knob::Right);
    assert_eq!(tuner(&crew, COM).standby_khz, 122_975 + 500);
    // A navigation receiver has channels of its own.
    crew.unit.state.popups.clear();
    crew.unit.act(
        Act::Enter(Entry::Frequency(NAV)),
        &crew.flier.suite,
        &crew.flier.world,
        &mut Vec::new(),
    );
    crew.look();
    let before = tuner(&crew, NAV).standby_khz;
    crew.turn(Knob::Right, true, 1);
    crew.press(Knob::Right);
    assert_eq!(tuner(&crew, NAV).standby_khz, before + 50);
}

#[test]
fn squelch_and_monitor_are_switched_beside_the_keys() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    // The unit of the track is an M as well.
    let track = crew.marked("M");
    let marks = |crew: &Crew| [crew.marked("SQ"), crew.marked("M") - track];
    assert_eq!(marks(&crew), [0, 0]);
    crew.tap(&send(RadioCommand::Squelch(COM, true)));
    crew.tap(&send(RadioCommand::Monitor(COM, true)));
    let tuned = tuner(&crew, COM);
    assert!(tuned.squelch_open && tuned.monitoring);
    // Both are marked on the bar, and both go off the way they came.
    assert_eq!(marks(&crew), [1, 1]);
    crew.tap(&send(RadioCommand::Squelch(COM, false)));
    crew.tap(&send(RadioCommand::Monitor(COM, false)));
    let tuned = tuner(&crew, COM);
    assert!(!tuned.squelch_open && !tuned.monitoring);
    assert_eq!(marks(&crew), [0, 0]);
}

#[test]
fn the_volume_slides_under_a_finger_and_turns_with_a_knob() {
    let mut crew = Crew::aboard();
    let level = Level::Com(0);
    let volume = Act::Open(Popup::Radio(RadioWindow::Volume(level)));
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    crew.tap(&volume);
    let from = crew
        .place(|act| *act == Act::Slide(Slider::Volume(level)))
        .unwrap();
    let mut to = from;
    to.x -= 60.0;
    crew.finger(&[from, to]);
    let slid = tuner(&crew, COM).volume;
    assert!(
        (0.2..0.4).contains(&slid),
        "a quarter less than half: {slid}"
    );
    crew.turn(Knob::Right, true, 2);
    assert!((tuner(&crew, COM).volume - slid - 0.1).abs() < 1e-3);
    // It goes no further than its end.
    crew.turn(Knob::Right, false, 40);
    assert!((tuner(&crew, COM).volume - 1.0).abs() < 1e-6);
    crew.press(Knob::Right);
    assert!(matches!(crew.top(), Some(Popup::Pad(_))), "back to tuning");
}

#[test]
fn the_free_knob_works_the_volume_and_the_squelch_when_it_is_set_up_to() {
    let mut crew = Crew::aboard();
    let heading = crew.flier.suite.selections.heading_deg;
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    assert!(!crew.offers(|act| *act == Act::Slide(Slider::Volume(Level::Com(0)))));
    let mut bar = crew.flier.suite.settings.data_bar.clone();
    bar.com_shortcut = true;
    crew.flier.send(Command::Set(Setting::DataBar(bar)));
    crew.look();
    assert_eq!(crew.lettered("Push Squelch"), 1);
    let before = tuner(&crew, COM).volume;
    crew.turn(Knob::Left, true, 2);
    crew.press(Knob::Left);
    let tuned = tuner(&crew, COM);
    assert!((tuned.volume - before - 0.1).abs() < 1e-3);
    assert!(tuned.squelch_open);
    assert!(crew.offers(|act| *act == Act::Slide(Slider::Volume(Level::Com(0)))));
    let still = crew.flier.suite.selections.heading_deg;
    assert!((still - heading).abs() < 0.01, "the heading stays");
}

#[test]
fn both_knobs_tune_when_the_screen_is_not_split() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::ToggleSplit);
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    let heading = crew.flier.suite.selections.heading_deg;
    crew.turn(Knob::Left, false, 1);
    crew.turn(Knob::Right, true, 2);
    crew.press(Knob::Left);
    assert_eq!(tuner(&crew, COM).standby_khz, 122_550);
    let after = crew.flier.suite.selections.heading_deg;
    assert!((after - heading).abs() < 0.01);
}

#[test]
fn a_frequency_is_found_at_an_airport() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    crew.tap(&Act::Open(Popup::Radio(RadioWindow::Find(COM))));
    crew.tap(&Act::Tab(Tabs::Find, 1));
    crew.tap(&Act::Open(Popup::Radio(RadioWindow::Airport(
        COM,
        "KTST".to_owned(),
    ))));
    let tower = |act: &Act| matches!(act, Act::All(all) if matches!(all[0], Act::Send(_)));
    crew.tap_on(tower);
    let found = tuner(&crew, COM).standby_khz;
    let airports = crew.unit.cache.airports.iter();
    let field = airports.clone().find(|one| one.point.ident == "KTST");
    assert!(field.unwrap().frequencies.iter().any(|f| f.khz == found));
    assert_eq!(crew.top(), None, "the crew is done");
    // Its use makes it one of the recent ones.
    crew.tap(&send(RadioCommand::Swap(COM)));
    crew.tap(&Act::Enter(Entry::Frequency(COM)));
    crew.tap(&Act::Open(Popup::Radio(RadioWindow::Find(COM))));
    crew.tap(&Act::Tab(Tabs::Find, 0));
    let tune = send(RadioCommand::Standby(COM, found));
    assert!(crew.offers(|act| matches!(act, Act::All(all) if all[0] == tune)));
}

#[test]
fn an_airport_is_typed_to_find_its_frequencies() {
    let mut crew = Crew::aboard();
    crew.open(Popup::Radio(RadioWindow::Find(COM)));
    crew.tap(&Act::Tab(Tabs::Find, 2));
    crew.tap(&Act::Enter(Entry::Point(PointFor::Tune(COM))));
    crew.enter("KTST");
    let wanted = RadioWindow::Airport(COM, "KTST".to_owned());
    assert_eq!(crew.top(), Some(&Popup::Radio(wanted)));
}

#[test]
fn the_crew_keeps_frequencies_of_its_own() {
    let mut crew = Crew::aboard();
    crew.open(Popup::Radio(RadioWindow::Find(COM)));
    crew.tap(&Act::Tab(Tabs::Find, 3));
    crew.tap(&Act::Open(Popup::Radio(RadioWindow::Own(COM))));
    let own = |command| send(RadioCommand::User(command));
    crew.tap(&own(UserFrequencyCommand::Add(Band::Com)));
    crew.tap(&Act::Enter(Entry::Text(TextFor::FrequencyName(0))));
    crew.enter("CLUB");
    crew.tap(&Act::Enter(Entry::OwnFrequency(0, Band::Com)));
    crew.enter("99");
    assert!(crew.unit.state.refused.is_some());
    crew.tap(&Act::Key(KeyCap::Backspace));
    crew.tap(&Act::Key(KeyCap::Backspace));
    crew.enter("130550");
    let kept = &crew.flier.suite.radios.user[0];
    assert_eq!((kept.name.as_str(), kept.khz), ("CLUB", Some(130_550)));
    // It is offered to a radio, until it is deleted.
    crew.tap(&Act::Close);
    let tune = send(RadioCommand::Standby(COM, 130_550));
    crew.tap_on(|act| matches!(act, Act::All(all) if all[0] == tune));
    assert_eq!(tuner(&crew, COM).standby_khz, 130_550);
    crew.open(Popup::Radio(RadioWindow::Own(COM)));
    crew.tap_on(|act| matches!(act, Act::Open(Popup::Confirm { .. })));
    let delete = own(UserFrequencyCommand::Delete(0));
    crew.tap_on(|act| *act == delete || matches!(act, Act::All(all) if all.contains(&delete)));
    assert!(crew.flier.suite.radios.user.is_empty());
}

#[test]
fn each_band_has_frequencies_of_its_own() {
    let mut crew = Crew::aboard();
    let own = |command| send(RadioCommand::User(command));
    crew.open(Popup::Radio(RadioWindow::Own(NAV)));
    crew.tap(&own(UserFrequencyCommand::Add(Band::Nav)));
    crew.tap(&Act::Enter(Entry::OwnFrequency(0, Band::Nav)));
    crew.enter("11050");
    let tune = |id| send(RadioCommand::Standby(id, 110_500));
    let offers = |crew: &Crew, id| {
        let wanted = tune(id);
        crew.offers(|act| matches!(act, Act::All(all) if all[0] == wanted))
    };
    crew.open(Popup::Radio(RadioWindow::Find(COM)));
    crew.tap(&Act::Tab(Tabs::Find, 3));
    assert!(!offers(&crew, COM));
    crew.open(Popup::Radio(RadioWindow::Find(NAV)));
    assert!(offers(&crew, NAV));
}

#[test]
fn the_main_menu_leads_to_every_radio() {
    let radios = [COM, TunerId::Com(1), NAV, TunerId::Nav(1)];
    let entries = radios.map(Entry::Frequency);
    for entry in entries.into_iter().chain([Entry::Code]) {
        let mut crew = Crew::aboard();
        crew.key(Key::Menu);
        crew.key(Key::Menu);
        assert_eq!(crew.top(), Some(&Popup::MainMenu));
        crew.tap(&Act::Enter(entry.clone()));
        assert!(matches!(crew.top(), Some(Popup::Pad(pad)) if pad.entry == entry));
    }
}

#[test]
fn a_frequency_of_a_page_goes_to_the_radio_that_is_chosen() {
    let mut crew = Crew::aboard();
    for (khz, id) in [(124_700, TunerId::Com(1)), (113_400, TunerId::Nav(1))] {
        crew.open(crate::unit::popup::choose_radio("TEST", khz));
        let tune = Command::Radio(RadioCommand::Standby(id, khz));
        crew.tap(&Act::SendClose(tune));
        assert_eq!(tuner(&crew, id).standby_khz, khz);
        assert_eq!(crew.top(), None);
    }
    let before = tuner(&crew, COM).clone();
    crew.open(crate::unit::popup::choose_radio("TEST", 118_300));
    assert_eq!(crew.lettered("Select COM Radio"), 1);
    crew.tap(&Act::Close);
    assert_eq!(tuner(&crew, COM).standby_khz, before.standby_khz);
}

#[test]
fn a_code_is_entered_with_an_identification() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Enter(Entry::Code));
    assert_eq!(crew.lettered("ENT+ID"), 0);
    types(&mut crew, "3257");
    crew.tap(&Act::Key(KeyCap::EnterIdent));
    let transponder = &crew.flier.suite.radios.transponder;
    assert_eq!(transponder.code, 0o3257);
    assert!(transponder.ident_s > 0.0);
    assert_eq!(crew.top(), None);
}

#[test]
fn an_identification_leaves_the_code_that_is_being_typed() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Enter(Entry::Code));
    types(&mut crew, "32");
    crew.tap(&send(RadioCommand::Ident));
    let transponder = &crew.flier.suite.radios.transponder;
    assert!(transponder.ident_s > 0.0);
    assert_eq!(transponder.code, 0o1200);
    assert!(matches!(crew.top(), Some(Popup::Pad(pad)) if pad.typed == "32"));
}

#[test]
fn the_transponder_is_worked_in_its_window() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Enter(Entry::Code));
    let mode = |mode| send(RadioCommand::Transponder(mode));
    crew.tap(&mode(TransponderMode::On));
    let on = crew.flier.suite.radios.transponder.operation(false);
    assert_eq!(on, Operation::On);
    crew.tap(&mode(TransponderMode::Standby));
    // Nothing answers in standby, so there is nothing to identify with.
    assert!(!crew.offers(|act| *act == send(RadioCommand::Ident)));
    crew.tap(&mode(TransponderMode::Altitude));
    crew.tap(&send(RadioCommand::Broadcast(false)));
    assert_eq!(crew.lettered("NO ADSB"), 1);
    crew.tap(&send(RadioCommand::Broadcast(true)));
    assert_eq!(crew.lettered("NO ADSB"), 0);
    crew.flier.send(Command::Radio(RadioCommand::Code(0o4321)));
    crew.look();
    crew.tap(&Act::SendClose(Command::Radio(RadioCommand::VisualCode)));
    assert_eq!(crew.flier.suite.radios.transponder.code, 0o1200);
}

#[test]
fn a_flight_identification_is_entered_or_left_out() {
    let mut crew = Crew::aboard();
    crew.tap(&Act::Enter(Entry::Code));
    crew.tap(&Act::Enter(Entry::Text(TextFor::FlightId)));
    crew.enter("DEMO12");
    assert_eq!(crew.flier.suite.radios.transponder.flight_id, "DEMO12");
    assert!(crew.lettered("DEMO12") >= 1);
    crew.key(Key::Back);
    crew.open(Popup::Setup(Setup::Transponder));
    crew.tap(&Act::Enter(Entry::Text(TextFor::FlightId)));
    for _ in "DEMO12".chars() {
        crew.tap(&Act::Key(KeyCap::Backspace));
    }
    crew.tap(&Act::Key(KeyCap::Enter));
    assert_eq!(crew.flier.suite.radios.transponder.flight_id, "");
    assert_eq!(crew.lettered("NO ID"), 1);
}
