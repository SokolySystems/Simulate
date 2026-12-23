//! The windows and the keypads.

use sim3x_avionics::Command;
use sim3x_avionics::command::TunerId;
use sim3x_avionics::navdata::ProcedureKind;
use sim3x_avionics::suite::fms::PlanCommand;

use super::super::crew::Crew;
use super::Shot;
use crate::unit::Key;
use crate::unit::act::{Act, Entry, NumberFor, Page, PointFor, Popup, Setup, Tabs, TextFor, Tool};

fn setup(crew: &mut Crew, page: Setup) {
    crew.open(Popup::Setup(page));
}

fn tool(crew: &mut Crew, tool: Tool) {
    crew.open(Popup::Tool(tool));
}

fn tab(crew: &mut Crew, popup: Popup, tabs: Tabs, tab: usize) {
    crew.unit.state.tabs.insert(tabs, tab);
    crew.open(popup);
}

fn keypad(crew: &mut Crew, entry: Entry) {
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
    ("42-setup-sound", |crew| setup(crew, Setup::Sound)),
    ("42-setup-units", |crew| setup(crew, Setup::Units)),
    ("42-setup-time", |crew| setup(crew, Setup::Time)),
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
    ("42-setup-position", |crew| setup(crew, Setup::Position)),
    ("42-setup-alarms", |crew| setup(crew, Setup::Alarms)),
    ("42-setup-airspace", |crew| setup(crew, Setup::Airspace)),
    ("42-setup-pfd", |crew| setup(crew, Setup::Pfd)),
    ("42-setup-transponder", |crew| {
        setup(crew, Setup::Transponder)
    }),
    ("42-setup-autopilot", |crew| setup(crew, Setup::Autopilot)),
    ("42-setup-director", |crew| setup(crew, Setup::Director)),
    ("42-setup-navigation", |crew| setup(crew, Setup::Navigation)),
    ("42-setup-keyboard", |crew| setup(crew, Setup::Keyboard)),
    ("43-audio-0", |crew| tab(crew, Popup::Audio, Tabs::Audio, 0)),
    ("43-audio-1", |crew| tab(crew, Popup::Audio, Tabs::Audio, 1)),
    ("43-audio-2", |crew| tab(crew, Popup::Audio, Tabs::Audio, 2)),
    ("43-find-frequency-0", |crew| {
        tab(crew, Popup::FindFrequency(TunerId::Com(0)), Tabs::Find, 0);
    }),
    ("43-find-frequency-1", |crew| {
        tab(crew, Popup::FindFrequency(TunerId::Com(0)), Tabs::Find, 1);
    }),
    ("43-find-frequency-2", |crew| {
        tab(crew, Popup::FindFrequency(TunerId::Com(0)), Tabs::Find, 2);
    }),
    ("43-tune-com", |crew| {
        keypad(crew, Entry::Frequency(TunerId::Com(0)))
    }),
    ("43-tune-nav", |crew| {
        keypad(crew, Entry::Frequency(TunerId::Nav(0)))
    }),
    ("43-transponder-code", |crew| keypad(crew, Entry::Code)),
    ("44-mode-controller", |crew| {
        crew.open(Popup::ModeController)
    }),
    ("44-vnav", |crew| crew.open(Popup::Vnav)),
    ("44-enter-heading", |crew| keypad(crew, Entry::Heading)),
    ("44-enter-altitude", |crew| keypad(crew, Entry::Altitude)),
    ("44-enter-baro", |crew| keypad(crew, Entry::Baro)),
    ("44-enter-course", |crew| keypad(crew, Entry::Course)),
    ("44-enter-minimums", |crew| keypad(crew, Entry::Minimums)),
    ("45-direct-to", |crew| crew.key(Key::DirectTo)),
    ("45-direct-to-find", |crew| {
        crew.open(Popup::Find(PointFor::Direct))
    }),
    ("45-type-a-waypoint", |crew| {
        keypad(crew, Entry::Point(PointFor::Direct));
        crew.tap(&Act::Key(crate::unit::act::KeyCap::Type('K')));
    }),
    ("45-plan-point", |crew| crew.open(Popup::PlanPoint(1))),
    ("45-plan-airway", |crew| {
        keypad(crew, Entry::Text(TextFor::Airway(0)))
    }),
    ("45-stored-plans", |crew| {
        crew.flier.send(Command::Plan(PlanCommand::Store(None)));
        tool(crew, Tool::StoredPlans);
    }),
    ("45-user-waypoints", |crew| {
        crew.flier
            .send(Command::Plan(PlanCommand::StoreUser(Box::new(
                sim3x_avionics::demo::point(
                    "FARM",
                    sim3x_avionics::navdata::PointKind::User,
                    200.0,
                    12.0,
                ),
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
