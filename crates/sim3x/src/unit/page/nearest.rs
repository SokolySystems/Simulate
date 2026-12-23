//! What is nearest.

use sim_glass::{Align, ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::earth::{LatLon, wrap_360};
use sim3x_avionics::navdata::{Airport, Airspace, AirspaceClass, NavPoint};

use super::super::View;
use super::super::act::{Act, ListId, Nearest, PointFor};
use super::super::fields::enroute;
use super::super::forms;
use super::super::popup::find_row;
use super::super::style::{bold, compass, distance, plain};
use super::super::symbols;
use super::{waypoint, weather};

/// An airspace is told of when it is entered within this time, seconds.
const SOON_S: f64 = 600.0;

/// The page.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, nearest: Nearest) {
    let body = area.inset(4.0);
    match nearest {
        Nearest::Airport => airports(ui, view, body),
        Nearest::Weather => weather::nearest(ui, view, body),
        Nearest::Airspace => airspaces(ui, view, body),
        Nearest::User => {
            let mut points = view.suite.fms.user_points.clone();
            if let Some(fix) = view.suite.sensed.gps {
                let far = |p: &NavPoint| fix.at.distance_nm(p.at);
                points.sort_by(|a, b| far(a).total_cmp(&far(b)));
            }
            list(ui, view, body, &points);
        }
        _ => list(ui, view, body, &view.cache.nearest),
    }
}

fn list(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, points: &[NavPoint]) {
    if points.is_empty() {
        forms::nothing(ui, area, "None Within 200 NM");
        return;
    }
    let place = (ListId::Page, area, 54.0);
    forms::list(ui, view.state, place, points.len(), |ui, index, cell| {
        let Some(point) = points.get(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        let Some(khz) = point.khz else {
            find_row(ui, view, cell, point);
            ui.hit(cell, Act::Take(PointFor::Look, Box::new(point.clone())));
            return;
        };
        let (named, tuned) = cell.split_left(cell.w - 104.0);
        find_row(ui, view, named, point);
        ui.hit(named, Act::Take(PointFor::Look, Box::new(point.clone())));
        tune(ui, tuned, &point.ident, khz);
    });
}

/// The button that offers a frequency to a radio. A beacon's is for no radio here.
fn tune(ui: &mut Ui<'_, '_, Act>, cell: Rect, name: &str, khz: u32) {
    let place = Rect::new(cell.x + 4.0, cell.y, cell.w - 4.0, cell.h);
    let beacon = khz < 108_000;
    let text = if beacon {
        format!("{khz}")
    } else {
        format!("{:.3}", f64::from(khz) / 1_000.0)
    };
    let look = ButtonLook::default().sized(13.0).coloured(Theme::CYAN);
    let act = waypoint::radios(name, khz);
    ui.button(place, &text, look.enabled(!beacon), act);
}

/// The frequency a pilot calls an airport on: its tower, else its common frequency.
fn called(airport: &Airport) -> Option<(&str, u32)> {
    let named = |names: &[&str]| {
        airport
            .frequencies
            .iter()
            .find(|f| names.iter().any(|name| f.service.contains(name)))
            .map(|f| (f.service.as_str(), f.khz))
    };
    named(&["TWR", "Tower"]).or_else(|| named(&["CTAF", "UNICOM", "Unicom"]))
}

fn airports(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let airports = &view.cache.airports;
    let (head, body) = area.split_top(22.0);
    let label = plain(10.5, Theme::LABEL);
    let columns = [0.48_f32, 0.62, 0.755];
    for (name, x) in ["BRG", "DIS", "RWY"].into_iter().zip(columns) {
        let at = pt(head.x + head.w * x, head.centre().y);
        ui.canvas.text(at, label.right(), name);
    }
    if airports.is_empty() {
        forms::nothing(ui, body, "None Within 200 NM");
        return;
    }
    let place = (ListId::Page, body, 56.0);
    forms::list(ui, view.state, place, airports.len(), |ui, index, cell| {
        let Some(airport) = airports.get(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        let (named, tuned) = cell.split_left(cell.w * 0.78);
        ui.button_body(named, ButtonLook::default());
        let point = &airport.point;
        let y = named.centre().y;
        symbols::point(ui.canvas, pt(named.x + 18.0, y), 9.0, point);
        let left = named.x + 36.0;
        ui.canvas.text(
            pt(left, y - 10.0),
            bold(14.0, Theme::CYAN).left(),
            &point.ident,
        );
        ui.canvas.text_within(
            pt(left, y + 11.0),
            plain(10.0, Theme::WHITE).left(),
            named.w * 0.44,
            &point.name,
        );
        figures(ui, view, cell, point.at, columns);
        let feet = point
            .longest_runway_ft
            .map_or_else(|| "____".to_owned(), |ft| format!("{ft:.0}"));
        ui.canvas.runs(
            pt(cell.x + cell.w * 0.755, y),
            Align::Right,
            &[
                (bold(12.5, Theme::WHITE), &feet),
                (bold(8.0, Theme::WHITE), "FT"),
            ],
        );
        ui.hit(named, Act::Take(PointFor::Look, Box::new(point.clone())));
        if let Some((service, khz)) = called(airport) {
            let place = Rect::new(tuned.x + 4.0, tuned.y, tuned.w - 4.0, tuned.h);
            let text = format!("{:.3}", f64::from(khz) / 1_000.0);
            let look = ButtonLook::default().sized(11.0);
            let name = format!("{} {service}", point.ident);
            ui.setting(place, service, &text, look, waypoint::radios(&name, khz));
        }
    });
}

/// The bearing and the distance of a place.
fn figures(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, cell: Rect, at: LatLon, columns: [f32; 3]) {
    let Some(fix) = view.suite.sensed.gps else {
        return;
    };
    let [bearing_x, distance_x, _] = columns;
    let y = cell.centre().y;
    let bearing = wrap_360(fix.at.course_deg(at) - view.suite.flight.variation_deg);
    let style = bold(12.5, Theme::WHITE);
    ui.canvas.text(
        pt(cell.x + cell.w * bearing_x, y),
        style.right(),
        &format!("{}°", compass(bearing)),
    );
    let nm = distance(fix.at.distance_nm(at));
    ui.canvas.runs(
        pt(cell.x + cell.w * distance_x, y),
        Align::Right,
        &[(style, &nm), (style.sized(8.0), "NM")],
    );
}

/// How an airspace stands to the aircraft, in words, and the seconds until it is entered.
fn standing(view: &View<'_>, space: &Airspace) -> Option<(String, f64)> {
    let fix = view.suite.sensed.gps?;
    let inside = |at: LatLon| super::features::inside(&space.outline, at);
    let within = (space.floor_ft..=space.ceiling_ft).contains(&fix.altitude_ft);
    if inside(fix.at) {
        let words = if within { "Inside" } else { "Above or Below" };
        return Some((words.to_owned(), 0.0));
    }
    // Along the track in steps of ten seconds.
    let speed = fix.ground_speed_kt / 3_600.0;
    let entered = (1..=60_u8)
        .map(|step| f64::from(step) * SOON_S / 60.0)
        .find(|seconds| inside(fix.at.moved(fix.track_deg, speed * seconds)))?;
    Some((format!("Ahead {}", enroute(entered)), entered))
}

fn airspaces(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let mut near: Vec<(&Airspace, String, f64)> = view
        .cache
        .airspaces
        .iter()
        .filter_map(|space| {
            let (words, seconds) = standing(view, space)?;
            Some((space, words, seconds))
        })
        .collect();
    near.sort_by(|a, b| a.2.total_cmp(&b.2));
    if near.is_empty() {
        forms::nothing(ui, area, "No Immediate Airspace");
        return;
    }
    let place = (ListId::Page, area, 58.0);
    forms::list(ui, view.state, place, near.len(), |ui, index, cell| {
        let Some((space, words, seconds)) = near.get(index) else {
            return;
        };
        let cell = cell.inset(2.0);
        ui.button_body(cell, ButtonLook::default());
        let left = cell.x + 12.0;
        ui.canvas.text_within(
            pt(left, cell.y + 17.0),
            bold(13.0, Theme::WHITE).left(),
            cell.w - 160.0,
            &space.name,
        );
        let class = match space.class {
            AirspaceClass::B => "Class B",
            AirspaceClass::C => "Class C",
            AirspaceClass::D => "Class D",
            AirspaceClass::Restricted => "Restricted",
            AirspaceClass::Prohibited => "Prohibited",
            AirspaceClass::Warning => "Warning",
            AirspaceClass::Alert => "Alert",
            AirspaceClass::Military => "MOA",
            AirspaceClass::Other => "Other",
        };
        let limits = format!(
            "{class}   {:.0} - {:.0} FT",
            space.floor_ft, space.ceiling_ft
        );
        ui.canvas.text(
            pt(left, cell.y + 39.0),
            plain(11.0, Theme::LABEL).left(),
            &limits,
        );
        let colour = if *seconds < 1.0 {
            Theme::YELLOW
        } else {
            Theme::CYAN
        };
        let at = pt(cell.right() - 12.0, cell.centre().y);
        ui.canvas.text(at, bold(12.0, colour).right(), words);
    });
}

/// The nearest airports in a small window. Pressing one opens its page.
pub(crate) fn brief(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect) {
    let airports = &view.cache.airports;
    if airports.is_empty() {
        forms::nothing(ui, area, "None Within 200 NM");
        return;
    }
    let rows = (area.h / 40.0) as usize;
    for (index, airport) in airports.iter().take(rows).enumerate() {
        let cell = Rect::new(area.x, area.y + index as f32 * 40.0, area.w, 38.0);
        let point = &airport.point;
        let y = cell.centre().y;
        ui.canvas.text(
            pt(cell.x + 8.0, y),
            bold(13.0, Theme::CYAN).left(),
            &point.ident,
        );
        figures(ui, view, cell, point.at, [0.52, 0.76, 1.0]);
        let feet = point
            .longest_runway_ft
            .map_or_else(String::new, |ft| format!("{ft:.0}"));
        ui.canvas.text(
            pt(cell.right() - 6.0, y),
            bold(11.0, Theme::WHITE).right(),
            &feet,
        );
        ui.hit(cell, Act::Take(PointFor::Look, Box::new(point.clone())));
    }
}
