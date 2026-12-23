//! The points of a map with their names, and the flight plan.

use sim_glass::{Canvas, MapProjection, Point, Rect, Rgba8, Theme, pt};

use sim3x_avionics::Suite;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{Airport, NavPoint, PointKind};
use sim3x_avionics::suite::fms::PlanPoint;

use super::super::super::View;
use super::super::super::detail::Shows;
use super::super::super::style::narrow;
use super::super::super::symbols::{self, Ground};

/// Half the size of an airport with services, pixels; other symbols go by it.
const AIRPORT_PX: f32 = 11.5;
/// Half the size of a navaid.
const NAVAID_PX: f32 = 8.5;
/// Half the size of a fix.
const FIX_PX: f32 = 7.0;

/// A name on a shaded plate, so it reads over the ground.
pub(crate) fn label(
    c: &mut Canvas<'_>,
    (at, size): (Point, f32),
    colour: Rgba8,
    text: &str,
    ground: Ground,
) {
    let style = narrow(size, colour);
    let wide = c.width(style, text) + 5.0;
    c.fill(Rect::centred(at, wide, size + 4.0), ground.plate());
    c.text(at, style, text);
}

/// The points of a map as they are drawn: each finds the room the others left.
struct Placed<'c, 'b> {
    c: &'c mut Canvas<'b>,
    map: MapProjection,
    shows: Shows,
    taken: Vec<Point>,
}

impl Placed<'_, '_> {
    /// Draws `point` with its name, by `symbol`, where there is room.
    fn put(
        &mut self,
        point: &NavPoint,
        half: f32,
        symbol: impl FnOnce(&mut Canvas<'_>, Point, f32, Ground),
    ) {
        let at = self.map.project(point.at.lat_deg, point.at.lon_deg);
        let crowds = |other: &Point| (other.x - at.x).abs() < 34.0 && (other.y - at.y).abs() < 20.0;
        if !self.map.rect.inset(4.0).contains(at) || self.taken.iter().any(crowds) {
            return;
        }
        self.taken.push(at);
        let ground = self.shows.ground();
        symbol(self.c, at, half, ground);
        let size = 10.0 * self.shows.text(point.kind).factor();
        let above = pt(at.x, at.y - half - 3.0 - size / 2.0);
        match ground {
            Ground::Coloured => {
                label(self.c, (above, size), Theme::WHITE, &point.ident, ground);
            }
            Ground::White => {
                let style = narrow(size + 1.0, Theme::BLACK);
                self.c.text(above, style, &point.ident);
            }
        }
    }
}

/// Whether the runways of the airport `ident` can be drawn in place of its symbol.
fn has_runways(airports: &[Airport], ident: &str) -> bool {
    let airport = airports.iter().find(|a| a.point.ident == ident);
    airport.is_some_and(|airport| !airport.runways.is_empty())
}

/// The airports, navaids, fixes and stored waypoints.
pub(crate) fn points(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection) {
    let shows = Shows::on(view, map);
    let around = &view.cache.around;
    // The plan letters its own points over these, and keeps the room around them.
    let changed = view.state.draft.iter().flat_map(|draft| &draft.plan.points);
    let planned = drawn_with_the_plan(view.suite).map(|(_, planned)| planned);
    let taken = planned
        .chain(changed)
        .map(|planned| planned.point.at)
        .map(|at| map.project(at.lat_deg, at.lon_deg))
        .collect();
    let mut placed = Placed {
        c,
        map: *map,
        shows,
        taken,
    };
    for mark in &around.marks {
        let drawn = shows.pavement() && has_runways(&around.airports, &mark.point.ident);
        placed.put(&mark.point, AIRPORT_PX, |c, at, half, ground| {
            if !drawn {
                symbols::airport(c, at, half, mark, ground);
            }
        });
    }
    for mark in &around.navaids {
        placed.put(&mark.point, NAVAID_PX, |c, at, half, ground| {
            symbols::navaid(c, at, half, mark.kind, ground);
        });
    }
    let users = view.suite.fms.user_points.iter();
    let users = users.filter(|_| shows.place(PointKind::User));
    for point in around.fixes.iter().chain(users) {
        let half = if point.kind == PointKind::Fix {
            FIX_PX
        } else {
            NAVAID_PX
        };
        placed.put(point, half, |c, at, half, ground| {
            symbols::place(c, at, half, point, ground);
        });
    }
}

/// The flight plan: the leg being flown in magenta, the others white.
pub(crate) fn plan(c: &mut Canvas<'_>, view: &View<'_>, map: &MapProjection) {
    let suite = view.suite;
    let place = |at: LatLon| map.project(at.lat_deg, at.lon_deg);
    let fms = &suite.fms;
    let points = &fms.plan.points;
    let active = fms.active_index();
    let ground = Shows::on(view, map).ground();
    let leg = |c: &mut Canvas<'_>, [from, to]: [LatLon; 2], width: f32, colour: Rgba8| {
        let ends = [place(from), place(to)];
        if ground == Ground::White {
            c.path(&ends, width + 2.4, Theme::BLACK);
        }
        let [from, to] = ends;
        c.edged_line(from, to, width, colour);
    };
    for (index, (a, b)) in (1..).zip(points.iter().zip(points.iter().skip(1))) {
        if Some(index) != active {
            leg(c, [a.point.at, b.point.at], 3.0, Theme::WHITE);
        }
    }
    if let Some(ends) = flown(suite) {
        leg(c, ends, 4.0, Theme::MAGENTA);
    }
    for (index, planned) in drawn_with_the_plan(suite) {
        let at = place(planned.point.at);
        if !map.rect.inset(4.0).contains(at) {
            continue;
        }
        let lit = Some(index) == active || (active.is_none() && index == points.len());
        let colour = if lit { Theme::MAGENTA } else { Theme::WHITE };
        symbols::known(c, view.db, (at, 10.5), &planned.point, ground);
        let above = pt(at.x + 6.0, at.y - 20.0);
        label(c, (above, 11.5), colour, &planned.point.ident, ground);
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
