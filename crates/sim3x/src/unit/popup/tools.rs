//! The logs, the stored waypoints and weight and balance; and the menu of the tools.

mod balance;
mod flight_log;
mod messages;
mod proximity;
mod track_log;

use sim_glass::{Rect, Ui};

use super::super::View;
use super::super::act::{Act, Tabs, Tool};
use super::super::forms::{self, Row};
use super::{card, cleaning, crew_alerts, databases, fuel_flow, menus, stored, user_points};

pub(crate) use flight_log::{draw_flight_map, flight_look};
pub(super) use messages::messages;

/// Draws a tool.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, tool: Tool) {
    let (title, tiles) = match tool {
        Tool::StoredPlans => ("Flight Plan List", Vec::new()),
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
    };
    let inside = ui.window(window, title, Some(Act::Nothing));
    let body = super::footer(ui, inside, tiles);
    match tool {
        Tool::StoredPlans => stored::list(ui, view, body),
        Tool::UserPoints => points(ui, view, body),
        Tool::TrackLog => track_log::list(ui, view, body),
        Tool::FlightLog => flight_log::list(ui, view, body),
        // It is drawn in the place of the page: see `draw_flight_map`.
        Tool::FlightMap(..) => {}
        Tool::WeightBalance => balance::draw(ui, view, body),
        Tool::Databases => databases::draw(ui, view, body),
        Tool::SaveTrack(part) => track_log::save(ui, view, body, part),
        Tool::SavedTrack(index) => track_log::saved(ui, view, body, index),
        Tool::More => menus::tools(ui, body),
        Tool::CrewAlerts => crew_alerts::draw(ui, view, body),
        Tool::FlowCalibration => fuel_flow::draw(ui, view, body),
        Tool::Cleaning { .. } => {}
    }
}

/// The rows of a tool's menu.
pub(super) fn menu(view: &View<'_>, tool: Tool) -> Vec<Row> {
    match tool {
        Tool::StoredPlans => super::stored::list_menu(view),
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
        user_points::list(ui, view, body);
    } else {
        proximity::list(ui, view, body);
    }
}

/// The menu of the stored waypoints.
fn user_menu(view: &View<'_>) -> Vec<Row> {
    let mark = |fix: sim3x_avionics::sensed::GpsFix| {
        let mark = Act::All(vec![Act::Close, user_points::mark_here(view, fix.at)]);
        Row::Button("Mark Present Position".to_owned(), mark)
    };
    let mark = view.suite.sensed.gps.map(mark).into_iter();
    mark.chain(card::points_menu(view)).collect()
}
