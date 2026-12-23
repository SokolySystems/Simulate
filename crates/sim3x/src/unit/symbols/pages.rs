//! The signs of the pages, in the bar that names the page and where one is picked.

use sim_glass::{Canvas, Point, Rgba8, Theme, polar, pt};

use super::super::act::{Nearest, Page};
use super::super::style::bold;
use super::{square, triangle};

const SEA: Rgba8 = Rgba8::rgb(34, 104, 168);
const LAND: Rgba8 = Rgba8::rgb(112, 178, 72);
const PAPER: Rgba8 = Rgba8::rgb(214, 204, 160);
const CLOUD: Rgba8 = Rgba8::rgb(176, 182, 190);
const METAL: Rgba8 = Rgba8::rgb(176, 180, 184);
const PURPLE: Rgba8 = Rgba8::rgb(208, 64, 208);
const BEACON: Rgba8 = Rgba8::rgb(80, 210, 226);

/// Where a sign is drawn, and half its size.
#[derive(Clone, Copy)]
struct Spot {
    at: Point,
    half: f32,
}

impl Spot {
    fn to(self, x: f32, y: f32) -> Point {
        pt(self.at.x + x * self.half, self.at.y + y * self.half)
    }

    fn all<const N: usize>(self, places: [(f32, f32); N]) -> [Point; N] {
        places.map(|(x, y)| self.to(x, y))
    }

    const fn part(self, at: Point, share: f32) -> Self {
        Self {
            at,
            half: self.half * share,
        }
    }
}

/// The sign of a page.
pub(crate) fn page(c: &mut Canvas<'_>, at: Point, half: f32, page: Page) {
    let spot = Spot { at, half };
    match page {
        Page::Map => globe(c, spot),
        Page::Charts => chart(c, spot),
        Page::Waypoint => {
            airport(c, spot.part(spot.to(-0.95, 0.0), 0.5));
            vor(c, spot.part(at, 0.45));
            let fix = triangle(spot.to(0.95, 0.08), half * 0.5);
            c.polygon(&fix, BEACON);
        }
        Page::Plan => {
            c.path(&spot.all([(-1.0, 0.7), (0.3, -0.3)]), 2.5, Theme::MAGENTA);
            c.path(&spot.all([(0.3, -0.3), (1.0, 0.7)]), 2.5, BEACON);
            for (x, y) in [(-1.0, 0.7), (1.0, 0.7)] {
                c.disc(spot.to(x, y), half * 0.17, Theme::WHITE);
            }
            super::ownship(c, spot.to(-0.05, -0.25), 0.9, half * 0.62);
        }
        Page::Weather => weather(c, spot),
        Page::Terrain => {
            let far = [(-0.3, 0.8), (0.35, -0.8), (1.05, 0.8)];
            let near = [(-1.05, 0.8), (-0.45, -0.25), (0.35, 0.8)];
            c.polygon(&spot.all(far), Theme::YELLOW);
            let peak = [(0.08, -0.12), (0.35, -0.8), (0.66, -0.1), (0.36, 0.12)];
            c.polygon(&spot.all(peak), Theme::RED);
            c.polygon(&spot.all(near), Rgba8::rgb(214, 140, 40));
        }
        Page::Traffic => {
            let shape = [(-0.3, -0.5), (0.35, 0.15), (-0.3, 0.8), (-0.95, 0.15)];
            c.outline(&spot.all(shape), 2.0, Theme::WHITE);
            c.path(&spot.all([(0.75, 0.8), (0.75, -0.4)]), 2.0, Theme::WHITE);
            let head = spot.all([(0.45, -0.05), (0.75, -0.45), (1.05, -0.05)]);
            c.path(&head, 2.0, Theme::WHITE);
            c.text(spot.to(-0.3, -0.9), bold(half * 0.6, Theme::WHITE), "+20");
        }
        Page::Info => {
            grid(c, spot);
            let [a, b] = spot.all([(-0.25, 0.0), (0.2, 0.45)]);
            c.line(a, b, 2.5, Theme::RED);
            c.line(pt(b.x, a.y), pt(a.x, b.y), 2.5, Theme::RED);
        }
        Page::Engine => engine(c, spot),
        Page::Checklists => {
            c.outline(&square(at, half * 0.8), 2.0, Theme::WHITE);
            let tick = spot.all([(-0.45, 0.0), (-0.1, 0.4), (0.5, -0.45)]);
            c.path(&tick, 2.5, Theme::GREEN);
        }
        Page::Nearest(of) => nearest(c, spot, of),
    }
}

/// What the nearest pages list, each by the symbol it has on the map.
fn nearest(c: &mut Canvas<'_>, spot: Spot, of: Nearest) {
    let Spot { at, half } = spot;
    match of {
        Nearest::Airport => airport(c, spot),
        Nearest::Weather => weather(c, spot),
        Nearest::Vor => vor(c, spot),
        Nearest::Ndb => {
            c.disc(at, half * 0.3, PURPLE);
            c.ring(at, half * 0.6, 1.5, PURPLE);
            c.ring(at, half * 0.92, 1.5, PURPLE);
        }
        Nearest::Fix => c.polygon(&triangle(at, half * 0.95), BEACON),
        Nearest::VisualPoint => c.outline(&triangle(at, half * 0.95), 2.0, PURPLE),
        Nearest::User => {
            c.polygon(&square(at, half * 0.75), Theme::WHITE);
            c.text(at, bold(half, Theme::BLACK), "U");
        }
        Nearest::City => {
            c.ring(at, half * 0.8, 2.0, Theme::WHITE);
            c.disc(at, half * 0.4, Theme::WHITE);
        }
        Nearest::Centre => {
            let mast = spot.all([(-0.45, 0.95), (0.0, -0.45), (0.45, 0.95)]);
            c.path(&mast, 2.0, Theme::WHITE);
            for ring in [0.4_f32, 0.75] {
                let top = spot.to(0.0, -0.45);
                c.arc(top, half * ring, [0.9, 1.4], 2.0, BEACON);
                c.arc(top, half * ring, [-2.3, 1.4], 2.0, BEACON);
            }
        }
        Nearest::FlightService => {
            c.outline(&square(at, half * 0.8), 2.0, BEACON);
            c.text(at, bold(half * 1.1, Theme::WHITE), "?");
        }
        Nearest::Airspace => {
            c.ring(at, half * 0.95, 2.0, SEA);
            c.ring(at, half * 0.5, 2.0, PURPLE);
        }
    }
}

/// The whole earth with its land.
fn globe(c: &mut Canvas<'_>, spot: Spot) {
    c.disc(spot.at, spot.half, SEA);
    let west = [
        (-0.78, -0.42),
        (-0.25, -0.78),
        (0.0, -0.5),
        (-0.3, -0.18),
        (-0.42, 0.08),
        (-0.7, -0.05),
    ];
    let south = [(-0.3, 0.18), (0.02, 0.3), (-0.1, 0.62), (-0.28, 0.82)];
    let east = [
        (0.32, -0.5),
        (0.72, -0.48),
        (0.86, 0.05),
        (0.6, 0.62),
        (0.42, 0.18),
        (0.25, -0.1),
    ];
    c.polygon(&spot.all(west), LAND);
    c.polygon(&spot.all(south), LAND);
    c.polygon(&spot.all(east), LAND);
}

/// The earth as a net of meridians and parallels.
fn grid(c: &mut Canvas<'_>, spot: Spot) {
    const NET: Rgba8 = Rgba8::rgb(150, 206, 236);
    c.disc(spot.at, spot.half, SEA);
    c.ring(spot.at, spot.half, 1.5, NET);
    for y in [-0.45_f32, 0.0, 0.45] {
        let x = (1.0 - y * y).sqrt();
        c.path(&spot.all([(-x, y), (x, y)]), 1.0, NET);
    }
    for wide in [-0.5_f32, 0.0, 0.5] {
        let meridian = [-90.0_f32, -60.0, -30.0, 0.0, 30.0, 60.0, 90.0].map(|deg| {
            let (y, x) = deg.to_radians().sin_cos();
            spot.to(wide * x, y)
        });
        c.path(&meridian, 1.0, NET);
    }
}

/// A folded paper chart with a route.
fn chart(c: &mut Canvas<'_>, spot: Spot) {
    let fold = [
        (-1.0, -0.6),
        (-0.33, -0.9),
        (0.33, -0.6),
        (1.0, -0.9),
        (1.0, 0.6),
        (0.33, 0.9),
        (-0.33, 0.6),
        (-1.0, 0.9),
    ];
    c.polygon(&spot.all(fold), PAPER);
    let water = [(0.33, -0.6), (1.0, -0.9), (1.0, -0.1), (0.33, 0.2)];
    c.polygon(&spot.all(water), BEACON);
    for (x, top, foot) in [(-0.33, -0.9, 0.6), (0.33, -0.6, 0.9)] {
        c.path(&spot.all([(x, top), (x, foot)]), 1.0, Theme::BLACK);
    }
    c.path(
        &spot.all([(-0.75, 0.5), (0.0, -0.1), (0.75, 0.4)]),
        2.0,
        SEA,
    );
}

/// A cloud with rain and lightning.
fn weather(c: &mut Canvas<'_>, spot: Spot) {
    for (x, y, size) in [(-0.5, -0.15, 0.4), (0.05, -0.4, 0.5), (0.55, -0.12, 0.4)] {
        c.disc(spot.to(x, y), spot.half * size, CLOUD);
    }
    c.path(
        &spot.all([(-0.5, 0.05), (0.55, 0.05)]),
        spot.half * 0.4,
        CLOUD,
    );
    for x in [-0.55, -0.15] {
        c.path(&spot.all([(x, 0.4), (x - 0.18, 0.85)]), 2.5, BEACON);
    }
    let bolt = [(0.5, 0.2), (0.2, 0.6), (0.42, 0.6), (0.28, 1.0)];
    c.path(&spot.all(bolt), 2.5, Theme::YELLOW);
}

/// Cylinders over a crankcase, and the propeller's flange.
fn engine(c: &mut Canvas<'_>, spot: Spot) {
    let case = [
        (-0.75, -0.1),
        (0.8, -0.1),
        (0.8, 0.35),
        (0.45, 0.7),
        (-0.5, 0.7),
        (-0.75, 0.4),
    ];
    c.polygon(&spot.all(case), METAL);
    for x in [-0.5_f32, 0.0, 0.5] {
        c.path(&spot.all([(x, -0.15), (x, -0.75)]), spot.half * 0.36, METAL);
        for y in [-0.62, -0.42, -0.22] {
            let fin = spot.all([(x - 0.18, y), (x + 0.18, y)]);
            c.path(&fin, 1.0, Theme::BLACK);
        }
    }
    c.path(
        &spot.all([(-0.75, 0.15), (-1.1, 0.15)]),
        spot.half * 0.2,
        METAL,
    );
    c.path(
        &spot.all([(-1.1, -0.25), (-1.1, 0.55)]),
        spot.half * 0.14,
        METAL,
    );
}

/// An airport: a disc with its runway and four ticks.
fn airport(c: &mut Canvas<'_>, spot: Spot) {
    for turn in 0..4_u8 {
        let angle = f32::from(turn) * std::f32::consts::FRAC_PI_2;
        c.line(spot.at, polar(spot.at, spot.half, angle), 3.0, PURPLE);
    }
    c.disc(spot.at, spot.half * 0.78, PURPLE);
    let runway = spot.all([(-0.38, 0.38), (0.38, -0.38)]);
    c.path(&runway, spot.half * 0.24, Theme::WHITE);
}

fn vor(c: &mut Canvas<'_>, spot: Spot) {
    let corners = [30.0_f32, 90.0, 150.0, 210.0, 270.0, 330.0]
        .map(|deg| polar(spot.at, spot.half * 0.9, deg.to_radians()));
    c.outline(&corners, 2.0, BEACON);
    c.disc(spot.at, spot.half * 0.25, BEACON);
}
