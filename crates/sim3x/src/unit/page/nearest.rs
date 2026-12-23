//! What is nearest.

pub(crate) mod airspaces;

use sim_glass::{Align, ButtonLook, Rect, Theme, Ui, pt};

use sim3x_avionics::command::{Command, Setting};
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{Airport, NavPoint, WantedSurface};
use sim3x_avionics::suite::settings::NearestSetup;

use super::super::View;
use super::super::act::{Act, Entry, ListId, Nearest, NumberFor, PointFor};
use super::super::cache::NEAREST_NM;
use super::super::fields::{self, magnetic};
use super::super::forms::{self, Row};
use super::super::popup::find_row;
use super::super::style::{bold, distance, plain};
use super::super::symbols::{self, Ground};
use super::{waypoint, weather};

/// The page.
pub(super) fn draw(ui: &mut Ui<'_, '_, Act>, view: &View<'_>, area: Rect, nearest: Nearest) {
    let body = area.inset(4.0);
    match nearest {
        Nearest::Airport => airports(ui, view, body),
        Nearest::Weather => weather::nearest(ui, view, body),
        Nearest::Airspace => airspaces::draw(ui, view, body),
        Nearest::User => {
            let mut points = view.suite.fms.user_points.clone();
            if let Some(fix) = view.suite.sensed.gps {
                let far = |p: &NavPoint| fix.at.distance_nm(p.at);
                points.retain(|point| far(point) <= NEAREST_NM);
                points.sort_by(|a, b| far(a).total_cmp(&far(b)));
            }
            list(ui, view, body, &points);
        }
        _ => list(ui, view, body, &view.cache.nearest),
    }
}

/// The page's menu: which airports are offered.
pub(super) fn menu(view: &View<'_>, nearest: Nearest) -> Vec<Row> {
    if nearest != Nearest::Airport {
        return Vec::new();
    }
    let now = view.suite.settings.nearest;
    let set = |change: fn(&mut NearestSetup)| {
        let mut setup = now;
        change(&mut setup);
        Act::Send(Command::Set(Setting::Nearest(setup)))
    };
    let surfaces = [
        ("Any", WantedSurface::Any),
        ("Hard only", WantedSurface::HardOnly),
        ("Hard/Soft", WantedSurface::HardOrSoft),
        ("Water only", WantedSurface::WaterOnly),
    ];
    let chosen = surfaces.map(|(_, surface)| surface);
    let chosen = chosen.iter().position(|s| *s == now.criteria.surface);
    let options = surfaces.map(|(name, surface)| {
        let mut setup = now;
        setup.criteria.surface = surface;
        let act = Act::SendClose(Command::Set(Setting::Nearest(setup)));
        (name.to_owned(), act)
    });
    let length = format!("{:.0} FT", now.criteria.runway_ft);
    vec![
        Row::choice("Runway Surface", chosen.unwrap_or(0), options.to_vec()),
        Row::typed(
            "Min Runway Length",
            length,
            Entry::Number(NumberFor::RunwayLength),
        ),
        Row::switch(
            "Private Airports",
            now.criteria.private,
            set(|setup| setup.criteria.private = !setup.criteria.private),
        ),
        Row::switch(
            "Heliports",
            now.criteria.heliports,
            set(|setup| setup.criteria.heliports = !setup.criteria.heliports),
        ),
        Row::Lamp(
            "Facility Names".to_owned(),
            !now.city_names,
            set(|setup| setup.city_names = false),
        ),
        Row::Lamp(
            "City Names".to_owned(),
            now.city_names,
            set(|setup| setup.city_names = true),
        ),
    ]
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
    let (text, _) = fields::frequency(khz);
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
    named(&["Tower"]).or_else(|| named(&["CTAF", "Unicom", "Multicom"]))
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
        let place = (pt(named.x + 18.0, y), 9.0);
        symbols::known(ui.canvas, view.db, place, point, Ground::Coloured);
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
            if view.suite.settings.nearest.city_names {
                &airport.city
            } else {
                &point.name
            },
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
pub(crate) fn figures(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    cell: Rect,
    at: LatLon,
    columns: [f32; 3],
) {
    let Some(fix) = view.suite.sensed.gps else {
        return;
    };
    let [bearing_x, distance_x, _] = columns;
    let y = cell.centre().y;
    let style = bold(12.5, Theme::WHITE);
    ui.canvas.text(
        pt(cell.x + cell.w * bearing_x, y),
        style.right(),
        &magnetic(view.suite, fix.at.course_deg(at)),
    );
    let nm = distance(fix.at.distance_nm(at));
    ui.canvas.runs(
        pt(cell.x + cell.w * distance_x, y),
        Align::Right,
        &[(style, &nm), (style.sized(8.0), "NM")],
    );
}
