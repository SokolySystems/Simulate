//! Flight plans, the approach in them, and what is found, entered and stored.

use sim3x_avionics::Command;
use sim3x_avionics::suite::fms::{CardCommand, PlanCommand, PlanEdit, PlanSource, StoredCommand};

use super::super::crew::Crew;
use super::Shot;
use crate::unit::Key;
use crate::unit::act::{
    Act, CardWindow, DraftAct, Entry, KeyCap, MapAct, Nearest, Pad, Page, PlaceFor, PlanWindow,
    PointFor, PointWindow, Popup, Tabs, Tool,
};
use crate::unit::planning::Worked;
use sim_glass::pt;

fn plan(crew: &mut Crew, command: PlanCommand) {
    crew.flier.send(Command::Plan(command));
}

/// Loads the approach to the field.
fn load(crew: &mut Crew, activate: bool) {
    let load = PlanCommand::Load {
        airport: "KTST".to_owned(),
        key: "R09".to_owned(),
        transition: Some("ALPHA".to_owned()),
        activate,
    };
    plan(crew, load);
    crew.unit.state.show(Page::Plan);
}

/// Keeps the active plan, worked out for the pilot's speed and fuel flow.
fn save(crew: &mut Crew) {
    plan(crew, PlanCommand::Stored(StoredCommand::Save(None)));
    for edit in [PlanEdit::Fuel(Some(10.0)), PlanEdit::Speed(Some(120.0))] {
        plan(crew, PlanCommand::Stored(StoredCommand::Edit(0, edit)));
    }
}

/// Marks the place in the middle of the map, and opens the window of the new waypoint, or
/// the symbols it can have.
fn user_window(crew: &mut Crew, symbols: bool) {
    crew.finger(&[pt(900.0, 250.0)]);
    let stores = |act: &Act| matches!(act, Act::All(acts) if matches!(acts.as_slice(), [_, Act::Open(Popup::Point(_))]));
    crew.tap_on(stores);
    if symbols {
        crew.tap_on(|act| matches!(act, Act::Open(Popup::Point(PointWindow::Symbols(_)))));
    }
}

/// Puts a memory card with some files into the unit.
fn card(crew: &mut Crew) {
    let files = ["COAST.FPL", "KTST-KFAR.fpl", "waypoints.gpx"];
    let files = files.map(str::to_owned).to_vec();
    plan(crew, PlanCommand::Card(CardCommand::Inserted(files)));
}

/// Begins to change the active plan on the map, and touches the first leg `beside` it.
fn on_map(crew: &mut Crew, beside: Option<[f32; 2]>) {
    crew.unit.state.show(Page::Plan);
    crew.key(Key::Menu);
    crew.tap(&Act::Draft(DraftAct::Begin));
    crew.pass(3.0);
    let Some([x, y]) = beside else { return };
    let map = crew.unit.projection.unwrap();
    let points = &crew.flier.suite.fms.plan.points;
    let [a, b] =
        [&points[0], &points[1]].map(|p| map.project(p.point.at.lat_deg, p.point.at.lon_deg));
    crew.finger(&[pt(f32::midpoint(a.x, b.x) + x, f32::midpoint(a.y, b.y) + y)]);
}

/// Looks up a waypoint and turns to a tab of its page.
fn look(crew: &mut Crew, ident: &str, tab: usize) {
    crew.unit.state.show(Page::Waypoint);
    crew.look();
    crew.tap(&Act::Enter(Entry::Point(PointFor::Look)));
    crew.enter(ident);
    crew.unit.state.tabs.insert(Tabs::Waypoint, tab);
}

/// The columns of a leg's fuel and of the fuel from the start.
const FUEL: usize = 5 + 8 * 5;

pub(super) const SHOTS: &[Shot] = &[
    ("23-plan-internal", |crew| {
        plan(crew, PlanCommand::Source(PlanSource::Internal));
        crew.unit.state.show(Page::Plan);
    }),
    ("23-plan-on-the-ground", |crew| {
        crew.flier.fault = |sensed| sensed.on_ground = true;
        crew.unit.state.tabs.insert(Tabs::Plan, FUEL);
        crew.unit.state.show(Page::Plan);
        plan(crew, PlanCommand::Edit(PlanEdit::Fuel(Some(10.0))));
        crew.pass(1.0);
    }),
    ("41-menu-plan-loaded", |crew| {
        load(crew, false);
        crew.key(Key::Menu);
    }),
    ("41-menu-plan-vectors", |crew| {
        load(crew, true);
        plan(crew, PlanCommand::VectorsToFinal);
        crew.key(Key::Menu);
    }),
    ("45-plan-approach-point", |crew| {
        load(crew, false);
        crew.open(Popup::Plan(PlanWindow::Point(1)));
    }),
    ("45-plan-loaded-approach", |crew| {
        load(crew, false);
        crew.open(Popup::Plan(PlanWindow::Approach));
    }),
    ("45-stored-plans-menu", |crew| {
        save(crew);
        crew.open(Popup::Tool(Tool::StoredPlans));
        crew.key(Key::Menu);
    }),
    ("45-stored-plan", |crew| {
        save(crew);
        crew.open(Popup::Tool(Tool::StoredPlans));
        crew.tap(&Act::Open(Popup::Plan(PlanWindow::Options(0))));
    }),
    ("45-stored-plan-edit", |crew| {
        save(crew);
        crew.unit.state.tabs.insert(Tabs::Plan, FUEL);
        crew.open(Popup::Plan(PlanWindow::Stored(0)));
    }),
    ("45-stored-plan-edit-menu", |crew| {
        save(crew);
        crew.open(Popup::Plan(PlanWindow::Stored(0)));
        crew.key(Key::Menu);
    }),
    ("45-import-no-card", |crew| {
        crew.open(Popup::Tool(Tool::StoredPlans));
        crew.open(Popup::Card(CardWindow::Plans));
    }),
    ("45-import-plan", |crew| {
        card(crew);
        crew.open(Popup::Card(CardWindow::Plans));
    }),
    ("45-import-failed", |crew| {
        card(crew);
        plan(
            crew,
            PlanCommand::Card(CardCommand::Import("COAST.FPL".to_owned())),
        );
        plan(crew, PlanCommand::Card(CardCommand::Text(String::new())));
        crew.open(Popup::Card(CardWindow::Plans));
    }),
    ("45-export-plan", |crew| {
        card(crew);
        save(crew);
        plan(crew, PlanCommand::Card(CardCommand::ExportPlan(0)));
        plan(crew, PlanCommand::Card(CardCommand::Written));
        crew.open(Popup::Tool(Tool::StoredPlans));
        crew.open(Popup::Card(CardWindow::Written));
    }),
    ("45-import-waypoints", |crew| {
        let files = ["CAMPS.GPX", "waypoints.gpx"].map(str::to_owned).to_vec();
        plan(crew, PlanCommand::Card(CardCommand::Inserted(files)));
        crew.open(Popup::Tool(Tool::UserPoints));
        crew.open(Popup::Card(CardWindow::Points));
    }),
    ("45-import-waypoints-question", |crew| {
        card(crew);
        crew.open(Popup::Tool(Tool::UserPoints));
        crew.key(Key::Menu);
        crew.tap_on(|act| matches!(act, Act::Instead(Popup::Confirm { question, .. }) if question.starts_with("Import")));
    }),
    ("45-user-waypoints-menu", |crew| {
        crew.open(Popup::Tool(Tool::UserPoints));
        crew.key(Key::Menu);
    }),
    ("45-map-edit", |crew| on_map(crew, None)),
    ("45-map-edit-leg", |crew| on_map(crew, Some([0.0, 0.0]))),
    ("45-map-edit-boxes", |crew| {
        on_map(crew, None);
        (0..5).for_each(|_| crew.tap(&Act::Map(MapAct::Zoom(-1))));
        crew.pass(3.0);
        let map = crew.unit.projection.unwrap();
        let marked: Vec<_> = crew.unit.cache.around.with_symbols().cloned().collect();
        for point in marked {
            crew.finger(&[map.project(point.at.lat_deg, point.at.lon_deg)]);
            if crew.unit.state.draft.as_ref().unwrap().offered.is_some() {
                break;
            }
        }
    }),
    ("45-map-edit-nothing-there", |crew| {
        on_map(crew, Some([0.0, 0.0]));
        on_map(crew, Some([-60.0, 60.0]));
    }),
    ("22-waypoint-private-field", |crew| look(crew, "KHAL", 0)),
    ("22-waypoint-runway-lights", |crew| look(crew, "KABL", 2)),
    ("22-waypoint-frequency-info", |crew| {
        look(crew, "KCOL", 1);
        crew.look();
        crew.tap_on(|act| matches!(act, Act::Open(Popup::Point(_))));
    }),
    ("22-waypoint-station", |crew| look(crew, "ELM", 0)),
    ("22-waypoint-beacon", |crew| look(crew, "FD", 0)),
    ("30-nearest-airports-menu", |crew| {
        crew.key(Key::Nearest);
        crew.key(Key::Menu);
    }),
    ("30-nearest-airspace-window", |crew| {
        crew.unit.state.show(Page::Nearest(Nearest::Airspace));
        crew.look();
        crew.tap_on(|act| matches!(act, Act::Open(Popup::Point(_))));
    }),
    ("30-nearest-airspace-frequencies", |crew| {
        for space in &mut crew.flier.world.airspaces {
            space.agency = Some("TEST CENTER".to_owned());
        }
        crew.pass(1.0);
        crew.unit.state.show(Page::Nearest(Nearest::Airspace));
        crew.look();
        crew.tap_on(|act| matches!(act, Act::Open(Popup::Point(_))));
        crew.tap_on(|act| matches!(act, Act::Open(Popup::Point(PointWindow::Controllers(_)))));
    }),
    ("41-menu-plan-obs", |crew| {
        crew.flier.send(Command::Plan(PlanCommand::Obs(Some(95.0))));
        crew.unit.state.show(Page::Plan);
        crew.key(Key::Menu);
    }),
    ("43-pad-obs-course", |crew| {
        crew.flier.send(Command::Plan(PlanCommand::Obs(Some(95.0))));
        crew.unit.state.show(Page::Plan);
        crew.key(Key::Menu);
        crew.tap(&Act::All(vec![Act::Close, Act::Enter(Entry::Obs)]));
    }),
    ("45-direct-to-blank", |crew| {
        crew.flier.send(Command::Plan(PlanCommand::Clear));
        crew.key(Key::DirectTo);
    }),
    ("45-direct-to-menu", |crew| {
        crew.key(Key::DirectTo);
        crew.key(Key::Menu);
    }),
    ("45-direct-to-coordinates", |crew| {
        crew.key(Key::DirectTo);
        crew.unit.state.open(Popup::Pad(Pad::new(
            Entry::Place(PlaceFor::Direct),
            &crew.flier.suite,
            Worked::Active,
        )));
        crew.look();
        crew.tap(&Act::Key(KeyCap::Type('3')));
    }),
    ("45-direct-to-place", |crew| {
        crew.finger(&[pt(900.0, 250.0)]);
        crew.key(Key::DirectTo);
    }),
    ("45-find-nearest", |crew| {
        crew.pass(12.0);
        crew.open(Popup::Find(PointFor::Direct));
        crew.tap(&Act::Tab(Tabs::Find, 1));
    }),
    ("45-find-by-name", |crew| {
        crew.open(Popup::Find(PointFor::Direct));
        crew.tap(&Act::Tab(Tabs::Find, 4));
    }),
    ("45-user-waypoint", |crew| user_window(crew, false)),
    ("45-user-waypoint-symbols", |crew| user_window(crew, true)),
    ("46-approach-internal", |crew| {
        let internal = PlanCommand::Source(PlanSource::Internal);
        crew.flier.send(Command::Plan(internal));
        crew.open(Popup::Procedure {
            airport: "KTST".to_owned(),
            key: "I09".to_owned(),
        });
    }),
    ("45-duplicates-found", |crew| {
        let mut other =
            sim3x_avionics::demo::point("TSV", sim3x_avionics::navdata::PointKind::Ndb, 20.0, 80.0);
        other.name = "Tanager".to_owned();
        crew.flier.world.more.push(other);
        crew.unit.state.show(Page::Waypoint);
        crew.look();
        crew.tap(&Act::Enter(Entry::Point(PointFor::Look)));
        crew.enter("TSV");
    }),
];
