//! Map symbols.

use sim_glass::{Canvas, Point, Rgba8, Theme, polar, pt};

use sim3x_avionics::navdata::{NavPoint, PointKind};

use super::style::bold;

/// Blue of airports with a tower.
const TOWERED: Rgba8 = Rgba8::rgb(74, 130, 240);
/// Magenta of airports without one.
const UNTOWERED: Rgba8 = Rgba8::rgb(208, 64, 208);
/// Colour of a navaid.
const NAVAID: Rgba8 = Rgba8::rgb(80, 210, 226);

/// Draws what `point` is, `half` its size.
pub(crate) fn point(c: &mut Canvas<'_>, at: Point, half: f32, point: &NavPoint) {
    match point.kind {
        PointKind::Airport | PointKind::Runway => airport(c, at, half, point),
        PointKind::Vor => {
            let corners: [Point; 6] = [30.0_f32, 90.0, 150.0, 210.0, 270.0, 330.0]
                .map(|deg| polar(at, half, deg.to_radians()));
            c.outline(&corners, 4.0, Theme::BLACK);
            c.outline(&corners, 2.0, NAVAID);
            c.disc(at, half * 0.25, NAVAID);
        }
        PointKind::Ndb => {
            c.disc(at, half * 0.35, UNTOWERED);
            c.ring(at, half * 0.65, 1.5, UNTOWERED);
            c.ring(at, half, 1.5, UNTOWERED);
        }
        PointKind::Fix => {
            let corners = triangle(at, half);
            c.edged_polygon(&corners, NAVAID, 1.0, Theme::BLACK);
        }
        PointKind::VisualPoint => {
            let corners = triangle(at, half);
            c.outline(&corners, 2.0, UNTOWERED);
        }
        PointKind::User => {
            c.edged_polygon(&square(at, half * 0.8), Theme::WHITE, 1.0, Theme::BLACK);
            c.text(at, bold(half, Theme::BLACK), "U");
        }
        PointKind::City => {
            c.disc(at, half * 0.5, Theme::BLACK);
            c.disc(at, half * 0.36, Theme::WHITE);
        }
        PointKind::Centre | PointKind::FlightService => {
            c.outline(&square(at, half * 0.8), 2.0, NAVAID);
        }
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

/// An airport: blue with a tower, magenta without, ticked when it has fuel or services.
fn airport(c: &mut Canvas<'_>, at: Point, half: f32, point: &NavPoint) {
    let colour = if point.towered { TOWERED } else { UNTOWERED };
    c.disc(at, half * 0.86, Theme::BLACK);
    c.disc(at, half * 0.74, colour);
    let long = point.longest_runway_ft.unwrap_or(0.0);
    if long >= 3_000.0 {
        for deg in [0.0_f32, 90.0, 180.0, 270.0] {
            let angle = deg.to_radians();
            c.line(
                polar(at, half * 0.7, angle),
                polar(at, half * 1.05, angle),
                2.5,
                colour,
            );
        }
        c.placed(at, 0.7, |c| {
            c.line(
                pt(0.0, -half * 0.5),
                pt(0.0, half * 0.5),
                half * 0.28,
                Theme::WHITE,
            );
        });
    } else {
        c.disc(at, half * 0.42, Theme::BLACK);
    }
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
            c.disc(at, half * 0.95, UNTOWERED);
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
