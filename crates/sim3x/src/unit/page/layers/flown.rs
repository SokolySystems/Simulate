//! Where the aircraft has been, where it is heading, and the circles the pilot is warned
//! of entering.

use sim_glass::{Canvas, MapProjection, Point, Rgba8, Theme, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::suite::logs::trail::Trail;
use sim3x_avionics::suite::settings::{TrackColour, TrackVector};

use super::super::super::View;
use super::super::super::detail::Shows;
use super::points::label;
use super::{may_show, traced};

/// Points of one line. A line goes on where the one before it ended.
const LINE_POINTS: usize = 256;
/// Points of all the tracks that one scene has room for.
const TRACK_POINTS: usize = 3_000;
/// Distance between the dots of a flight's path, pixels.
const DOT_GAP: f32 = 8.0;
/// Dots one scene has room for.
const DOTS: usize = 1_600;
/// Ticks nearer than this together would be a solid bar, pixels.
const TICK_PX: f32 = 4.0;
/// Half the length of a tick, pixels.
const TICK_HALF: f32 = 5.0;
/// The ring of a proximity waypoint.
const PROXIMITY: Rgba8 = Rgba8::rgb(255, 40, 40);

fn colour(track: TrackColour) -> Rgba8 {
    let [red, green, blue] = track.rgb();
    Rgba8::rgb(red, green, blue)
}

/// Draws a chain of places. Returns how many points it took.
fn path(
    c: &mut Canvas<'_>,
    map: &MapProjection,
    trail: &Trail,
    (wide, ink): (f32, Rgba8),
    room: usize,
) -> usize {
    let every = trail.len().div_ceil(room.max(1)).max(1);
    let places: Vec<LatLon> = trail
        .points()
        .enumerate()
        .filter(|(index, _)| index.is_multiple_of(every) || index + 1 == trail.len())
        .map(|(_, point)| point.at)
        .collect();
    let points = traced(map, &places);
    if points.len() < 2 || !may_show(&points, map.rect) {
        return 0;
    }
    let mut from = points.as_slice();
    while from.len() > 1 {
        let (line, _) = from.split_at(from.len().min(LINE_POINTS));
        c.path(line, wide, ink);
        from = from.get(line.len() - 1..).unwrap_or_default();
    }
    points.len()
}

/// The path of a flight in dots, and a pin at each end of it.
pub(crate) fn flight(c: &mut Canvas<'_>, map: &MapProjection, trail: &Trail) {
    let places: Vec<LatLon> = trail.points().map(|point| point.at).collect();
    let points = traced(map, &places);
    let mut dots = Vec::new();
    // Distance along the line from its last dot, carried on over each corner.
    let mut since = 0.0_f32;
    for (a, b) in points.iter().zip(points.iter().skip(1)) {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let length = dx.hypot(dy);
        let mut along = DOT_GAP - since;
        while along < length {
            let dot = pt(a.x + dx * along / length, a.y + dy * along / length);
            if map.rect.contains(dot) {
                dots.push(dot);
            }
            along += DOT_GAP;
        }
        since = length - (along - DOT_GAP);
    }
    for dot in dots.iter().take(DOTS) {
        c.disc(*dot, 2.8, Theme::BLACK);
        c.disc(*dot, 1.8, Theme::WHITE);
    }
    for at in [places.first(), places.last()].into_iter().flatten() {
        pin(c, map.project(at.lat_deg, at.lon_deg));
    }
}

fn pin(c: &mut Canvas<'_>, at: Point) {
    let head = pt(at.x + 7.0, at.y - 15.0);
    c.edged_line(at, head, 2.0, Theme::WHITE);
    c.disc(head, 6.5, Theme::BLACK);
    c.disc(head, 5.0, Rgba8::rgb(60, 150, 235));
}

/// The tracks that are set to show: the saved ones beneath the active one.
pub(crate) fn tracks(c: &mut Canvas<'_>, suite: &Suite, map: &MapProjection) {
    let log = &suite.logs.track;
    let mut room = TRACK_POINTS;
    let saved = log.saved.iter().filter(|track| track.shown);
    let active = suite.settings.map.track_log;
    let active = active.then_some((&log.active, suite.settings.track.colour));
    let all = saved
        .map(|track| (&track.trail, track.colour))
        .chain(active);
    let share = TRACK_POINTS / all.clone().count().max(1);
    for (trail, ink) in all {
        let taken = path(c, map, trail, (2.0, colour(ink)), share.min(room));
        room = room.saturating_sub(taken);
    }
    // The last place recorded can lie far behind on a straight track.
    let last = log.active.points().last().filter(|_| active.is_some());
    if let Some((last, fix)) = last.zip(suite.sensed.gps) {
        let ends = [last.at, fix.at].map(|at| map.project(at.lat_deg, at.lon_deg));
        let [from, to] = ends;
        if may_show(&ends, map.rect) {
            c.line(from, to, 2.0, colour(suite.settings.track.colour));
        }
    }
}

/// The line ahead of the aircraft, with a tick at each whole minute or mile.
pub(crate) fn vector(c: &mut Canvas<'_>, suite: &Suite, map: &MapProjection) {
    let Some(fix) = suite.sensed.gps.filter(|fix| fix.ground_speed_kt > 30.0) else {
        return;
    };
    let mile_a_minute = fix.ground_speed_kt / 60.0;
    let (long_nm, tick_nm) = match suite.settings.track.vector {
        TrackVector::Off => return,
        TrackVector::Distance(nm) => (nm, 1.0),
        TrackVector::Time(seconds) => (f64::from(seconds) / 60.0 * mile_a_minute, mile_a_minute),
    };
    let ahead = |nm: f64| {
        let at = fix.at.moved(fix.track_deg, nm);
        map.project(at.lat_deg, at.lon_deg)
    };
    let (start, end) = (ahead(0.0), ahead(long_nm));
    c.edged_line(start, end, 2.0, Theme::CYAN);
    let (dx, dy) = (end.x - start.x, end.y - start.y);
    let length = dx.hypot(dy);
    let apart = length * (tick_nm / long_nm) as f32;
    if apart < TICK_PX {
        return;
    }
    let across = pt(-dy / length * TICK_HALF, dx / length * TICK_HALF);
    // A length of just so many ticks may come out a hair shorter.
    let ticks = (long_nm / tick_nm + 1e-6).floor() as usize;
    for tick in (1..=ticks).map(|index| ahead(index as f64 * tick_nm)) {
        let side = |by: f32| pt(tick.x + across.x * by, tick.y + across.y * by);
        c.edged_line(side(-1.0), side(1.0), 2.0, Theme::CYAN);
    }
}

/// The circles around the proximity waypoints. They show whether or not they alarm.
pub(crate) fn proximity(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection) {
    let ground = Shows::on(view, map).ground();
    for kept in &view.suite.proximity.points {
        let at = kept.point.at;
        let rim = at.moved(0.0, kept.radius_nm);
        let [centre, rim] = [at, rim].map(|at| map.project(at.lat_deg, at.lon_deg));
        let radius = (rim.x - centre.x).hypot(rim.y - centre.y);
        let corners = [-radius, radius].map(|by| Point {
            x: centre.x + by,
            y: centre.y + by,
        });
        if !may_show(&corners, map.rect) {
            continue;
        }
        c.ring(centre, radius.max(3.0), 2.0, PROXIMITY);
        if radius > 14.0 {
            let foot = pt(centre.x, centre.y + 12.0);
            label(c, (foot, 9.0), PROXIMITY, &kept.point.ident, ground);
        }
    }
}
