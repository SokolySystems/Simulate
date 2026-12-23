//! Map symbols.

mod chart;

use sim_glass::{Canvas, Point, Rgba8, Theme, polar, pt};

use sim3x_avionics::navdata::{NavPoint, NavaidKind, PointKind};

use super::style::bold;

pub(crate) use chart::{Ground, airport, known, navaid, place};
use chart::{NAVAID, PURPLE};

/// Draws what `point` is, `half` its size, as far as the point itself tells.
pub(crate) fn point(c: &mut Canvas<'_>, at: Point, half: f32, point: &NavPoint) {
    let ground = Ground::Coloured;
    match point.kind {
        PointKind::Airport | PointKind::Runway => {
            chart::airport(c, at, half, &chart::unknown(point), ground);
        }
        PointKind::Vor => chart::navaid(c, at, half, NavaidKind::Vor, ground),
        PointKind::Ndb => chart::navaid(c, at, half, NavaidKind::Ndb, ground),
        _ => chart::place(c, at, half, point.kind, ground),
    }
}

fn triangle(at: Point, half: f32) -> [Point; 3] {
    [0.0_f32, 120.0, 240.0].map(|deg| polar(at, half, deg.to_radians()))
}

fn square(at: Point, half: f32) -> [Point; 4] {
    [
        pt(at.x - half, at.y - half),
        pt(at.x + half, at.y - half),
        pt(at.x + half, at.y + half),
        pt(at.x - half, at.y + half),
    ]
}

/// The aircraft, its nose toward `clockwise_rad`.
pub(crate) fn ownship(c: &mut Canvas<'_>, at: Point, clockwise_rad: f32, size: f32) {
    let half = [
        (0.0, -1.0),
        (0.13, -0.72),
        (0.14, -0.25),
        (1.0, 0.16),
        (1.0, 0.34),
        (0.14, 0.18),
        (0.1, 0.62),
        (0.42, 0.84),
        (0.42, 0.98),
        (0.0, 0.88),
    ];
    let mut outline: Vec<Point> = half.iter().map(|(x, y)| pt(x * size, y * size)).collect();
    let mirrored = half.iter().rev().skip(1).take(8);
    outline.extend(mirrored.map(|(x, y)| pt(-x * size, y * size)));
    c.placed(at, clockwise_rad, |c| {
        c.edged_polygon(&outline, Theme::WHITE, 1.5, Theme::BLACK);
    });
}

/// A tower seen from the side: its foot at `foot`, `high` pixels tall and leaning by
/// `leaning_rad` with the horizon, with rays at the top when it is lighted.
pub(crate) fn tower(
    c: &mut Canvas<'_>,
    foot: Point,
    high: f32,
    leaning_rad: f32,
    colour: Rgba8,
    lighted: bool,
) {
    let half = (high * 0.28).clamp(3.0, 14.0);
    c.placed(foot, -leaning_rad, |c| {
        let shape = [pt(-half, 0.0), pt(0.0, -high), pt(half, 0.0)];
        c.path(&shape, 4.0, Theme::BLACK);
        c.path(&shape, 2.0, colour);
        c.disc(pt(0.0, -1.0), 2.0, colour);
        if !lighted {
            return;
        }
        for side in [-1.0_f32, 1.0] {
            for (x, y) in [(5.0, -3.0), (5.5, 1.0)] {
                let from = pt(side * 2.0, -high + y * 0.4);
                c.line(from, pt(side * x, -high + y), 1.5, colour);
            }
        }
        c.line(pt(0.0, -high - 2.0), pt(0.0, -high - 6.0), 1.5, colour);
    });
}

/// The sign of a page, in the bar that names it.
pub(crate) fn page(c: &mut Canvas<'_>, at: Point, half: f32, page: super::act::Page) {
    use super::act::Page;
    const BLUE: Rgba8 = Rgba8::rgb(96, 186, 236);
    let place = |x: f32, y: f32| pt(at.x + x * half, at.y + y * half);
    match page {
        Page::Map | Page::Charts | Page::Plan => {
            let fold = [
                place(-1.0, -0.6),
                place(-0.33, -0.9),
                place(0.33, -0.6),
                place(1.0, -0.9),
                place(1.0, 0.6),
                place(0.33, 0.9),
                place(-0.33, 0.6),
                place(-1.0, 0.9),
            ];
            c.edged_polygon(&fold, BLUE, 1.2, Theme::WHITE);
            let route = [place(-0.7, 0.4), place(-0.1, -0.2), place(0.7, 0.1)];
            c.path(&route, 2.0, Theme::MAGENTA);
        }
        Page::Waypoint | Page::Nearest(_) => {
            c.disc(at, half * 0.95, PURPLE);
            c.line(place(-0.5, 0.5), place(0.5, -0.5), 3.0, Theme::WHITE);
        }
        Page::Weather => {
            c.disc(place(-0.35, 0.1), half * 0.45, Theme::WHITE);
            c.disc(place(0.3, -0.05), half * 0.6, Theme::WHITE);
            c.line(place(-0.3, 0.6), place(-0.5, 1.0), 2.0, BLUE);
            c.line(place(0.3, 0.6), place(0.1, 1.0), 2.0, BLUE);
        }
        Page::Terrain => {
            let far = [place(-0.2, 0.8), place(0.4, -0.7), place(1.0, 0.8)];
            let near = [place(-1.0, 0.8), place(-0.4, -0.2), place(0.4, 0.8)];
            c.polygon(&far, Theme::YELLOW);
            c.polygon(&near, Theme::RED);
        }
        Page::Traffic => {
            let shape = [
                place(0.0, -0.9),
                place(0.9, 0.0),
                place(0.0, 0.9),
                place(-0.9, 0.0),
            ];
            c.outline(&shape, 2.5, Theme::WHITE);
        }
        Page::Info => {
            c.disc(at, half * 0.95, BLUE);
            c.text(at, bold(half * 1.1, Theme::WHITE), "i");
        }
        Page::Engine => {
            c.arc(at, half * 0.85, [-2.3, 4.6], 3.0, Theme::GREEN);
            c.line(at, place(0.5, -0.5), 2.5, Theme::WHITE);
        }
        Page::Checklists => {
            c.outline(&square(at, half * 0.8), 2.0, Theme::WHITE);
            let tick = [place(-0.45, 0.0), place(-0.1, 0.4), place(0.5, -0.45)];
            c.path(&tick, 2.5, Theme::GREEN);
        }
    }
}

/// The sign of a tab of the waypoint page.
pub(crate) fn tab(c: &mut Canvas<'_>, at: Point, half: f32, index: usize) {
    use super::act::Page;
    match index {
        0 => page(c, at, half, Page::Info),
        1 => {
            c.line(
                pt(at.x, at.y - half * 0.3),
                pt(at.x, at.y + half),
                2.5,
                Theme::WHITE,
            );
            for ring in [0.45_f32, 0.85] {
                c.arc(at, half * ring, [0.7, 1.7], 2.0, NAVAID);
                c.arc(at, half * ring, [-2.4, 1.7], 2.0, NAVAID);
            }
        }
        2 => c.placed(at, 0.6, |c| {
            c.line(
                pt(0.0, -half),
                pt(0.0, half),
                half * 0.7,
                Rgba8::rgb(150, 156, 162),
            );
            c.line(pt(0.0, -half * 0.7), pt(0.0, half * 0.7), 1.5, Theme::WHITE);
        }),
        3 => page(c, at, half, Page::Weather),
        _ => page(c, at, half, Page::Charts),
    }
}
