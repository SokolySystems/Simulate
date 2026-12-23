//! The engine strip, its page, lean assist and the crew alerts.

use sim3x_avionics::Command;
use sim3x_avionics::command::AlertCommand;
use sim3x_avionics::sensed::Sensed;
use sim3x_avionics::suite::afcs::AfcsKey;
use sim3x_avionics::suite::engine::EngineCommand;

use super::super::crew::Crew;
use super::Shot;
use crate::unit::Key;
use crate::unit::act::{Act, Entry, NumberFor, Page, Popup, Tabs, Tool};

pub(super) const SHOTS: &[Shot] = &[
    ("08-crew-alerts-new", |crew| {
        crew.flier.fault = sick_engine;
        crew.pass(3.0);
    }),
    ("08-crew-alerts-acknowledged", |crew| {
        crew.flier.fault = sick_engine;
        crew.pass(3.0);
        crew.flier.send(Command::Alert(AlertCommand::Acknowledge));
        crew.pass(1.0);
    }),
    ("08-crew-alerts-many", |crew| {
        many_alerts(crew);
    }),
    ("08-crew-alerts-window", |crew| {
        many_alerts(crew);
        crew.open(Popup::Tool(Tool::CrewAlerts));
    }),
    ("10-lean-assist-begun", |crew| {
        crew.flier
            .send(Command::Engine(EngineCommand::LeanAssist(true)));
        crew.pass(2.0);
        crew.open(Popup::LeanAssist);
    }),
    ("10-lean-assist-first-peak", |crew| {
        lean(crew, first_peak);
    }),
    ("10-lean-assist-last-peak", |crew| {
        lean(crew, last_peak);
        crew.open(Popup::LeanAssist);
    }),
    ("10-lean-assist-page", |crew| {
        lean(crew, last_peak);
        engine_page(crew, 0);
    }),
    ("10-lean-assist-page-enriched", |crew| {
        lean(crew, last_peak);
        crew.flier.fault = enriched;
        crew.pass(2.0);
        engine_page(crew, 0);
    }),
    ("28-engine-sick", |crew| {
        crew.flier.fault = sick_engine;
        crew.pass(3.0);
        engine_page(crew, 0);
    }),
    ("28-engine-no-sensors", |crew| {
        crew.flier.fault = |sensed| sensed.engine = Default::default();
        crew.pass(3.0);
        engine_page(crew, 0);
    }),
    ("28-engine-menu", |crew| {
        engine_page(crew, 1);
        crew.key(Key::Menu);
    }),
    ("28-engine-calibrate", |crew| {
        engine_page(crew, 1);
        crew.open(Popup::Tool(Tool::FlowCalibration));
    }),
    ("28-engine-flow-percent", |crew| {
        engine_page(crew, 1);
        crew.open(Popup::Tool(Tool::FlowCalibration));
        crew.tap(&Act::Enter(Entry::Number(NumberFor::FlowAdjustment)));
    }),
];

fn engine_page(crew: &mut Crew, tab: usize) {
    crew.unit.state.show(Page::Engine);
    crew.unit.state.tabs.insert(Tabs::Engine, tab);
    crew.look();
}

/// Leans until the exhaust is as `leaned` has it and then ten degrees cooler.
fn lean(crew: &mut Crew, leaned: fn(&mut Sensed)) {
    crew.flier
        .send(Command::Engine(EngineCommand::LeanAssist(true)));
    crew.pass(2.0);
    crew.flier.fault = |sensed| exhaust(sensed, [1_440.0, 1_470.0, 1_455.0, 1_430.0]);
    crew.pass(4.0);
    crew.flier.fault = leaned;
    crew.pass(4.0);
}

fn exhaust(sensed: &mut Sensed, egt_f: [f64; 4]) {
    sensed.engine.egt_f = egt_f.map(Some);
}

fn first_peak(sensed: &mut Sensed) {
    exhaust(sensed, [1_452.0, 1_448.0, 1_468.0, 1_441.0]);
}

fn last_peak(sensed: &mut Sensed) {
    exhaust(sensed, [1_418.0, 1_440.0, 1_429.0, 1_404.0]);
}

fn enriched(sensed: &mut Sensed) {
    exhaust(sensed, [1_405.0, 1_428.0, 1_411.0, 1_391.0]);
    sensed.engine.fuel_flow_gph = Some(11.6);
}

fn sick_engine(sensed: &mut sim3x_avionics::sensed::Sensed) {
    sensed.engine.oil_psi = Some(12.0);
    sensed.engine.volts = Some(23.0);
    sensed.engine.oil_f = Some(249.0);
    sensed.engine.fuel_left_gal = Some(3.0);
}

/// More than the window beside the instruments has rows for.
fn many_alerts(crew: &mut Crew) {
    crew.flier.send(Command::Afcs(AfcsKey::Protection));
    crew.flier.fault = |sensed| {
        sick_engine(sensed);
        sensed.engine.fuel_right_gal = Some(2.0);
        sensed.attitude = None;
        sensed.air = None;
    };
    crew.pass(3.0);
}
