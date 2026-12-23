//! The airspaces, each class by its own line.

use sim_glass::{Canvas, MapProjection, Point, Rect, Rgba8, Theme, pt};

use sim3x_avionics::navdata::{Airspace, AirspaceClass};

use super::super::super::View;
use super::super::super::style::narrow;
use super::super::chart_frame::{Pattern, blocks, patterned, toothed};
use super::{may_show, traced};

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
        AirspaceClass::Other => (Edge::Blocks, 3.0, Rgba8::rgb(150, 98, 168), DARK_PURPLE),
    };
    Line {
        edge,
        width,
        colour,
        beneath,
    }
}

/// An airspace as it falls on a map.
#[derive(Debug, Clone)]
pub(crate) struct Laid<'a> {
    space: &'a Airspace,
    /// Its outline, closed.
    points: Vec<Point>,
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

    fn draw(&self, c: &mut Canvas<'_>, window: Rect) {
        let line = line_of(self.space.class);
        let points = &self.points;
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
}

/// The airspaces that may show on `map`.
pub(crate) fn airspaces<'a>(view: &View<'a>, map: &MapProjection) -> Vec<Laid<'a>> {
    let mut laid = Vec::new();
    for space in &view.cache.around.airspaces {
        let mut points = traced(map, &space.outline);
        if points.len() < 3 || !may_show(&points, map.rect) {
            continue;
        }
        points.extend(points.first().copied());
        laid.push(Laid { space, points });
    }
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
pub(crate) fn draw_airspaces(c: &mut Canvas<'_>, map: &MapProjection, laid: &[Laid<'_>]) {
    for space in laid {
        space.draw(c, map.rect);
    }
    for space in laid {
        if matches!(space.space.class, AirspaceClass::B | AirspaceClass::C) {
            altitudes(c, map.rect, space);
        }
    }
}

/// The ceiling over the floor, in hundreds of feet, on an airspace's edge.
fn altitudes(c: &mut Canvas<'_>, rect: Rect, laid: &Laid<'_>) {
    let inside = rect.inset(24.0);
    let Some(at) = laid.points.iter().find(|at| inside.contains(**at)) else {
        return;
    };
    let colour = line_of(laid.space.class).colour;
    let limits = [laid.space.floor_ft, laid.space.ceiling_ft];
    let [floor, ceiling] = limits.map(|ft| {
        if ft < 50.0 {
            "SFC".to_owned()
        } else {
            format!("{:.0}", ft / 100.0)
        }
    });
    c.fill(Rect::centred(*at, 26.0, 26.0), Theme::DARK_SHADE);
    c.text(pt(at.x, at.y - 6.0), narrow(9.0, colour), &ceiling);
    c.text(pt(at.x, at.y + 7.0), narrow(9.0, colour), &floor);
    c.line(pt(at.x - 9.0, at.y), pt(at.x + 9.0, at.y), 1.0, colour);
}
