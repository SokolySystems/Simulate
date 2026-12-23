//! What is drawn over the ground of a map.

mod airports;
mod airspace;
mod cells;
mod relief;
mod rings;
mod sky;

use sim_glass::{Canvas, MapProjection, Point, Rect, Rgba8, Theme, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavPoint, PointKind};
use sim3x_avionics::suite::fms::PlanPoint;

use super::super::View;
use super::super::cache::Around;
use super::super::style::{bold, narrow};
use super::super::symbols;

pub(crate) use airports::{diagram, diagrams, extensions, miles};
pub(crate) use airspace::{airspaces, draw_airspaces, in_scenes};
pub(crate) use cells::Shading;
pub(crate) use relief::{Bands, relief};
pub(crate) use rings::rings;
pub(crate) use sky::{advisories, conditions, metars, precipitation, rain_colour};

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

/// The airways, with their names where there is room.
pub(crate) fn airways(c: &mut Canvas<'_>, map: &MapProjection, around: &Around, named: bool) {
    const GREY: Rgba8 = Rgba8::rgb(176, 182, 188);
    for leg in &around.airways {
        let [a, b] = leg.ends.map(|at| map.project(at.lat_deg, at.lon_deg));
        if !may_show(&[a, b], map.rect) {
            continue;
        }
        c.line(a, b, 1.4, GREY);
        let middle = pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        if named && map.rect.contains(middle) && (a.x - b.x).hypot(a.y - b.y) > 60.0 {
            let style = narrow(9.0, Theme::WHITE);
            let wide = c.width(style, &leg.route) + 6.0;
            c.fill(Rect::centred(middle, wide, 13.0), Theme::BLACK);
            c.text(middle, style, &leg.route);
        }
    }
}

/// A name on a shaded plate, so it reads over the ground.
pub(crate) fn label(c: &mut Canvas<'_>, at: Point, size: f32, colour: Rgba8, text: &str) {
    let style = narrow(size, colour);
    let wide = c.width(style, text) + 5.0;
    c.fill(Rect::centred(at, wide, size + 4.0), Theme::SHADE);
    c.text(at, style, text);
}

/// The airports, navaids, fixes and stored waypoints.
pub(crate) fn points(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection, range_nm: f64) {
    let shown = map.rect.inset(4.0);
    let layers = &view.suite.settings.map.layers;
    let users = view.suite.fms.user_points.iter();
    let users = users.filter(|_| layers.user_points && range_nm <= 80.0);
    // The plan letters its own points over these, and keeps the room around them.
    let planned = || drawn_with_the_plan(view.suite).map(|(_, planned)| planned.point.at);
    let mut taken: Vec<Point> = planned()
        .map(|at| map.project(at.lat_deg, at.lon_deg))
        .collect();
    for point in view.cache.around.points.iter().chain(users) {
        let at = map.project(point.at.lat_deg, point.at.lon_deg);
        let crowded = taken
            .iter()
            .any(|other| (other.x - at.x).abs() < 34.0 && (other.y - at.y).abs() < 20.0);
        if !shown.contains(at) || crowded || drawn_whole(view, point) {
            continue;
        }
        taken.push(at);
        let half = if point.kind == PointKind::Fix {
            6.0
        } else {
            8.5
        };
        symbols::point(c, at, half, point);
        label(
            c,
            pt(at.x, at.y - half - 9.0),
            9.5,
            Theme::WHITE,
            &point.ident,
        );
    }
}

/// An airport whose runways are drawn needs no symbol.
fn drawn_whole(view: &View<'_>, point: &NavPoint) -> bool {
    let airports = &view.cache.around.airports;
    point.kind == PointKind::Airport && airports.iter().any(|a| a.point.ident == point.ident)
}

/// The flight plan: the leg being flown in magenta, the others white.
pub(crate) fn plan(c: &mut Canvas<'_>, suite: &Suite, map: &MapProjection) {
    let place = |at: LatLon| map.project(at.lat_deg, at.lon_deg);
    let fms = &suite.fms;
    let points = &fms.plan.points;
    let active = fms.active_index();
    for (index, (a, b)) in (1..).zip(points.iter().zip(points.iter().skip(1))) {
        if Some(index) != active {
            c.edged_line(place(a.point.at), place(b.point.at), 3.0, Theme::WHITE);
        }
    }
    if let Some([from, to]) = flown(suite) {
        c.edged_line(place(from), place(to), 4.0, Theme::MAGENTA);
    }
    for (index, planned) in drawn_with_the_plan(suite) {
        let at = place(planned.point.at);
        if !map.rect.inset(4.0).contains(at) {
            continue;
        }
        let lit = Some(index) == active || (active.is_none() && index == points.len());
        let colour = if lit { Theme::MAGENTA } else { Theme::WHITE };
        symbols::point(c, at, 7.5, &planned.point);
        label(
            c,
            pt(at.x + 6.0, at.y - 18.0),
            11.5,
            colour,
            &planned.point.ident,
        );
    }
}

/// The points of the plan, and the one flown direct to that is not in it, with their places.
fn drawn_with_the_plan(suite: &Suite) -> impl Iterator<Item = (usize, &PlanPoint)> {
    let fms = &suite.fms;
    let direct = fms.leg.iter().map(|leg| &leg.to);
    let direct = direct.filter(|_| fms.active_index().is_none());
    fms.plan.points.iter().chain(direct).enumerate()
}

/// The two ends of the course being flown: the leg, or a course the pilot holds, which
/// runs through its point.
fn flown(suite: &Suite) -> Option<[LatLon; 2]> {
    const HELD_NM: f64 = 60.0;
    let fms = &suite.fms;
    let leg = fms.leg.as_ref()?;
    let to = leg.to.point.at;
    Some(match (fms.obs_deg, fms.guidance) {
        (Some(_), Some(held)) => {
            [180.0, 0.0].map(|turned| to.moved(held.course_deg + turned, HELD_NM))
        }
        _ => [leg.from, to],
    })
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
