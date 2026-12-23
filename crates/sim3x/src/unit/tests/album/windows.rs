//! The windows and the keypads.

use sim3x_avionics::Command;
use sim3x_avionics::command::Setting;
use sim3x_avionics::navdata::ProcedureKind;
use sim3x_avionics::suite::fms::{PlanCommand, StoredCommand, UserCommand};
use sim3x_avionics::suite::settings::{AlarmSetup, NextWaypointAlarm, Side};

use sim_glass::pt;

use super::super::bezel::set_display;
use super::super::crew::Crew;
use super::Shot;
use crate::unit::Key;
use crate::unit::act::{
    Act, Entry, NumberFor, Page, PlanWindow, PointFor, Popup, Setup, Tabs, TextFor, Tool,
};

fn setup(crew: &mut Crew, page: Setup) {
    crew.open(Popup::Setup(page));
}

/// Scrolls what the window lists.
fn lower(crew: &mut Crew, by: f32) {
    let from = crew.place(|act| matches!(act, Act::Scroll(..))).unwrap();
    crew.finger(&[from, pt(from.x, from.y - by / 2.0), pt(from.x, from.y - by)]);
}

fn tool(crew: &mut Crew, tool: Tool) {
    crew.open(Popup::Tool(tool));
}

pub(super) fn tab(crew: &mut Crew, popup: Popup, tabs: Tabs, tab: usize) {
    crew.unit.state.tabs.insert(tabs, tab);
    crew.open(popup);
}

pub(super) fn keypad(crew: &mut Crew, entry: Entry) {
    let Crew { unit, flier, .. } = crew;
    let act = Act::Enter(entry);
    unit.act(act, &flier.suite, &flier.world, &mut Vec::new());
    crew.look();
}

fn menu_of(crew: &mut Crew, page: Page) {
    crew.unit.state.show(page);
    crew.look();
    crew.open(Popup::PageMenu);
}

pub(super) const SHOTS: &[Shot] = &[
    ("40-start-up", |crew| *crew = Crew::at_startup()),
    ("40-start-up-aligning", |crew| {
        crew.flier.fault = |sensed| {
            sensed.attitude = None;
            sensed.aligning = Some(0.6);
        };
        crew.pass(1.0);
    }),
    ("40-engine-strip-right", |crew| {
        set_display(crew, |display| display.engine_side = Side::Right);
    }),
    ("40-engine-strip-right-full", |crew| {
        set_display(crew, |display| display.engine_side = Side::Right);
        crew.hold(Key::Back);
    }),
    ("40-main-menu", |crew| crew.open(Popup::MainMenu)),
    ("40-select-page", |crew| crew.open(Popup::SelectPage)),
    ("40-pfd-options", |crew| {
        crew.hold(Key::Back);
        crew.key(Key::Menu);
    }),
    ("40-messages", |crew| crew.open(Popup::Messages)),
    ("40-timer", |crew| crew.open(Popup::Timer)),
    ("41-menu-map", |crew| menu_of(crew, Page::Map)),
    ("41-menu-charts", |crew| menu_of(crew, Page::Charts)),
    ("41-menu-waypoint", |crew| menu_of(crew, Page::Waypoint)),
    ("41-menu-plan", |crew| menu_of(crew, Page::Plan)),
    ("41-menu-weather", |crew| menu_of(crew, Page::Weather)),
    ("41-menu-terrain", |crew| menu_of(crew, Page::Terrain)),
    ("41-menu-traffic", |crew| menu_of(crew, Page::Traffic)),
    ("41-menu-info", |crew| menu_of(crew, Page::Info)),
    ("41-menu-engine", |crew| menu_of(crew, Page::Engine)),
    ("41-menu-checklists", |crew| menu_of(crew, Page::Checklists)),
    ("42-setup-menu", |crew| crew.open(Popup::SetupMenu)),
    ("42-setup-data-bar", |crew| setup(crew, Setup::DataBar)),
    ("42-setup-display", |crew| setup(crew, Setup::Display)),
    ("42-setup-display-lower", |crew| {
        setup(crew, Setup::Display);
        lower(crew, 400.0);
    }),
    ("42-setup-sound", |crew| setup(crew, Setup::Sound)),
    ("42-setup-units", |crew| setup(crew, Setup::Units)),
    ("42-setup-time", |crew| setup(crew, Setup::Time)),
    ("42-setup-time-manual", |crew| {
        let mut time = crew.flier.suite.settings.time;
        time.offset_min = Some(-285);
        crew.flier.send(Command::Set(Setting::Time(time)));
        crew.pass(0.1);
        setup(crew, Setup::Time);
    }),
    ("42-setup-map-0", |crew| {
        tab(crew, Popup::Setup(Setup::Map), Tabs::MapSetup, 0);
    }),
    ("42-setup-map-1", |crew| {
        tab(crew, Popup::Setup(Setup::Map), Tabs::MapSetup, 1);
    }),
    ("42-setup-map-2", |crew| {
        tab(crew, Popup::Setup(Setup::Map), Tabs::MapSetup, 2);
    }),
    ("42-setup-map-3", |crew| {
        tab(crew, Popup::Setup(Setup::Map), Tabs::MapSetup, 3);
    }),
    ("42-setup-map-4", |crew| {
        tab(crew, Popup::Setup(Setup::Map), Tabs::MapSetup, 4);
    }),
    ("42-setup-map-5", |crew| {
        tab(crew, Popup::Setup(Setup::Map), Tabs::MapSetup, 5);
    }),
    ("42-setup-map-6", |crew| {
        tab(crew, Popup::Setup(Setup::Map), Tabs::MapSetup, 6);
    }),
    ("42-setup-map-7", |crew| {
        tab(crew, Popup::Setup(Setup::Map), Tabs::MapSetup, 7);
    }),
    ("42-setup-position", |crew| setup(crew, Setup::Position)),
    ("42-setup-position-menu", |crew| {
        setup(crew, Setup::Position);
        crew.key(Key::Menu);
    }),
    ("42-setup-alarms", |crew| setup(crew, Setup::Alarms)),
    ("42-setup-alarms-on", |crew| {
        crew.flier.send(Command::Set(Setting::Alarms(AlarmSetup {
            arrival_nm: Some(1.0),
            next_waypoint: NextWaypointAlarm::Time(30),
            fuel_tank_min: Some(30),
            fuel_tank_gal: Some(5.0),
            ..AlarmSetup::default()
        })));
        crew.pass(0.1);
        setup(crew, Setup::Alarms);
    }),
    ("42-setup-airspace", |crew| setup(crew, Setup::Airspace)),
    ("42-setup-pfd", |crew| setup(crew, Setup::Pfd)),
    ("42-setup-transponder", |crew| {
        setup(crew, Setup::Transponder)
    }),
    ("42-setup-autopilot", |crew| setup(crew, Setup::Autopilot)),
    ("42-setup-director", |crew| setup(crew, Setup::Director)),
    ("42-setup-navigation", |crew| setup(crew, Setup::Navigation)),
    ("42-setup-keyboard", |crew| setup(crew, Setup::Keyboard)),
    ("44-mode-controller", |crew| {
        crew.open(Popup::ModeController)
    }),
    ("44-vnav", |crew| crew.open(Popup::Vnav)),
    ("44-enter-heading", |crew| keypad(crew, Entry::Heading)),
    ("44-enter-altitude", |crew| keypad(crew, Entry::Altitude)),
    ("44-enter-baro", |crew| keypad(crew, Entry::Baro)),
    ("44-enter-minimums", |crew| keypad(crew, Entry::Minimums)),
    ("45-direct-to", |crew| crew.key(Key::DirectTo)),
    ("45-direct-to-find", |crew| {
        crew.open(Popup::Find(PointFor::Direct))
    }),
    ("45-type-a-waypoint", |crew| {
        keypad(crew, Entry::Point(PointFor::Direct));
        crew.tap(&Act::Key(crate::unit::act::KeyCap::Type('K')));
    }),
    ("45-plan-point", |crew| {
        crew.open(Popup::Plan(PlanWindow::Point(1)))
    }),
    ("45-plan-airway", |crew| {
        keypad(crew, Entry::Text(TextFor::Airway(0)))
    }),
    ("45-stored-plans", |crew| {
        crew.flier
            .send(Command::Plan(PlanCommand::Stored(StoredCommand::Save(
                None,
            ))));
        tool(crew, Tool::StoredPlans);
    }),
    ("45-user-waypoints", |crew| {
        crew.flier
            .send(Command::Plan(PlanCommand::User(UserCommand::Store(
                Box::new(sim3x_avionics::demo::point(
                    "FARM",
                    sim3x_avionics::navdata::PointKind::User,
                    200.0,
                    12.0,
                )),
            ))));
        tool(crew, Tool::UserPoints);
    }),
    ("46-procedures", |crew| {
        crew.open(Popup::Procedures {
            airport: "KTST".to_owned(),
            kind: ProcedureKind::Approach,
        });
    }),
    ("46-approach", |crew| {
        crew.open(Popup::Procedure {
            airport: "KTST".to_owned(),
            key: "I09".to_owned(),
        });
    }),
    ("47-track-log", |crew| tool(crew, Tool::TrackLog)),
    ("47-flight-log", |crew| tool(crew, Tool::FlightLog)),
    ("47-weight-and-balance", |crew| {
        tool(crew, Tool::WeightBalance)
    }),
    ("47-databases", |crew| tool(crew, Tool::Databases)),
    ("47-databases-expired", |crew| {
        for edition in &mut crew.flier.world.editions {
            edition.expires_utc_s = Some(1_700_000_000);
        }
        tool(crew, Tool::Databases);
    }),
    ("47-screenshot-saved", |crew| crew.unit.screenshot_saved()),
    ("47-more-tools", |crew| tool(crew, Tool::More)),
    ("47-screen-cleaning-left", |crew| {
        tool(crew, Tool::Cleaning { right: false });
    }),
    ("47-screen-cleaning-right", |crew| {
        tool(crew, Tool::Cleaning { right: true });
    }),
    ("47-checklist", |crew| crew.open(Popup::Checklist(0))),
    ("47-fuel-remaining", |crew| {
        keypad(crew, Entry::Number(NumberFor::FuelRemaining));
    }),
    ("47-actual-fuel", |crew| {
        keypad(crew, Entry::Number(NumberFor::ActualFuel));
    }),
    ("47-choose-a-bar-field", |crew| {
        crew.open(Popup::BarField(0))
    }),
];
