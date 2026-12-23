//! What is drawn over the ground of a map.

mod airports;
mod rings;
mod sky;

use sim_glass::{Canvas, MapProjection, Point, Rect, Rgba8, Theme, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{AirspaceClass, NavPoint, PointKind};
use sim3x_avionics::suite::fms::PlanPoint;

use super::super::View;
use super::super::cache::Around;
use super::super::style::{bold, narrow};
use super::super::symbols;
use super::chart_frame::dashed;

pub(crate) use airports::{diagram, diagrams, extensions, miles};
pub(crate) use rings::rings;
pub(crate) use sky::{
    Shading, advisories, conditions, metars, precipitation, rain_colour, relief, terrain_colour,
};

/// Points of outlines one scene has room for.
const OUTLINE_POINTS: usize = 3_600;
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

const CLASS_B: Rgba8 = Rgba8::rgb(60, 130, 255);
const CLASS_C: Rgba8 = Rgba8::rgb(196, 60, 170);

/// The airspaces: solid for classes B and C, dashed for class D and the rest.
pub(crate) fn airspaces(c: &mut Canvas<'_>, map: &MapProjection, around: &Around) {
    let mut left = OUTLINE_POINTS;
    for space in &around.airspaces {
        let mut points = traced(map, &space.outline);
        if points.len() < 3 || points.len() > left || !may_show(&points, map.rect) {
            continue;
        }
        left -= points.len();
        points.extend(points.first().copied());
        let (colour, solid) = match space.class {
            AirspaceClass::B => (CLASS_B, true),
            AirspaceClass::C => (CLASS_C, true),
            AirspaceClass::D => (CLASS_B, false),
            AirspaceClass::Restricted => (Rgba8::rgb(255, 110, 40), true),
            AirspaceClass::Military => (Rgba8::rgb(200, 96, 60), true),
            AirspaceClass::Other => (Rgba8::rgb(150, 150, 150), false),
        };
        if solid || points.len() > 60 {
            c.path(&points, if solid { 2.0 } else { 1.2 }, colour);
        } else {
            dashed(c, &points, 1.5, colour);
        }
        if matches!(space.class, AirspaceClass::B | AirspaceClass::C) {
            altitudes(
                c,
                map.rect,
                &points,
                [space.floor_ft, space.ceiling_ft],
                colour,
            );
        }
    }
}

/// The ceiling over the floor, in hundreds of feet, on an airspace's edge.
fn altitudes(c: &mut Canvas<'_>, rect: Rect, points: &[Point], limits: [f64; 2], colour: Rgba8) {
    let inside = rect.inset(24.0);
    let Some(at) = points.iter().find(|at| inside.contains(**at)) else {
        return;
    };
    let hundreds = limits.map(|ft| {
        if ft < 50.0 {
            "SFC".to_owned()
        } else {
            format!("{:.0}", ft / 100.0)
        }
    });
    let [floor, ceiling] = hundreds;
    c.fill(Rect::centred(*at, 26.0, 26.0), Theme::DARK_SHADE);
    c.text(pt(at.x, at.y - 6.0), narrow(9.0, colour), &ceiling);
    c.text(pt(at.x, at.y + 7.0), narrow(9.0, colour), &floor);
    c.line(pt(at.x - 9.0, at.y), pt(at.x + 9.0, at.y), 1.0, colour);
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

/// The flight plan: the active leg in magenta, the others white.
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
    if let Some(leg) = &fms.leg {
        let (from, to) = (place(leg.from), place(leg.to.point.at));
        c.edged_line(from, to, 4.0, Theme::MAGENTA);
        if fms.obs_deg.is_some() || matches!(leg.to.role, sim3x_avionics::navdata::FixRole::Final) {
            extension(c, suite, map);
        }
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

/// The course to the active point, drawn back beyond its start.
fn extension(c: &mut Canvas<'_>, suite: &Suite, map: &MapProjection) {
    const LONG_NM: f64 = 20.0;
    let (Some(leg), Some(guidance)) = (&suite.fms.leg, suite.fms.guidance) else {
        return;
    };
    let to = leg.to.point.at;
    let course = guidance.course_deg + suite.flight.variation_deg;
    let start = to.moved(course + 180.0, LONG_NM);
    let ends = [start, to].map(|at| map.project(at.lat_deg, at.lon_deg));
    dashed(c, &ends, 3.0, Theme::MAGENTA);
}

/// The obstacles, coloured by how close their tops are to the aircraft's altitude.
pub(crate) fn obstacles(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection, named: bool) {
    let altitude = view.suite.sensed.gps.map_or(0.0, |fix| fix.altitude_ft);
    let shown = map.rect.inset(6.0);
    let near = view.cache.around.obstacles.iter();
    let near = near.map(|o| (o, map.project(o.at.lat_deg, o.at.lon_deg)));
    for (obstacle, at) in near.filter(|(_, at)| shown.contains(*at)).take(120) {
        let below = altitude - obstacle.top_msl_ft;
        symbols::obstacle(c, at, 8.0, below, obstacle.height_ft > 1_000.0);
        if obstacle.lighted {
            c.disc(pt(at.x, at.y - 15.0), 1.8, Theme::WHITE);
        }
        if named && below < 1_000.0 {
            let text = format!("{:.0}({:.0})", obstacle.top_msl_ft, obstacle.height_ft);
            c.text(pt(at.x, at.y + 9.0), narrow(8.0, Theme::WHITE), &text);
        }
    }
}

/// The traffic, with a vector along each track.
pub(crate) fn traffic(c: &mut Canvas<'_>, suite: &Suite, map: &MapProjection) {
    let shown = map.rect.inset(6.0);
    for track in &suite.hazards.traffic {
        let at = track.traffic.at;
        let place = map.project(at.lat_deg, at.lon_deg);
        if !shown.contains(place) {
            continue;
        }
        let turned = track.traffic.track_deg.map(|deg| map.screen_angle(deg));
        symbols::traffic(c, place, 7.5, track, turned);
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
