//! Stored plans and waypoints, logs, and weight and balance; and the menu of the tools.

mod balance;
mod flight_log;
mod messages;
mod proximity;
mod track_log;

use sim_glass::{ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::command::Command;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavPoint, PointKind};
use sim3x_avionics::suite::fms::PlanCommand;

use super::super::View;
use super::super::act::{Act, Entry, ListId, PointFor, Popup, Tabs, TextFor, Tool};
use super::super::forms::{self, Row, Tile};
use super::super::position;
use super::super::style::{bold, distance, plain};
use super::{cleaning, crew_alerts, databases, find, fuel_flow, menus};

pub(crate) use flight_log::{draw_flight_map, flight_look};
pub(super) use messages::messages;

/// Draws a tool.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, tool: Tool) {
    let (title, tiles) = match tool {
        Tool::StoredPlans => ("Flight Plan List", stored_buttons(view)),
        Tool::UserPoints => ("User Waypoints", Vec::new()),
        Tool::TrackLog => ("Track Log", Vec::new()),
        Tool::FlightLog | Tool::FlightMap(..) => ("Flight Log", Vec::new()),
        Tool::WeightBalance => ("Weight & Balance", Vec::new()),
        Tool::Databases => ("Databases", Vec::new()),
        Tool::More => ("Tools", Vec::new()),
        Tool::CrewAlerts => ("CAS Messages", Vec::new()),
        Tool::FlowCalibration => ("Fuel Flow Calibration", Vec::new()),
        Tool::Cleaning { right } => return cleaning::draw(ui, right),
        Tool::SaveTrack(_) => ("Save Active Track", Vec::new()),
        Tool::SavedTrack(_) => ("Saved Track", Vec::new()),
        Tool::Marked => ("User Waypoint", vec![Tile::new("Back", Act::Close)]),
    };
    let inside = ui.window(window, title, Some(Act::Nothing));
    let body = super::footer(ui, inside, tiles);
    match tool {
        Tool::StoredPlans => stored(ui, view, body),
        Tool::UserPoints => points(ui, view, body),
        Tool::TrackLog => track_log::list(ui, view, body),
        Tool::FlightLog => flight_log::list(ui, view, body),
        // It is drawn in the place of the page: see `draw_flight_map`.
        Tool::FlightMap(..) => {}
        Tool::WeightBalance => balance::draw(ui, view, body),
        Tool::Databases => databases::draw(ui, view, body),
        Tool::SaveTrack(part) => track_log::save(ui, view, body, part),
        Tool::SavedTrack(index) => track_log::saved(ui, view, body, index),
        Tool::Marked => marked(ui, view, body),
        Tool::More => menus::tools(ui, body),
        Tool::CrewAlerts => crew_alerts::draw(ui, view, body),
        Tool::FlowCalibration => fuel_flow::draw(ui, view, body),
        Tool::Cleaning { .. } => {}
    }
}

/// The rows of a tool's menu.
pub(super) fn menu(view: &View<'_>, tool: Tool) -> Vec<Row> {
    match tool {
        Tool::TrackLog => track_log::menu(view),
        Tool::SavedTrack(index) => track_log::saved_menu(view, index),
        Tool::FlightLog => flight_log::menu(view),
        Tool::FlightMap(index, _) => flight_log::map_menu(view, index),
        Tool::WeightBalance => balance::menu(view),
        Tool::UserPoints if view.state.tab(Tabs::UserPoints) == 0 => user_menu(view),
        Tool::UserPoints => proximity::menu(view),
        _ => Vec::new(),
    }
}

/// The stored waypoints, and those with a circle around them.
fn points(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let names = ["Waypoints", "Proximity"];
    let body = forms::tabs(ui, view.state, area, Tabs::UserPoints, &names);
    if view.state.tab(Tabs::UserPoints) == 0 {
        user_points(ui, view, body);
    } else {
        proximity::list(ui, view, body);
    }
}

/// The waypoint stored last, whose name can be changed.
fn marked(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let Some(point) = view.suite.fms.user_points.last() else {
        forms::nothing(ui, area, "No User Waypoints");
        return;
    };
    let name = TextFor::UserName(point.ident.clone().into_boxed_str());
    let elevation = point.elevation_ft.map(|ft| format!("{ft:.0} FT"));
    let rows = [
        Row::typed("Name", point.ident.clone(), Entry::Text(name)),
        Row::Fact(
            "Location".to_owned(),
            position::written(point.at, view.suite.settings.position).join(" "),
        ),
        Row::Fact(
            "Altitude".to_owned(),
            elevation.unwrap_or_else(|| "____ FT".to_owned()),
        ),
    ];
    forms::form(ui, view.state, ListId::Popup, area, &rows);
}

fn stored_buttons(view: &View<'_>) -> Vec<Tile> {
    let save = Act::Send(Command::Plan(PlanCommand::Store(None)));
    let has = !view.suite.fms.plan.points.is_empty();
    vec![Tile::new("Save Copy of Active Plan", save).enabled(has)]
}

fn stored(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let plans = &view.suite.fms.stored;
    if plans.is_empty() {
        forms::nothing(ui, area, "No Flight Plans");
        return;
    }
    let place = (ListId::Popup, area, 56.0);
    forms::list(ui, view.state, place, plans.len(), |ui, index, cell| {
        let Some(plan) = plans.get(index) else { return };
        let cell = cell.inset(2.0);
        ui.button_body(cell, ButtonLook::default());
        let left = cell.x + 12.0;
        let title = bold(13.5, Theme::CYAN).left();
        ui.canvas
            .text_within(pt(left, cell.y + 17.0), title, cell.w - 24.0, &plan.title());
        let line = format!(
            "{} waypoints   {} NM",
            plan.points.len(),
            distance(plan.length_nm())
        );
        ui.canvas.text(
            pt(left, cell.y + 38.0),
            plain(11.0, Theme::WHITE).left(),
            &line,
        );
        let send = |command| Act::Send(Command::Plan(command));
        let sure = |question: &str, command| {
            Act::Open(Popup::Confirm {
                question: question.to_owned(),
                act: Box::new(send(command)),
            })
        };
        let options = vec![
            (
                "Activate".to_owned(),
                sure("Activate this flight plan?", PlanCommand::Recall(index)),
            ),
            (
                "Rename".to_owned(),
                Act::Enter(Entry::Text(TextFor::PlanName(index))),
            ),
            (
                "Delete".to_owned(),
                sure("Delete this flight plan?", PlanCommand::DeleteStored(index)),
            ),
        ];
        ui.hit(cell, super::options::chooser(&plan.title(), options));
    });
}

fn user_menu(view: &View<'_>) -> Vec<Row> {
    let fix = view.suite.sensed.gps;
    let mark = |fix: sim3x_avionics::sensed::GpsFix| {
        let mark = Act::All(vec![mark_here(view, fix.at), Act::Close]);
        Row::Button("Mark Present Position".to_owned(), mark)
    };
    fix.map(mark).into_iter().collect()
}

/// Stores a waypoint at a place under the next free name.
pub(crate) fn mark_here(view: &View<'_>, at: LatLon) -> Act {
    let point = new_user_point(view, at);
    Act::Send(Command::Plan(PlanCommand::StoreUser(Box::new(point))))
}

/// A waypoint at a place under the next free name.
pub(crate) fn new_user_point(view: &View<'_>, at: LatLon) -> NavPoint {
    let taken = &view.suite.fms.user_points;
    let free = (1..1_000_u16)
        .map(|number| format!("USR{number:03}"))
        .find(|name| !taken.iter().any(|point| point.ident == *name));
    NavPoint {
        ident: free.unwrap_or_else(|| "USR".to_owned()),
        name: "User waypoint".to_owned(),
        region: String::new(),
        kind: PointKind::User,
        at,
        elevation_ft: view.db.terrain_ft(at),
        khz: None,
        longest_runway_ft: None,
        towered: false,
    }
}

fn user_points(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let points = &view.suite.fms.user_points;
    if points.is_empty() {
        forms::nothing(ui, area, "No User Waypoints");
        return;
    }
    let place = (ListId::Popup, area, 52.0);
    forms::list(ui, view.state, place, points.len(), |ui, index, cell| {
        let Some(point) = points.get(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        find::row(ui, view, cell, point);
        let ident = point.ident.clone();
        let look = |what| Act::Take(what, Box::new(point.clone()));
        let rename = TextFor::UserName(ident.clone().into_boxed_str());
        let delete = Command::Plan(PlanCommand::DeleteUser(ident.clone()));
        let options = vec![
            ("Direct-To".to_owned(), look(PointFor::Direct)),
            ("Show".to_owned(), look(PointFor::Look)),
            ("Rename".to_owned(), Act::Enter(Entry::Text(rename))),
            ("Delete".to_owned(), Act::SendClose(delete)),
        ];
        ui.hit(cell, super::options::chooser(&ident, options));
    });
}
