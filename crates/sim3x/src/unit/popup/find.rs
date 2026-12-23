//! Finding a waypoint without typing its identifier.

use sim_glass::{ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::earth::wrap_360;
use sim3x_avionics::navdata::NavPoint;

use super::super::View;
use super::super::act::{Act, Entry, ListId, PointFor, Tabs, TextFor};
use super::super::forms::{self, Tile};
use super::super::style::{bold, compass, distance, plain};
use super::super::symbols;

/// Draws the lists.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, what: PointFor) {
    let inside = ui.window(window, "Find Waypoint", Some(Act::Nothing));
    let names = ["Recent", "Nearest", "Flight Plan", "User", "Search"];
    let body = forms::tabs(ui, view.state, inside, Tabs::Find, &names);
    let fms = &view.suite.fms;
    let points: Vec<NavPoint> = match view.state.tab(Tabs::Find) {
        0 => fms.recent.clone(),
        1 => view
            .cache
            .airports
            .iter()
            .map(|airport| airport.point.clone())
            .collect(),
        2 => fms.plan.points.iter().map(|p| p.point.clone()).collect(),
        3 => fms.user_points.clone(),
        _ => {
            let enter = |text| Act::Enter(Entry::Text(text));
            let tiles = vec![
                Tile::new("Search by Facility Name", enter(TextFor::SearchName)),
                Tile::new("Search by City", enter(TextFor::SearchCity)),
            ];
            forms::grid(ui, body, 1, 60.0, tiles);
            return;
        }
    };
    if points.is_empty() {
        forms::nothing(ui, body, "No Waypoints");
        return;
    }
    let place = (ListId::Popup, body, 52.0);
    forms::list(ui, view.state, place, points.len(), |ui, index, cell| {
        if let Some(point) = points.get(index) {
            row(ui, view, cell.inset(2.0), point);
            ui.hit(cell.inset(2.0), Act::Take(what, Box::new(point.clone())));
        }
    });
}

/// A waypoint's symbol, identifier, name, bearing and distance.
pub(crate) fn row(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, cell: Rect, point: &NavPoint) {
    ui.button_body(cell, ButtonLook::default());
    let y = cell.centre().y;
    symbols::point(ui.canvas, pt(cell.x + 20.0, y), 10.0, point);
    ui.canvas.text(
        pt(cell.x + 42.0, y - 9.0),
        bold(14.0, Theme::CYAN).left(),
        &point.ident,
    );
    ui.canvas.text_within(
        pt(cell.x + 42.0, y + 11.0),
        plain(10.5, Theme::WHITE).left(),
        cell.w - 180.0,
        &point.name,
    );
    let Some(fix) = view.suite.sensed.gps else {
        return;
    };
    let bearing = fix.at.course_deg(point.at) - view.suite.flight.variation_deg;
    let right = |x: f32| pt(cell.right() - x, y);
    let style = bold(13.0, Theme::WHITE).right();
    let text = format!("{}°", compass(wrap_360(bearing)));
    ui.canvas.text(right(74.0), style, &text);
    let nm = distance(fix.at.distance_nm(point.at));
    ui.canvas.runs(
        right(10.0),
        sim_glass::Align::Right,
        &[(style, &nm), (style.sized(8.0), "NM")],
    );
}
