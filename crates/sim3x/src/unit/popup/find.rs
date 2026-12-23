//! Finding a waypoint without typing its identifier.

use sim_glass::{ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::navdata::NavPoint;

use super::super::View;
use super::super::act::{Act, Entry, Found, ListId, PointFor, Tabs, TextFor};
use super::super::fields::magnetic;
use super::super::forms::{self, Tile};
use super::super::style::{bold, distance, plain};
use super::super::symbols::{self, Ground};

/// Draws the lists.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, what: PointFor) {
    let inside = ui.window(window, "Find Waypoint", Some(Act::Nothing));
    let names = [
        "Recent",
        "Nearest\nAirports",
        "Flight\nPlan",
        "User",
        "Search\nName",
        "Search\nCity",
    ];
    let body = forms::tabs(ui, view.state, inside, Tabs::Find, &names);
    let fms = &view.suite.fms;
    let search = |ui: &mut Ui<'_, '_, Act>, name: &str, text| {
        let tile = Tile::new(name, Act::Enter(Entry::Text(text)));
        forms::grid(ui, body, 1, 60.0, vec![tile]);
    };
    let points: Vec<NavPoint> = match view.state.tab(Tabs::Find) {
        0 => fms.recent.clone(),
        1 => {
            nearest(ui, view, body, what);
            return;
        }
        2 => fms.plan.points.iter().map(|p| p.point.clone()).collect(),
        3 => fms.user_points.clone(),
        4 => {
            search(ui, "Search by Facility Name", TextFor::SearchName(what));
            return;
        }
        _ => {
            search(ui, "Search by City", TextFor::SearchCity(what));
            return;
        }
    };
    choices(ui, view, body, (what, points));
}

/// The nearest airports, beneath the best one in a glide where there is one.
fn nearest(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, what: PointFor) {
    let mut area = area;
    if let Some(best) = &view.suite.glide.best {
        let (top, rest) = area.split_top(98.0);
        let name = |y: f32| pt(top.x + 8.0, y);
        let label = bold(12.0, Theme::LABEL).left();
        ui.canvas
            .text(name(top.y + 10.0), label, "Best Glide Airport");
        let cell = Rect::new(top.x + 2.0, top.y + 22.0, top.w - 4.0, 48.0);
        row(ui, view, cell, best);
        ui.hit(cell, Act::Take(what, Box::new(best.clone())));
        ui.canvas
            .text(name(top.y + 85.0), label, "Nearest Airports");
        area = rest;
    }
    let airports = view.cache.airports.iter();
    let points = airports.map(|airport| airport.point.clone()).collect();
    choices(ui, view, area, (what, points));
}

/// Draws the waypoints that what was typed may mean.
pub(super) fn found(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, window: Rect, found: &Found) {
    let inside = ui.window(window, found.title, Some(Act::Nothing));
    choices(ui, view, inside, (found.what, found.points.clone()));
}

/// Waypoints, the touched one of which is taken for what it was looked up for.
fn choices(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    area: Rect,
    (what, mut points): (PointFor, Vec<NavPoint>),
) {
    points.retain(|point| what.takes(point));
    if points.is_empty() {
        forms::nothing(ui, area, "No Waypoints");
        return;
    }
    let place = (ListId::Popup, area, 52.0);
    forms::list(ui, view.state, place, points.len(), |ui, index, cell| {
        if let Some(point) = points.get(index) {
            row(ui, view, cell.inset(2.0), point);
            ui.hit(cell.inset(2.0), Act::Take(what, Box::new(point.clone())));
        }
    });
}

/// A waypoint's name and the region that tells it from others of the same name.
pub(crate) fn named(point: &NavPoint) -> String {
    let words = [point.name.as_str(), point.region.as_str()];
    let words: Vec<&str> = words.into_iter().filter(|word| !word.is_empty()).collect();
    words.join("  ")
}

/// A waypoint's symbol, identifier, name, bearing and distance.
pub(crate) fn row(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, cell: Rect, point: &NavPoint) {
    ui.button_body(cell, ButtonLook::default());
    let y = cell.centre().y;
    let place = (pt(cell.x + 20.0, y), 10.0);
    symbols::known(ui.canvas, view.db, place, point, Ground::Coloured);
    ui.canvas.text(
        pt(cell.x + 42.0, y - 9.0),
        bold(14.0, Theme::CYAN).left(),
        &point.ident,
    );
    ui.canvas.text_within(
        pt(cell.x + 42.0, y + 11.0),
        plain(10.5, Theme::WHITE).left(),
        cell.w - 186.0,
        &named(point),
    );
    let Some(fix) = view.suite.sensed.gps else {
        return;
    };
    let right = |x: f32| pt(cell.right() - x, y);
    let style = bold(13.0, Theme::WHITE).right();
    let text = magnetic(view.suite, fix.at.course_deg(point.at));
    ui.canvas.text(right(74.0), style, &text);
    let nm = distance(fix.at.distance_nm(point.at));
    ui.canvas.runs(
        right(10.0),
        sim_glass::Align::Right,
        &[(style, &nm), (style.sized(8.0), "NM")],
    );
}
