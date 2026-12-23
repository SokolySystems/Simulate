//! What is drawn over the ground of a map.

mod airports;
mod airspace;
mod aloft;
mod cells;
mod points;
mod relief;
mod reports;
mod rings;
mod sky;

use sim_glass::{Canvas, MapProjection, Point, Rect, Rgba8, Theme, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::AirwayLevel;

use super::super::View;
use super::super::detail::Shows;
use super::super::style::{bold, narrow};
use super::super::symbols::{self, Ground};

pub(crate) use airports::{diagram, diagrams, extensions, miles};
pub(crate) use airspace::{airspace_altitudes, airspaces, draw_airspaces, in_scenes};
pub(crate) use aloft::{barb, temperatures, winds};
pub(crate) use cells::Shading;
pub(crate) use points::{plan, points};
pub(crate) use relief::{Bands, relief};
pub(crate) use reports::{
    bolt, conditions, flag, flight_conditions, metars, pilot_report, pilot_reports, strikes,
};
pub(crate) use rings::rings;
pub(crate) use sky::{
    LARGE_DROPS, NOT_COVERED, advisories, advisory_colour, chosen_advisory, cloud_colour,
    ice_colour, radar, rain_colour, top_ft, turbulence_colour, weather_cells,
};

/// Outline points nearer than this to the last are left out, pixels.
const CLOSE_PX: f32 = 2.5;

/// Chain of places on the screen, without those too close together to tell apart.
fn traced(map: &MapProjection, outline: &[LatLon]) -> Vec<Point> {
    let mut points: Vec<Point> = Vec::new();
    for at in outline {
        let next = map.project(at.lat_deg, at.lon_deg);
        let apart = points
            .last()
            .is_none_or(|last| (last.x - next.x).hypot(last.y - next.y) > CLOSE_PX);
        if apart {
            points.push(next);
        }
    }
    points
}

/// Whether any of `points` may show in `rect`.
fn may_show(points: &[Point], rect: Rect) -> bool {
    let span = |get: fn(&Point) -> f32| {
        points
            .iter()
            .map(get)
            .fold([f32::INFINITY, f32::NEG_INFINITY], |[low, high], v| {
                [low.min(v), high.max(v)]
            })
    };
    let ([x0, x1], [y0, y1]) = (span(|p| p.x), span(|p| p.y));
    x1 >= rect.x && x0 <= rect.right() && y1 >= rect.y && y0 <= rect.bottom()
}

/// The airways, the low ones grey and over them the high ones green, with their names
/// where there is room.
pub(crate) fn airways(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection) {
    const GREY: Rgba8 = Rgba8::rgb(176, 182, 188);
    const DARK_GREY: Rgba8 = Rgba8::rgb(74, 80, 86);
    const GREEN: Rgba8 = Rgba8::rgb(62, 176, 74);
    let shows = Shows::on(view, map);
    let mut names: Vec<(Point, &str)> = Vec::new();
    for leg in &view.cache.around.airways {
        let ends = leg.ends.each_ref();
        let [a, b] = ends.map(|end| map.project(end.at.lat_deg, end.at.lon_deg));
        if !may_show(&[a, b], map.rect) {
            continue;
        }
        let colour = match (leg.level, shows.ground()) {
            (AirwayLevel::High, _) => GREEN,
            (AirwayLevel::Low, Ground::Coloured) => GREY,
            (AirwayLevel::Low, Ground::White) => DARK_GREY,
        };
        c.line(a, b, 1.6, colour);
        let middle = pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        let long = (a.x - b.x).hypot(a.y - b.y) > 60.0;
        if shows.airway_names() && long && map.rect.contains(middle) {
            names.push((middle, &leg.route));
        }
    }
    for (at, route) in names {
        let style = narrow(9.5, Theme::WHITE);
        let wide = c.width(style, route) + 6.0;
        c.fill(Rect::centred(at, wide, 13.0), Theme::BLACK);
        c.text(at, style, route);
    }
}

/// The aircraft and the vector along its track.
pub(crate) fn ownship(c: &mut Canvas<'_>, suite: &Suite, map: &MapProjection) {
    let Some(fix) = suite.sensed.gps else { return };
    let at = map.project(fix.at.lat_deg, fix.at.lon_deg);
    if !map.rect.contains(at) {
        return;
    }
    let vector = suite.settings.map.track_vector_s;
    if let Some(seconds) = vector.filter(|_| fix.ground_speed_kt > 30.0) {
        let ahead = fix.ground_speed_kt * f64::from(seconds) / 3_600.0;
        let end = fix.at.moved(fix.track_deg, ahead);
        let end = map.project(end.lat_deg, end.lon_deg);
        c.edged_line(at, end, 2.0, Theme::CYAN);
    }
    let heading = suite.sensed.attitude.and_then(|a| a.heading_deg);
    let nose = heading.map_or(fix.track_deg, |deg| deg + suite.flight.variation_deg);
    symbols::ownship(c, at, map.screen_angle(nose), 21.0);
}

/// The flown track.
pub(crate) fn track_log(c: &mut Canvas<'_>, suite: &Suite, map: &MapProjection) {
    const POINTS: usize = 700;
    let track = &suite.timers.track;
    let every = track.len().div_ceil(POINTS).max(1);
    let points: Vec<LatLon> = track.iter().step_by(every).copied().collect();
    let points = traced(map, &points);
    c.path(&points, 2.0, Rgba8::rgb(120, 214, 232));
}

/// The words over a map that has no position to look from.
pub(crate) fn no_position(c: &mut Canvas<'_>, area: Rect) {
    c.fill(area, Theme::BLACK);
    c.text(area.centre(), bold(17.0, Theme::YELLOW), "NO GPS POSITION");
}
