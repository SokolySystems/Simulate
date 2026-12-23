//! The engine strip, its page, the fuel computer and the crew alerts.

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::sensed::Sensed;
use sim3x_avionics::suite::afcs::AfcsKey;
use sim3x_avionics::suite::engine::EngineCommand;
use sim3x_avionics::suite::settings::{DataField, FuelField};

use super::crew::Crew;
use crate::unit::Key;
use crate::unit::act::{Act, Entry, NumberFor, Page, Popup, Tabs, Tool};

fn on_page(tab: usize) -> Crew {
    let mut crew = Crew::aboard();
    crew.unit.state.show(Page::Engine);
    crew.unit.state.tabs.insert(Tabs::Engine, tab);
    crew.pass(0.2);
    crew
}

fn exhaust(sensed: &mut Sensed, egt_f: [f64; 4]) {
    sensed.engine.egt_f = egt_f.map(Some);
}

#[test]
fn the_fuel_is_set_by_the_gallon_and_typed() {
    let mut crew = on_page(1);
    let remaining = |crew: &Crew| crew.flier.suite.engine.fuel_remaining().unwrap();
    let before = remaining(&crew);
    let nudge = |act: &Act, more: bool, now: f64| match act {
        Act::Send(Command::Engine(EngineCommand::FuelRemaining(gal))) => (*gal > now) == more,
        _ => false,
    };
    crew.tap_on(|act| nudge(act, false, before));
    crew.tap_on(|act| nudge(act, false, before - 1.0));
    crew.tap_on(|act| nudge(act, true, before - 2.0));
    assert!((remaining(&crew) - before + 1.0).abs() < 0.05);
    crew.tap(&Act::Enter(Entry::Number(NumberFor::FuelRemaining)));
    crew.enter("30");
    assert!((remaining(&crew) - 30.0).abs() < 0.05);

    let used = |crew: &Crew| crew.flier.suite.engine.fuel_used_gal;
    let before = used(&crew);
    crew.tap_on(|act| match act {
        Act::Send(Command::Engine(EngineCommand::FuelUsed(gal))) => *gal > before,
        _ => false,
    });
    assert!((used(&crew) - before - 1.0).abs() < 0.05);
    crew.tap(&Act::Send(Command::Engine(EngineCommand::ResetUsed)));
    assert!(used(&crew) < 0.05);
}

#[test]
fn what_the_fuel_is_good_for_stands_beside_it() {
    let crew = on_page(1);
    let suite = &crew.flier.suite;
    let sensors = &suite.sensed.engine;
    let hours = suite.engine.endurance_h(sensors).unwrap();
    let range = hours * suite.flight.tas_kt.unwrap();
    assert_eq!(crew.lettered(&format!("{range:.0}")), 1, "{range}");
    let over_ground = suite.sensed.gps.unwrap().ground_speed_kt;
    let economy = over_ground / suite.engine.flow_gph(sensors).unwrap();
    assert_eq!(crew.lettered(&format!("{economy:.1}")), 1, "{economy}");
    assert_eq!(crew.lettered("mpg"), 1);
}

#[test]
fn the_fuel_timer_counts_minutes_and_seconds_since_the_last_reminder() {
    let mut crew = Crew::aboard();
    let mut bar = crew.flier.suite.settings.data_bar.clone();
    bar.fields[0] = DataField::Fuel(FuelField::TankTimer);
    crew.flier.send(Command::Set(Setting::DataBar(bar)));
    let mut alarms = crew.flier.suite.settings.alarms;
    alarms.fuel_tank_min = Some(5);
    crew.flier.send(Command::Set(Setting::Alarms(alarms)));
    let written = |crew: &Crew| {
        let seconds = crew.flier.suite.tanks.elapsed_s as u64;
        (seconds, format!("{:02}:{:02}", seconds / 60, seconds % 60))
    };
    let (begun, _) = written(&crew);
    crew.pass(130.0);
    let (seconds, text) = written(&crew);
    assert!((begun + 129..=begun + 131).contains(&seconds));
    assert!(crew.lettered(&text) > 0, "{text}");
    crew.pass(180.0);
    let (seconds, text) = written(&crew);
    assert!(seconds < 60, "it began again with the reminder: {text}");
    assert!(crew.lettered(&text) > 0, "{text}");
}

#[test]
fn the_flow_is_calibrated_from_the_menu_by_percent() {
    let mut crew = on_page(1);
    crew.key(Key::Menu);
    crew.tap_on(|act| match act {
        Act::Instead(popup) | Act::Open(popup) => *popup == Popup::Tool(Tool::FlowCalibration),
        _ => false,
    });
    let flow = |crew: &Crew| {
        let suite = &crew.flier.suite;
        suite.engine.flow_gph(&suite.sensed.engine).unwrap()
    };
    let before = flow(&crew);
    crew.tap(&Act::Enter(Entry::Number(NumberFor::FlowAdjustment)));
    crew.enter("10");
    assert!((flow(&crew) / before - 1.1).abs() < 0.02);
    assert!(crew.lettered("+10.0%") > 0);
    // More than the sensor can be wrong by is refused, and says what is not.
    crew.tap(&Act::Enter(Entry::Number(NumberFor::FlowAdjustment)));
    crew.enter("300");
    assert!(crew.unit.state.refused.is_some());
    assert!((flow(&crew) / before - 1.1).abs() < 0.02);
}

#[test]
fn lean_assist_tells_how_far_each_cylinder_is_from_its_peak() {
    let mut crew = on_page(0);
    crew.tap(&Act::Send(Command::Engine(EngineCommand::LeanAssist(true))));
    crew.pass(1.0);
    crew.flier.fault = |sensed| exhaust(sensed, [1_440.0, 1_470.0, 1_455.0, 1_430.0]);
    crew.pass(4.0);
    crew.flier.fault = |sensed| exhaust(sensed, [1_410.0, 1_425.0, 1_435.0, 1_408.0]);
    crew.pass(4.0);
    // On the page and, for the cylinder nearest to its peak, on the strip.
    assert_eq!(crew.lettered("-20"), 2);
    assert_eq!((crew.lettered("-30"), crew.lettered("-45")), (1, 1));
    // Enriched, it goes over the peak it had found.
    crew.flier.fault = |sensed| exhaust(sensed, [1_452.0, 1_425.0, 1_435.0, 1_408.0]);
    crew.pass(1.0);
    assert!(crew.lettered("+12") > 0);
}

#[test]
fn what_no_sensor_gives_is_crossed_out() {
    let mut crew = on_page(0);
    let whole = crew.scene_bytes();
    assert_eq!(crew.lettered("28.1"), 2, "on the strip and on the page");
    crew.flier.fault = |sensed| sensed.engine.volts = None;
    crew.pass(1.0);
    assert_eq!(crew.lettered("28.1"), 0);
    assert_ne!(crew.scene_bytes(), whole);
}

#[test]
fn a_value_in_the_red_flashes() {
    let mut crew = on_page(0);
    crew.flier.fault = |sensed| sensed.engine.volts = Some(23.0);
    crew.pass(1.0);
    let mut seen = [0_usize; 2];
    for _ in 0..20 {
        crew.pass(0.1);
        seen[usize::from(crew.lettered("23.0") > 0)] += 1;
    }
    assert!(seen[0] > 3 && seen[1] > 3, "{seen:?}");
}

#[test]
fn the_hours_stand_at_the_foot_of_the_page() {
    let crew = on_page(0);
    let engine = &crew.flier.suite.engine;
    for hours in [
        format!("Engine Hours {:.1}", engine.tach_h),
        format!("Total Hours {:.1}", engine.total_h),
    ] {
        assert_eq!(crew.lettered(&hours), 1, "{hours}");
    }
}

#[test]
fn alerts_that_find_no_room_are_read_in_a_window() {
    let mut crew = Crew::aboard();
    crew.flier.send(Command::Afcs(AfcsKey::Protection));
    crew.flier.fault = |sensed| {
        let engine = &mut sensed.engine;
        engine.oil_psi = Some(12.0);
        engine.oil_f = Some(249.0);
        engine.volts = Some(23.0);
        engine.fuel_left_gal = Some(3.0);
        engine.fuel_right_gal = Some(2.0);
    };
    crew.pass(3.0);
    let every = Popup::Tool(Tool::CrewAlerts);
    let from_the_instruments = |act: &Act| match act {
        Act::All(acts) => acts.contains(&Act::Open(every.clone())),
        _ => false,
    };
    assert_eq!(crew.flier.suite.alerts.crew.len(), 6);
    assert!(!crew.offers(from_the_instruments), "all of them fit");
    crew.flier.fault = |sensed| {
        let engine = &mut sensed.engine;
        engine.oil_psi = Some(12.0);
        engine.oil_f = Some(249.0);
        engine.volts = Some(23.0);
        engine.fuel_left_gal = Some(3.0);
        engine.fuel_right_gal = Some(2.0);
        sensed.attitude = None;
        sensed.air = None;
    };
    crew.pass(3.0);
    let alerts = crew.flier.suite.alerts.crew.clone();
    assert_eq!(alerts.len(), 8, "{alerts:?}");
    let last = &alerts[7].text;
    assert_eq!(crew.lettered(last), 0, "{last}");
    crew.tap_on(from_the_instruments);
    assert_eq!(crew.top(), Some(&every));
    let alerts = &crew.flier.suite.alerts.crew;
    assert!(alerts.iter().all(|alert| alert.acknowledged));
    for alert in alerts {
        assert!(crew.lettered(&alert.text) > 0, "{}", alert.text);
    }
    // The tools lead to the same window.
    crew.key(Key::Back);
    crew.open(Popup::Tool(Tool::More));
    crew.tap(&Act::Open(every.clone()));
    assert_eq!(crew.top(), Some(&every));
}

#[test]
fn the_attitude_tells_how_far_its_reference_has_aligned() {
    let mut crew = Crew::aboard();
    crew.flier.fault = |sensed| {
        sensed.attitude = None;
        sensed.aligning = Some(0.4);
    };
    crew.pass(0.5);
    let said = ["ALIGNING", "KEEP WINGS LEVEL"].map(|words| crew.lettered(words));
    assert_eq!(said, [1, 1]);
    crew.flier.fault = |sensed| sensed.attitude = None;
    crew.pass(0.5);
    assert_eq!(crew.lettered("ALIGNING"), 0, "it has failed");
    crew.flier.fault = |_| {};
    crew.pass(0.5);
    assert_eq!(crew.lettered("ALIGNING"), 0);
}
