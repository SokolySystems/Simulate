//! The flight log and the track log.

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::demo::Flier;
use sim3x_avionics::suite::logs::LogCommand;
use sim3x_avionics::suite::logs::track::{TrackCommand, TrackLog};
use sim3x_avionics::suite::logs::trail::TrailPoint;
use sim3x_avionics::suite::settings::{
    RecordMode, TrackColour, TrackInterval, TrackSetup, TrackVector,
};

use super::choosing::{asks, opens_list};
use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{Act, Entry, NumberFor, Page, Popup, SavePart, Setup, Tabs, TextFor, Tool};
use crate::unit::popup::flight_look;

/// Lets the engine rest long enough for the flight to be over.
fn rest(flier: &mut Flier) {
    flier.fault = |sensed| sensed.engine.rpm = Some(0.0);
    flier.fly(620.0);
    flier.fault = |_| {};
}

/// A crew on its second flight, two minutes after the engine was started again.
fn on_the_second_flight() -> Crew {
    let mut crew = Crew::aboard();
    crew.pass(150.0);
    rest(&mut crew.flier);
    crew.pass(120.0);
    crew
}

fn flights(crew: &Crew) -> usize {
    let log = &crew.flier.suite.logs.flights;
    log.flights.len() + usize::from(log.current.is_some())
}

fn track(crew: &Crew) -> &TrackLog {
    &crew.flier.suite.logs.track
}

fn setup(crew: &Crew) -> TrackSetup {
    crew.flier.suite.settings.track
}

fn from_main_menu(crew: &mut Crew, tool: Tool) {
    crew.key(Key::Menu);
    crew.key(Key::Menu);
    crew.tap(&Act::Instead(Popup::Tool(tool)));
}

fn sends(command: LogCommand) -> Act {
    Act::Send(Command::Log(command))
}

#[test]
fn the_flight_log_lists_date_route_and_hours() {
    let mut crew = on_the_second_flight();
    from_main_menu(&mut crew, Tool::FlightLog);
    assert_eq!(flights(&crew), 2);
    // The one under way has no end yet.
    assert_eq!(crew.lettered("KTST-___"), 1);
    assert_eq!(crew.lettered("KTST-KABL"), 1);
    assert_eq!(crew.lettered("15-JAN-27"), 2);
    assert_eq!(crew.lettered(" Hours"), 2);
    assert_eq!(crew.lettered("0:02"), 0);
    let minutes = Act::SendClose(Command::Log(LogCommand::HoursAndMinutes(true)));
    crew.menu(|act| *act == minutes);
    assert_eq!(crew.top(), Some(&Popup::Tool(Tool::FlightLog)));
    assert_eq!(crew.lettered("0:02"), 2);
}

#[test]
fn a_flight_is_seen_on_a_map_of_its_own_and_deleted_from_its_menu() {
    let mut crew = on_the_second_flight();
    let ended = crew.flier.suite.logs.flights.flights[0].clone();
    from_main_menu(&mut crew, Tool::FlightLog);
    let window = |steps| Popup::Tool(Tool::FlightMap(1, steps));
    crew.tap(&Act::Open(window(0)));
    let look = |crew: &Crew| flight_look(&crew.unit.state, &crew.flier.suite).unwrap();
    let whole = look(&crew);
    let far = |point: TrailPoint| whole.centre.distance_nm(point.at) > whole.reach_nm;
    assert!(!ended.path.points().any(far));
    crew.tap(&Act::Instead(window(1)));
    assert!(look(&crew).reach_nm < whole.reach_nm);
    crew.menu(|act| asks(act, "Delete the flight 15-JAN-27  KTST-KABL"));
    crew.confirm();
    assert_eq!(crew.top(), Some(&Popup::Tool(Tool::FlightLog)));
    assert_eq!(flights(&crew), 1);
    assert_eq!(crew.lettered("KTST-KABL"), 0);
    // Back from the list is the page again, with its own map.
    crew.key(Key::Back);
    assert_eq!((crew.top(), crew.unit.state.page), (None, Page::Map));
}

#[test]
fn all_flights_are_deleted_after_a_question() {
    let mut crew = on_the_second_flight();
    from_main_menu(&mut crew, Tool::FlightLog);
    crew.menu(|act| asks(act, "Delete all flights?"));
    crew.tap(&Act::Close);
    assert_eq!(flights(&crew), 2);
    crew.menu(|act| asks(act, "Delete all flights?"));
    crew.confirm();
    assert!(crew.flier.suite.logs.flights.flights.is_empty());
}

#[test]
fn the_active_track_is_saved_named_coloured_shown_and_deleted() {
    let mut crew = Crew::aboard();
    crew.pass(60.0);
    from_main_menu(&mut crew, Tool::TrackLog);
    assert_eq!(crew.lettered("Active Track Memory Used"), 1);
    assert_eq!(crew.lettered("No Saved Tracks"), 1);
    let window = Act::Instead(Popup::Tool(Tool::SaveTrack(SavePart::Entire)));
    crew.menu(|act| *act == window);
    crew.tap_on(|act| matches!(act, Act::SendClose(Command::Log(LogCommand::Track(_)))));
    assert_eq!(crew.top(), Some(&Popup::Tool(Tool::TrackLog)));
    assert_eq!(track(&crew).saved.len(), 1);
    // Saving the track goes on recording it.
    assert!(!track(&crew).active.is_empty());

    crew.tap(&Act::Open(Popup::Tool(Tool::SavedTrack(0))));
    crew.tap(&Act::Enter(Entry::Text(TextFor::TrackName(0))));
    crew.enter("BAY");
    crew.set("Color", "Magenta");
    let hide = sends(LogCommand::Track(TrackCommand::Show(0, false)));
    let shown = track(&crew).saved[0].shown;
    crew.tap(&if shown {
        hide
    } else {
        sends(LogCommand::Track(TrackCommand::Show(0, true)))
    });
    let saved = &track(&crew).saved[0];
    assert_eq!((saved.name.as_str(), saved.shown), ("BAY", !shown));
    assert_eq!(saved.colour, TrackColour::Magenta);
    assert!(crew.lettered("BAY") >= 1);

    crew.menu(|act| asks(act, "Delete BAY?"));
    crew.confirm();
    assert_eq!(crew.top(), Some(&Popup::Tool(Tool::TrackLog)));
    assert!(track(&crew).saved.is_empty());
}

#[test]
fn a_flight_or_the_days_of_a_track_are_saved_alone() {
    let mut crew = on_the_second_flight();
    let entire = track(&crew).active.len();
    let save = |act: &Act| matches!(act, Act::SendClose(Command::Log(LogCommand::Track(_))));
    from_main_menu(&mut crew, Tool::TrackLog);
    let window = Act::Instead(Popup::Tool(Tool::SaveTrack(SavePart::Entire)));
    crew.menu(|act| *act == window);
    crew.set("Track", "Selected Flight");
    crew.tap_on(save);
    let flight = track(&crew).saved[0].trail.len();
    assert!(flight < entire, "{flight} of {entire}");

    // The day before the flight has no track.
    crew.menu(|act| *act == window);
    crew.set("Track", "Selected Dates");
    let Some(Popup::Tool(Tool::SaveTrack(SavePart::Dates([first, last])))) = crew.top().cloned()
    else {
        panic!("{:?}", crew.top());
    };
    assert_eq!(first, last);
    let earlier = |act: &Act| {
        matches!(act, Act::Instead(Popup::Tool(Tool::SaveTrack(SavePart::Dates([from, to]))))
            if from.begins_s() < first.begins_s() && to == from)
    };
    crew.tap_on(earlier);
    crew.tap_on(save);
    assert_eq!(track(&crew).saved.len(), 1);
    crew.menu(|act| *act == window);
    crew.set("Track", "Selected Dates");
    crew.tap_on(save);
    assert_eq!(track(&crew).saved.len(), 2);

    crew.menu(|act| asks(act, "Delete all saved tracks?"));
    crew.confirm();
    assert!(track(&crew).saved.is_empty());
    crew.menu(|act| asks(act, "Clear the active track?"));
    crew.confirm();
    assert!(track(&crew).active.len() < entire);
}

#[test]
fn the_track_is_set_up_with_the_lines_of_the_map() {
    let mut crew = Crew::aboard();
    let lines = 5;
    crew.open(Popup::Setup(Setup::Map));
    let has = |crew: &Crew| crew.offers(|act| opens_list(act, "Track Log"));
    let tab = (0..=lines).find(|tab| {
        crew.unit.state.tabs.insert(Tabs::MapSetup, *tab);
        crew.look();
        has(&crew)
    });
    assert!(tab.is_some(), "no tab has the track log");
    crew.set("Track Log", "Hide");
    assert!(!crew.flier.suite.settings.map.track_log);
    crew.set("Track Log", "Show");
    assert!(crew.flier.suite.settings.map.track_log);
    crew.set("Track Record Mode", "Fill");
    assert_eq!(setup(&crew).record, RecordMode::Fill);
    crew.set("Track Color", "Cyan");
    assert_eq!(setup(&crew).colour, TrackColour::Cyan);

    crew.set("Track Interval", "Distance");
    crew.tap(&Act::Enter(Entry::Number(NumberFor::TrackEvery)));
    crew.enter("0.25");
    assert_eq!(setup(&crew).interval, TrackInterval::Distance(0.25));
    crew.set("Track Interval", "Time");
    crew.tap_on(|act| {
        matches!(act, Act::Send(Command::Set(Setting::Track(set)))
            if set.interval == TrackInterval::Time(35))
    });
    assert_eq!(setup(&crew).interval, TrackInterval::Time(35));

    crew.set("Track Vector", "Distance");
    crew.tap(&Act::Enter(Entry::Number(NumberFor::VectorLength)));
    crew.enter("7.5");
    assert_eq!(setup(&crew).vector, TrackVector::Distance(7.5));
    crew.set("Track Vector", "Time");
    crew.tap_on(|act| {
        matches!(act, Act::Send(Command::Set(Setting::Track(set)))
            if set.vector == TrackVector::Time(90))
    });
    assert_eq!(setup(&crew).vector, TrackVector::Time(90));
    crew.set("Track Vector", "Off");
    assert_eq!(setup(&crew).vector, TrackVector::Off);
}
