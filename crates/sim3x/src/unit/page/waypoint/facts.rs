//! The box over the map with what is known of the waypoint.

use sim_glass::{Rect, Theme, Ui, pt};

use sim3x_avionics::earth::wrap_360;
use sim3x_avionics::navdata::{Airport, NavPoint, PointKind, Site, Usage};

use super::super::super::View;
use super::super::super::act::Act;
use super::super::super::fields;
use super::super::super::forms;
use super::super::super::style::compass;
use super::morse;

/// What is written where the database has nothing.
const NOTHING: &str = "____";

/// What a waypoint is, with who may land there when that is known.
pub(super) fn kind(point: &NavPoint, airport: Option<&Airport>) -> String {
    let what = match point.kind {
        PointKind::Airport => return landing_place(airport),
        PointKind::Vor => "VOR",
        PointKind::Ndb => "NDB",
        PointKind::Fix => "Intersection",
        PointKind::VisualPoint => "Visual Point",
        PointKind::User => "User Waypoint",
        PointKind::Runway => "Runway",
        PointKind::City => "City",
        PointKind::Centre => "ARTCC",
        PointKind::FlightService => "Flight Service",
    };
    what.to_owned()
}

fn landing_place(airport: Option<&Airport>) -> String {
    let (usage, site) = airport.map_or_else(Default::default, |a| (a.usage, a.site));
    let site = match site {
        Site::Land => "Airport",
        Site::Heliport => "Heliport",
        Site::Water => "Seaplane Base",
    };
    match usage {
        Usage::Public => format!("Public {site}"),
        Usage::Private => format!("Private {site}"),
        Usage::Military => format!("Military {site}"),
        Usage::Unknown => site.to_owned(),
    }
}

/// The city and the region, as far as they are known.
pub(super) fn whereabouts(point: &NavPoint, airport: Option<&Airport>) -> String {
    let city = airport.map_or("", |airport| airport.city.as_str());
    let words = [city, point.region.as_str()];
    let known: Vec<&str> = words.into_iter().filter(|word| !word.is_empty()).collect();
    known.join(" ")
}

/// The box's two lines, each with a left and a right end.
fn lines(view: &View<'_>, point: &NavPoint, airport: Option<&Airport>) -> [[String; 2]; 2] {
    let height = point
        .elevation_ft
        .map_or_else(|| format!("{NOTHING}FT MSL"), |ft| format!("{ft:.0}FT MSL"));
    let tuned = || {
        point.khz.map_or_else(
            || NOTHING.to_owned(),
            |khz| {
                let (value, unit) = fields::frequency(khz);
                format!("{value} {unit}")
            },
        )
    };
    let nothing = String::new;
    match point.kind {
        PointKind::Airport => {
            let fuel = match airport.and_then(|airport| airport.fuel) {
                Some(true) => "Fuel Available".to_owned(),
                Some(false) => "No Fuel".to_owned(),
                None => format!("Fuel {NOTHING}"),
            };
            [[height, nothing()], [fuel, format!("UTC {NOTHING}")]]
        }
        PointKind::Vor => [
            [tuned(), nothing()],
            [
                format!("Class {NOTHING}"),
                format!("Radial {}", radial(view, point)),
            ],
        ],
        PointKind::Ndb => [[tuned(), nothing()], [format!("Type {NOTHING}"), nothing()]],
        PointKind::Centre | PointKind::FlightService => {
            [[tuned(), nothing()], [nothing(), nothing()]]
        }
        PointKind::User => [[height, nothing()], [nothing(), nothing()]],
        _ => [[nothing(), nothing()], [nothing(), nothing()]],
    }
}

/// The radial of the station the aircraft is on, by the magnetic north of the station.
fn radial(view: &View<'_>, station: &NavPoint) -> String {
    let Some(fix) = view.suite.sensed.gps else {
        return format!("{NOTHING}°");
    };
    let from = station.at.course_deg(fix.at) - view.db.variation_deg(station.at);
    format!("{}°M", compass(wrap_360(from)))
}

/// Draws the box.
pub(super) fn draw(
    ui: &mut Ui<'_, '_, Act>,
    view: &View<'_>,
    area: Rect,
    (point, airport): (&NavPoint, Option<&Airport>),
) {
    ui.canvas.fill(area, Theme::PANEL);
    let (upper, lower) = area.inset(4.0).split_top(19.0);
    for (cell, [left, right]) in [upper, lower].into_iter().zip(lines(view, point, airport)) {
        forms::facing(ui, cell, &left, &right);
    }
    if matches!(point.kind, PointKind::Vor | PointKind::Ndb) {
        let right = pt(upper.right(), upper.centre().y);
        morse::draw(ui.canvas, right, &point.ident);
    }
}
