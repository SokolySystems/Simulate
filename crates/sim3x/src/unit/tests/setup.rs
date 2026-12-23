//! The setup pages: every row changes what it names.

use sim_glass::{MapContent, Point, pt};
use sim3x_avionics::command::{Command, RadioCommand, Setting, TunerId};
use sim3x_avionics::navdata::{Airspace, AirspaceClass};
use sim3x_avionics::suite::fms::{PlanCommand, PlanEdit};
use sim3x_avionics::suite::settings::{
    AlarmSetup, BacklightControl, ColourMode, DisplaySetup, Inset, LocationFormat, MapDatum,
    NextWaypointAlarm, PositionSetup, PressureUnit,
};

use super::bezel::set_display;
use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{
    Act, Entry, HazardAct, MapAct, NumberFor, Page, PointFor, Popup, Setup, Slider, Tool,
};
use crate::unit::position::written;

/// Opens the row called `title` and takes the choice called `name`.
fn choose(crew: &mut Crew, title: &str, name: &str) {
    crew.tap_on(|act| match act {
        Act::Open(Popup::Choices(choices)) => choices.title == title,
        _ => false,
    });
    let Some(Popup::Choices(choices)) = crew.top().cloned() else {
        panic!("{title} opened nothing");
    };
    let option = choices.options.iter().find(|(option, _)| option == name);
    let (_, act) = option.unwrap_or_else(|| panic!("no {name} for {title}"));
    crew.tap(act);
}

/// Where along `slider` a finger sets `part` of it.
fn along(crew: &Crew, slider: Slider, part: f32) -> Point {
    let hits = &crew.unit.hits;
    let hit = hits.iter().find(|hit| hit.action == Act::Slide(slider));
    let place = hit.unwrap().rect;
    pt(place.x + 14.0 + (place.w - 84.0) * part, place.centre().y)
}

fn display(crew: &Crew) -> DisplaySetup {
    crew.flier.suite.settings.display
}

fn alarms(crew: &Crew) -> AlarmSetup {
    crew.flier.suite.settings.alarms
}

#[test]
fn the_backlight_follows_the_finger_or_the_light_in_the_cockpit() {
    let mut crew = Crew::aboard();
    crew.open(Popup::Setup(Setup::Display));
    let places = [1.0, 0.7, 0.4].map(|part| along(&crew, Slider::Backlight, part));
    crew.finger(&places);
    assert!((crew.frame().brightness - 0.4).abs() < 0.011);
    // A finger that runs off the end leaves the screen readable.
    let end = along(&crew, Slider::Backlight, 0.2);
    crew.finger(&[end, pt(end.x - 400.0, end.y + 60.0)]);
    assert!((crew.frame().brightness - DisplaySetup::DIMMEST).abs() < 1e-6);

    // The cockpit has no dimmer wired to the display, so none is offered.
    crew.tap_on(|act| match act {
        Act::Open(Popup::Choices(choices)) => choices.title == "Backlight Control",
        _ => false,
    });
    assert_eq!(crew.lettered("Light Bus"), 0);
    crew.key(Key::Back);
    choose(&mut crew, "Backlight Control", "Photo Cell");
    assert_eq!(
        display(&crew).backlight_control,
        BacklightControl::PhotoCell
    );
    assert!(!crew.offers(|act| *act == Act::Slide(Slider::Backlight)));
    crew.flier.fault = |sensed| sensed.cockpit_lux = Some(20_000.0);
    crew.pass(0.2);
    let day = crew.frame().brightness;
    crew.flier.fault = |sensed| sensed.cockpit_lux = Some(5.0);
    crew.pass(0.2);
    let night = crew.frame().brightness;
    assert!(
        (day - 1.0).abs() < 1e-6 && (0.05..0.4).contains(&night),
        "{day} {night}"
    );

    crew.flier.fault = |sensed| sensed.light_bus = Some(0.3);
    crew.pass(0.2);
    choose(&mut crew, "Backlight Control", "Light Bus");
    assert!((crew.frame().brightness - 0.3).abs() < 1e-6);
}

#[test]
fn the_volume_of_messages_is_set_with_a_finger() {
    let mut crew = Crew::aboard();
    crew.open(Popup::Setup(Setup::Sound));
    let places = [0.8, 0.5, 0.25].map(|part| along(&crew, Slider::MessageVolume, part));
    crew.finger(&places);
    let volume = crew.flier.suite.settings.sound.messages;
    assert!((volume - 0.25).abs() < 0.011, "{volume}");
    assert!(crew.lettered("25%") > 0);
}

#[test]
fn the_sounds_are_turned_on_and_off() {
    let mut crew = Crew::aboard();
    crew.open(Popup::Setup(Setup::Sound));
    let mut off = crew.flier.suite.settings.sound;
    off.traffic_lost = false;
    crew.tap(&Act::Send(Command::Set(Setting::Sound(off))));
    assert!(!crew.flier.suite.settings.sound.traffic_lost);
    off.traffic_lost = true;
    crew.tap(&Act::Send(Command::Set(Setting::Sound(off))));
    assert!(crew.flier.suite.settings.sound.traffic_lost);
}

#[test]
fn a_picture_of_the_screen_is_asked_for_only_when_it_is_enabled() {
    let mut crew = Crew::aboard();
    crew.hold(Key::Menu);
    assert!(crew.unit.take_screenshot_request());
    assert!(!crew.unit.take_screenshot_request(), "once");
    const SAID: &str = "Screenshot saved to card";
    crew.pass(0.1);
    assert_eq!(crew.lettered(SAID), 0, "nothing is saved yet");
    crew.unit.screenshot_saved();
    crew.pass(0.1);
    assert_eq!(crew.lettered(SAID), 1);
    crew.pass(2.0);
    assert_eq!(crew.lettered(SAID), 1);
    crew.pass(1.5);
    assert_eq!(crew.lettered(SAID), 0);
    crew.open(Popup::Setup(Setup::Display));
    let mut setup = display(&crew);
    setup.screenshots = false;
    let act = Act::Send(Command::Set(Setting::Display(setup)));
    // It is the last row: the list is dragged up to it.
    let list = crew.place(|act| matches!(act, Act::Scroll(..))).unwrap();
    crew.finger(&[list, pt(list.x, list.y - 100.0), pt(list.x, list.y - 300.0)]);
    crew.tap(&act);
    crew.hold(Key::Menu);
    assert!(!crew.unit.take_screenshot_request());
}

#[test]
fn zoom_buttons_are_hidden_from_every_map() {
    let mut crew = Crew::aboard();
    crew.flier.suite.settings.pfd.insets = [Inset::Map, Inset::Traffic];
    let zooms = |act: &Act| {
        let traffic = matches!(act, Act::Hazard(HazardAct::ZoomTraffic(_)));
        traffic || matches!(act, Act::Map(MapAct::Zoom(_)) | Act::ZoomInset(..))
    };
    for shown in [true, false] {
        set_display(&mut crew, |display| display.zoom_buttons = shown);
        for page in [Page::Map, Page::Traffic] {
            crew.unit.state.show(page);
            crew.look();
            assert_eq!(crew.offers(zooms), shown, "{page:?}");
        }
        crew.unit.state.split = false;
        crew.look();
        assert_eq!(crew.offers(zooms), shown, "beside the compass");
    }
}

#[test]
fn the_altimeter_is_set_in_the_unit_of_the_chart() {
    let mut crew = Crew::aboard();
    for (name, unit, letters) in [
        ("Millibars (Mb)", PressureUnit::Millibars, "MB"),
        ("Hectopascals (HPa)", PressureUnit::Hectopascals, "HPA"),
    ] {
        crew.open(Popup::Setup(Setup::Units));
        choose(&mut crew, "Baro Pressure", name);
        assert_eq!(crew.flier.suite.settings.units.pressure, unit);
        crew.key(Key::Back);
        assert!(crew.lettered(letters) > 0, "{letters}");
        crew.tap(&Act::Enter(Entry::Baro));
        crew.enter("1000");
        let inhg = crew.flier.suite.selections.baro_inhg;
        assert!((inhg - 29.53).abs() < 0.01, "{inhg}");
    }
}

#[test]
fn local_time_is_set_by_the_quarter_of_an_hour() {
    let mut crew = Crew::aboard();
    crew.open(Popup::Setup(Setup::Time));
    choose(&mut crew, "Time Zone", "Manual");
    let offset = |crew: &Crew| crew.flier.suite.settings.time.offset_min;
    let before = offset(&crew).unwrap();
    let step = |crew: &mut Crew, by: i16| {
        let mut time = crew.flier.suite.settings.time;
        time.offset_min = Some(offset(crew).unwrap() + by);
        crew.tap(&Act::Send(Command::Set(Setting::Time(time))));
    };
    step(&mut crew, 15);
    step(&mut crew, 15);
    step(&mut crew, 15);
    assert_eq!(offset(&crew), Some(before + 45));
    step(&mut crew, -15);
    assert_eq!(offset(&crew), Some(before + 30));
    choose(&mut crew, "Time Zone", "Auto");
    assert_eq!(offset(&crew), None);
}

#[test]
fn positions_are_written_as_the_pilot_chose() {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Info);
    crew.look();
    let shown = |crew: &Crew, setup: PositionSetup| {
        let here = crew.flier.suite.sensed.gps.unwrap().at;
        written(here, setup)
            .iter()
            .all(|line| crew.lettered(line) == 1)
    };
    let usual = PositionSetup::default();
    assert!(shown(&crew, usual));
    crew.open(Popup::Setup(Setup::Position));
    choose(&mut crew, "Location Format", "UTM UPS");
    choose(&mut crew, "Map Datum", "NAD27 CONUS");
    let position = crew.flier.suite.settings.position;
    assert_eq!(
        (position.format, position.datum),
        (LocationFormat::Grid, MapDatum::Nad27)
    );
    crew.key(Key::Back);
    assert!(shown(&crew, position) && !shown(&crew, usual));
    // The menu of the page puts it back.
    crew.open(Popup::Setup(Setup::Position));
    crew.key(Key::Menu);
    crew.tap_on(|act| matches!(act, Act::SendClose(Command::Set(Setting::Position(_)))));
    assert_eq!(crew.flier.suite.settings.position, usual);
}

#[test]
fn the_next_waypoint_is_told_of_by_distance_or_by_time() {
    let mut crew = Crew::aboard();
    crew.open(Popup::Setup(Setup::Alarms));
    let stepped = |crew: &mut Crew, seconds: u16| {
        let mut changed = alarms(crew);
        changed.next_waypoint = NextWaypointAlarm::Time(seconds);
        crew.tap(&Act::Send(Command::Set(Setting::Alarms(changed))));
    };
    stepped(&mut crew, 20);
    stepped(&mut crew, 25);
    stepped(&mut crew, 20);
    assert_eq!(alarms(&crew).next_waypoint, NextWaypointAlarm::Time(20));
    choose(&mut crew, "Next Waypoint", "Distance");
    crew.tap(&Act::Enter(Entry::Number(NumberFor::WaypointDistance)));
    crew.enter("2.5");
    assert_eq!(
        alarms(&crew).next_waypoint,
        NextWaypointAlarm::Distance(2.5)
    );
    choose(&mut crew, "Next Waypoint", "Off");
    assert_eq!(alarms(&crew).next_waypoint, NextWaypointAlarm::Off);
}

#[test]
fn changing_tanks_is_called_for_by_time_and_by_what_was_burnt() {
    let mut crew = Crew::aboard();
    crew.open(Popup::Setup(Setup::Alarms));
    let put = |crew: &mut Crew, change: fn(&mut AlarmSetup)| {
        let mut changed = alarms(crew);
        change(&mut changed);
        crew.tap(&Act::Send(Command::Set(Setting::Alarms(changed))));
    };
    put(&mut crew, |alarms| alarms.fuel_tank_min = Some(30));
    put(&mut crew, |alarms| alarms.fuel_tank_min = Some(35));
    put(&mut crew, |alarms| alarms.fuel_tank_min = Some(30));
    put(&mut crew, |alarms| alarms.fuel_tank_gal = Some(5.0));
    crew.tap(&Act::Enter(Entry::Number(NumberFor::TankFuel)));
    crew.enter("7.5");
    crew.tap(&Act::Enter(Entry::Number(NumberFor::TankInterval)));
    crew.enter("45");
    let set = alarms(&crew);
    assert_eq!(
        (set.fuel_tank_min, set.fuel_tank_gal),
        (Some(45), Some(7.5))
    );
}

/// Whether the crew is told of an airspace of `class` round the aircraft while the switch at
/// `index` of the airspace alarms alone is turned to `on` by hand.
fn told_of_airspace(index: usize, class: AirspaceClass, on: bool) -> bool {
    let mut crew = Crew::aboard();
    let mut others = alarms(&crew);
    others.airspace = [!on; 7];
    crew.flier.send(Command::Set(Setting::Alarms(others)));
    let here = crew.flier.at;
    let outline = [45.0, 135.0, 225.0, 315.0].map(|course| here.moved(course, 20.0));
    crew.flier.world.airspaces = vec![Airspace {
        name: "TEST AIRSPACE".to_owned(),
        class,
        floor_ft: 0.0,
        ceiling_ft: 18_000.0,
        agency: None,
        outline: outline.to_vec(),
    }];
    crew.open(Popup::Setup(Setup::Airspace));
    let mut changed = others;
    changed.airspace[index] = on;
    crew.tap(&Act::Send(Command::Set(Setting::Alarms(changed))));
    assert_eq!(alarms(&crew), changed);
    // What was told before the switch was touched does not count.
    crew.flier.suite.alerts.messages.clear();
    crew.pass(11.0);
    let messages = &crew.flier.suite.alerts.messages;
    messages
        .iter()
        .any(|told| told.text.contains("TEST AIRSPACE"))
}

#[test]
fn each_airspace_has_its_own_alarm() {
    let classes = [
        AirspaceClass::B,
        AirspaceClass::C,
        AirspaceClass::D,
        AirspaceClass::Restricted,
        AirspaceClass::Military,
        AirspaceClass::Other,
        AirspaceClass::EuroAirway,
    ];
    for (index, class) in classes.into_iter().enumerate() {
        assert!(told_of_airspace(index, class, true), "{class:?}");
        assert!(!told_of_airspace(index, class, false), "{class:?}");
    }
}

#[test]
fn databases_turn_yellow_the_day_they_expire() {
    let mut crew = Crew::at_startup();
    assert!(crew.lettered("Expires 31-DEC-2027") > 0);
    assert!(crew.lettered("ADVISORY ONLY") > 0);
    crew.unit.pass_startup();
    crew.key(Key::Menu);
    crew.key(Key::Menu);
    crew.tap(&Act::Open(Popup::Tool(Tool::More)));
    crew.tap(&Act::Open(Popup::Tool(Tool::Databases)));
    assert!(crew.lettered("Expires 31-DEC-2027") > 0);
    let now = crew.flier.suite.sensed.utc_s.unwrap() as i64;
    crew.flier.world.editions[0].expires_utc_s = Some(now + 5);
    crew.pass(3.0);
    assert_eq!(crew.lettered("Expired"), 0);
    crew.pass(5.0);
    assert!(crew.lettered("Expired 31-DEC-2027") > 0);
    // BACK returns to the tools it was opened from.
    crew.key(Key::Back);
    assert_eq!(crew.top(), Some(&Popup::Tool(Tool::More)));
}

#[test]
fn a_side_that_is_wiped_takes_no_touch() {
    let mut crew = Crew::aboard();
    crew.open(Popup::Tool(Tool::More));
    let clean = |right| Popup::Tool(Tool::Cleaning { right });
    crew.tap(&Act::Open(clean(true)));
    let standby = crew.flier.suite.radios.com[0].standby_khz;
    for x in [60.0, 400.0, 700.0, 1_200.0] {
        for y in [30.0, 300.0, 740.0] {
            crew.finger(&[pt(x, y)]);
        }
    }
    assert_eq!(crew.top(), Some(&clean(true)));
    assert_eq!(crew.flier.suite.radios.com[0].standby_khz, standby);
    crew.key(Key::Menu);
    assert_eq!(crew.top(), Some(&clean(false)));
    crew.key(Key::Back);
    assert_eq!(crew.top(), Some(&Popup::Tool(Tool::More)));
}

#[test]
fn the_small_lists_beside_the_compass_scroll_under_a_finger() {
    let mut crew = Crew::aboard();
    for index in 0..12 {
        let ident = format!("X{index}");
        let point = sim3x_avionics::demo::point(
            &ident,
            sim3x_avionics::navdata::PointKind::User,
            90.0,
            20.0 + 5.0 * f64::from(index),
        );
        let end = crew.flier.suite.fms.plan.points.len();
        let insert = PlanEdit::Insert(end, Box::new(point));
        crew.flier.send(Command::Plan(PlanCommand::Edit(insert)));
    }
    crew.hold(Key::Back);
    crew.flier.suite.settings.pfd.insets = [Inset::FlightPlan, Inset::NearestAirports];
    crew.pass(0.2);
    let last = "X11";
    assert_eq!(crew.lettered(last), 0, "beneath the edge");
    let plan = crew.place(|act| *act == Act::Show(Page::Plan)).unwrap();
    for _ in 0..3 {
        crew.finger(&[plan, pt(plan.x, plan.y - 60.0), pt(plan.x, plan.y - 140.0)]);
    }
    assert!(!crew.unit.state.split, "dragging opens nothing");
    assert!(crew.lettered(last) > 0);
    // A touch on an airport opens it.
    crew.tap_on(|act| matches!(act, Act::Take(PointFor::Look, _)));
    assert_eq!(
        (crew.unit.state.split, crew.unit.state.page),
        (true, Page::Waypoint)
    );
}

/// What the map or chart beneath the page is asked for: drawn for the night or not.
fn dark(crew: &Crew) -> bool {
    let mut maps = crew.frame().sheets.iter().flat_map(|sheet| &sheet.maps);
    match maps.next_back().unwrap().content {
        MapContent::TopDown(view) => view.detail.night,
        MapContent::Chart(view) => view.night,
        MapContent::Conformal(_) => panic!("the ground ahead"),
    }
}

#[test]
fn maps_and_charts_are_coloured_for_the_night_apart() {
    let mut crew = Crew::aboard();
    crew.open(Popup::Setup(Setup::Display));
    choose(&mut crew, "Map Color Mode", "Night");
    crew.key(Key::Back);
    assert!(dark(&crew));
    crew.unit.state.show(Page::Charts);
    crew.look();
    assert!(!dark(&crew));
    crew.open(Popup::Setup(Setup::Display));
    choose(&mut crew, "Map Color Mode", "Day");
    choose(&mut crew, "Chart Color Mode", "Night");
    crew.key(Key::Back);
    assert!(dark(&crew));
    crew.unit.state.show(Page::Map);
    crew.look();
    assert!(!dark(&crew));
}

#[test]
fn the_colours_change_by_themselves_with_the_local_time() {
    let mut crew = Crew::aboard();
    set_display(&mut crew, |display| {
        display.map_colours = ColourMode::Auto;
    });
    let hours_east = crew.flier.suite.sensed.gps.unwrap().at.lon_deg / 15.0;
    for (local, night) in [(3.0, true), (8.0, false), (14.0, false), (22.0, true)] {
        let utc = (local - hours_east).rem_euclid(24.0) * 3_600.0;
        crew.flier.suite.sensed.utc_s = Some(1_799_971_200.0 + utc);
        crew.look();
        assert_eq!(dark(&crew), night, "{local} h");
    }
}

#[test]
fn no_touch_of_a_window_reaches_a_radio_beneath() {
    let mut crew = Crew::aboard();
    crew.open(Popup::Tool(Tool::Cleaning { right: true }));
    let swap = Act::Send(Command::Radio(RadioCommand::Swap(TunerId::Com(0))));
    assert!(!crew.offers(|act| *act == swap));
}
