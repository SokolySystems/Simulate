//! The airspaces, each class by its own line.

use sim_glass::{Canvas, MapProjection, Point, Rect, Rgba8, Theme, pt};

use sim3x_avionics::navdata::{Airspace, AirspaceClass};

use super::super::super::View;
use super::super::super::detail::Shows;
use super::super::super::style::bold;
use super::super::super::symbols::Ground;
use super::super::chart_frame::{Pattern, blocks, patterned, toothed};
use super::{Room, may_show, traced};

/// Bytes of lines put into one scene, well below what it holds.
const SCENE_WEIGHT: f32 = 40_000.0;

/// The pattern of an airspace's line.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Edge {
    Solid,
    Dashed(Pattern),
    /// Blocks beside one another.
    Blocks,
    /// With teeth toward the inside.
    Toothed,
}

/// How the line of a class is drawn: its pattern, its width and its colour over the
/// darker line beneath it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Line {
    edge: Edge,
    width: f32,
    colour: Rgba8,
    beneath: Rgba8,
}

const DARK_BLUE: Rgba8 = Rgba8::rgb(40, 56, 128);
const DARK_PURPLE: Rgba8 = Rgba8::rgb(72, 40, 80);
/// Dashes long enough to tell from the blocks of an alert area.
const LONG_DASHES: Pattern = Pattern {
    mark: 12.0,
    step: 16.0,
};

impl Line {
    /// The line for `ground`: on white the darker colour is the one that stands out.
    const fn on(self, ground: Ground) -> Self {
        match ground {
            Ground::Coloured => self,
            Ground::White => Self {
                colour: self.beneath,
                beneath: Theme::WHITE,
                ..self
            },
        }
    }
}

const fn line_of(class: AirspaceClass) -> Line {
    let (edge, width, colour, beneath) = match class {
        AirspaceClass::B => (Edge::Solid, 2.6, Rgba8::rgb(104, 128, 204), DARK_BLUE),
        AirspaceClass::C => (Edge::Solid, 2.6, Rgba8::rgb(170, 116, 196), DARK_PURPLE),
        AirspaceClass::D => (
            Edge::Dashed(LONG_DASHES),
            2.6,
            Rgba8::rgb(122, 184, 236),
            DARK_BLUE,
        ),
        AirspaceClass::Restricted | AirspaceClass::Prohibited | AirspaceClass::Warning => {
            (Edge::Toothed, 1.6, Rgba8::rgb(104, 128, 204), DARK_BLUE)
        }
        AirspaceClass::Military => (Edge::Toothed, 1.6, Rgba8::rgb(170, 116, 196), DARK_PURPLE),
        AirspaceClass::Alert => (Edge::Blocks, 3.0, Rgba8::rgb(104, 128, 204), DARK_BLUE),
        AirspaceClass::Other | AirspaceClass::EuroAirway => {
            (Edge::Blocks, 3.0, Rgba8::rgb(150, 98, 168), DARK_PURPLE)
        }
    };
    Line {
        edge,
        width,
        colour,
        beneath,
    }
}

/// How far above and below an airspace the aircraft still has to do with it, feet.
const CONCERNS_FT: f64 = 1_000.0;
/// The altitudes stand this far inside the edge, pixels.
const LABEL_IN_PX: f32 = 22.0;
/// The room they take, pixels.
const LABEL_PX: [f32; 2] = [30.0, 28.0];

/// An airspace as it falls on a map.
#[derive(Debug, Clone)]
pub(crate) struct Laid<'a> {
    space: &'a Airspace,
    /// Its outline, closed.
    points: Vec<Point>,
    /// The aircraft is far above or below it.
    faint: bool,
}

/// `colour`, for what the aircraft is far above or below.
const fn faded(colour: Rgba8) -> Rgba8 {
    Rgba8::rgba(colour.r, colour.g, colour.b, 130)
}

impl Laid<'_> {
    /// About how many bytes its line takes.
    fn weight(&self) -> f32 {
        let pairs = self.points.iter().zip(self.points.iter().skip(1));
        let length: f32 = pairs.map(|(a, b)| (a.x - b.x).hypot(a.y - b.y)).sum();
        let corners = self.points.len() as f32 * 16.0;
        // No more of it is drawn than what crosses the map, whatever its size.
        let shown = length.min(6_000.0);
        match line_of(self.space.class).edge {
            Edge::Solid => corners,
            Edge::Dashed(pattern) => corners + shown / pattern.step * 24.0,
            Edge::Blocks => corners + shown / 6.5 * 18.0,
            Edge::Toothed => corners + shown / 7.0 * 48.0,
        }
    }

    fn draw(&self, c: &mut Canvas<'_>, window: Rect, ground: Ground) {
        let line = line_of(self.space.class).on(ground);
        let points = &self.points;
        if self.faint {
            let colour = faded(line.colour);
            match line.edge {
                Edge::Solid => c.path(points, 1.2, colour),
                Edge::Dashed(pattern) => patterned(c, window, points, pattern, 1.2, colour),
                Edge::Blocks => blocks(c, window, points, colour),
                Edge::Toothed => toothed(c, window, points, 1.0, colour),
            }
            return;
        }
        match line.edge {
            Edge::Solid => {
                c.path(points, line.width + 2.4, line.beneath);
                c.path(points, line.width, line.colour);
            }
            Edge::Dashed(pattern) => {
                c.path(points, line.width + 2.0, line.beneath);
                patterned(c, window, points, pattern, line.width, line.colour);
            }
            Edge::Blocks => {
                c.path(points, 1.2, line.beneath);
                blocks(c, window, points, line.colour);
            }
            Edge::Toothed => {
                toothed(c, window, points, line.width + 2.4, line.beneath);
                toothed(c, window, points, line.width, line.colour);
            }
        }
    }

    /// Places a little inside its edge at which its altitudes can stand, all round it.
    fn label_places(&self) -> impl Iterator<Item = Point> + '_ {
        const PLACES: usize = 40;
        let count = self.points.len().max(1) as f32;
        let sum = |get: fn(&Point) -> f32| self.points.iter().map(get).sum::<f32>();
        let middle = pt(sum(|p| p.x) / count, sum(|p| p.y) / count);
        let every = self.points.len().div_ceil(PLACES).max(1);
        self.points.iter().step_by(every).map(move |edge| {
            let (dx, dy) = (middle.x - edge.x, middle.y - edge.y);
            let part = (LABEL_IN_PX / dx.hypot(dy).max(1.0)).min(1.0);
            pt(edge.x + dx * part, edge.y + dy * part)
        })
    }
}

/// The airspaces that may show on `map`, those that concern the aircraft last.
pub(crate) fn airspaces<'a>(view: &View<'a>, map: &MapProjection) -> Vec<Laid<'a>> {
    let suite = view.suite;
    let altitude = suite.flight.altitude_ft;
    let altitude = altitude.or(suite.sensed.gps.map(|fix| fix.altitude_ft));
    let altitude = altitude.filter(|_| Shows::on(view, map).sorts_airspace());
    let mut laid = Vec::new();
    for space in &view.cache.around.airspaces {
        let mut points = traced(map, &space.outline);
        if points.len() < 3 || !may_show(&points, map.rect) {
            continue;
        }
        points.extend(points.first().copied());
        let far =
            |ft: f64| ft < space.floor_ft - CONCERNS_FT || ft > space.ceiling_ft + CONCERNS_FT;
        let faint = altitude.is_some_and(far);
        laid.push(Laid {
            space,
            points,
            faint,
        });
    }
    laid.sort_by_key(|laid| !laid.faint);
    laid
}

/// Parts of `laid` that each fit in a scene.
pub(crate) fn in_scenes<'l, 'a>(laid: &'l [Laid<'a>]) -> Vec<&'l [Laid<'a>]> {
    let mut parts = Vec::new();
    let mut rest = laid;
    while !rest.is_empty() {
        let mut weight = 0.0;
        let fits = rest.iter().take_while(|space| {
            weight += space.weight();
            weight <= SCENE_WEIGHT
        });
        let count = fits.count().max(1);
        let (part, more) = rest.split_at(count.min(rest.len()));
        parts.push(part);
        rest = more;
    }
    parts
}

/// Draws the airspaces `laid` on `map`.
pub(crate) fn draw_airspaces(
    c: &mut Canvas<'_>,
    map: &MapProjection,
    laid: &[Laid<'_>],
    ground: Ground,
) {
    for space in laid {
        space.draw(c, map.rect, ground);
    }
}

/// Letters the floors and ceilings of the airspaces `laid`, each where there is `room`;
/// those that concern the aircraft choose first.
pub(crate) fn airspace_altitudes(
    c: &mut Canvas<'_>,
    laid: &[Laid<'_>],
    ground: Ground,
    room: &mut Room,
) {
    let [wide, tall] = LABEL_PX;
    for space in laid.iter().rev() {
        let mut places = space.label_places();
        let free = places.find(|at| room.take(Rect::centred(*at, wide, tall)));
        if let Some(at) = free {
            limits(c, at, space, ground);
        }
    }
}

/// `colour`, nearer to white.
fn lighter(Rgba8 { r, g, b, .. }: Rgba8) -> Rgba8 {
    const SHARE: f32 = 0.45;
    let part = |part: u8| (f32::from(255 - part)).mul_add(SHARE, f32::from(part)) as u8;
    Rgba8::rgb(part(r), part(g), part(b))
}

/// A limit in hundreds of feet.
fn hundreds(ft: f64) -> String {
    if ft < 50.0 {
        "SFC".to_owned()
    } else {
        format!("{:.0}", ft / 100.0)
    }
}

/// The ceiling of a class D in brackets; for the others the ceiling over the floor.
fn limits(c: &mut Canvas<'_>, at: Point, laid: &Laid<'_>, ground: Ground) {
    let line = line_of(laid.space.class).on(ground);
    // The letters are small: lighter than the line, they still read on dark ground.
    let (letters, shade) = match ground {
        Ground::Coloured => (lighter(line.colour), Theme::SHADE),
        Ground::White => (line.colour, ground.shade()),
    };
    let (letters, shade) = if laid.faint {
        (faded(letters), Theme::with_alpha(shade, 60))
    } else {
        (letters, shade)
    };
    let style = bold(10.5, letters);
    let ceiling = hundreds(laid.space.ceiling_ft);
    if laid.space.class == AirspaceClass::D {
        let [wide, tall] = [c.width(style, &ceiling) / 2.0 + 6.0, 9.0];
        c.fill(Rect::centred(at, wide * 2.0, tall * 2.0), shade);
        c.text(at, style, &ceiling);
        brackets(c, at, [wide, tall], letters);
        return;
    }
    let floor = hundreds(laid.space.floor_ft);
    let wide = c.width(style, &ceiling).max(c.width(style, &floor));
    c.fill(Rect::centred(at, wide + 6.0, 28.0), shade);
    c.text(pt(at.x, at.y - 7.5), style, &ceiling);
    c.text(pt(at.x, at.y + 7.5), style, &floor);
    let half = wide / 2.0 + 1.0;
    c.line(pt(at.x - half, at.y), pt(at.x + half, at.y), 1.4, letters);
}

fn brackets(c: &mut Canvas<'_>, at: Point, [wide, tall]: [f32; 2], colour: Rgba8) {
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let place = |across: f32, down: f32| pt(at.x + x * across, at.y + y * down);
        let corner = [
            place(wide - 5.0, tall),
            place(wide, tall),
            place(wide, tall - 5.0),
        ];
        c.path(&corner, 1.5, colour);
    }
}
