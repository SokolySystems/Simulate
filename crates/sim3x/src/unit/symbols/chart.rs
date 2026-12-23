//! What a chart marks airports, navaids and fixes with.

use std::f32::consts::{FRAC_PI_2, TAU};

use sim_glass::{Canvas, Point, Rgba8, Theme, polar, pt};

use sim3x_avionics::navdata::{
    AirportMark, NavDb, NavPoint, NavaidKind, NavaidMark, PointKind, Site, Surface, Usage,
};

use super::super::style::bold;
use super::{square, triangle};

/// Blue of an airport with a tower, and on a white ground of one with an instrument
/// approach.
const BLUE: Rgba8 = Rgba8::rgb(72, 118, 188);
/// Purple of an airport without a tower.
pub(super) const PURPLE: Rgba8 = Rgba8::rgb(158, 112, 180);
/// The same for what is finely drawn.
const LILAC: Rgba8 = Rgba8::rgb(202, 158, 224);
/// Brown of an airport for flight by sight, on a white ground.
const BROWN: Rgba8 = Rgba8::rgb(124, 92, 78);
/// Colour of a navaid.
pub(super) const NAVAID: Rgba8 = Rgba8::rgb(152, 216, 218);
/// Orange of a visual reporting point.
const ORANGE: Rgba8 = Rgba8::rgb(244, 146, 28);
/// The dark edge of a symbol.
const DARK: Rgba8 = Rgba8::rgb(32, 38, 38);
const GREY: Rgba8 = Rgba8::rgb(140, 146, 146);

/// What a symbol stands on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ground {
    /// Dark or coloured ground.
    Coloured,
    /// The white of a chart for flight by instruments.
    White,
}

impl Ground {
    /// What stands out from it: the white of a symbol on dark ground.
    pub(crate) const fn ink(self) -> Rgba8 {
        match self {
            Self::Coloured => Theme::WHITE,
            Self::White => Theme::BLACK,
        }
    }

    /// What sets a line in its ink off from what lies beneath.
    pub(crate) const fn edge(self) -> Rgba8 {
        match self {
            Self::Coloured => Theme::BLACK,
            Self::White => Theme::WHITE,
        }
    }

    /// A shade of it, for what is drawn in its ink.
    pub(crate) const fn shade(self) -> Rgba8 {
        match self {
            Self::Coloured => Theme::DARK_SHADE,
            Self::White => Theme::with_alpha(Theme::WHITE, 210),
        }
    }

    /// The plate that sets letters off from it.
    pub(crate) const fn plate(self) -> Rgba8 {
        match self {
            Self::Coloured => Theme::SHADE,
            Self::White => Theme::BLACK,
        }
    }
}

/// An airport. `half` is half the width of one with services; the others are smaller.
pub(crate) fn airport(
    c: &mut Canvas<'_>,
    at: Point,
    half: f32,
    mark: &AirportMark,
    ground: Ground,
) {
    let colour = match ground {
        Ground::Coloured if mark.point.towered => BLUE,
        Ground::Coloured => PURPLE,
        Ground::White if mark.instrument => BLUE,
        Ground::White => BROWN,
    };
    let runways = mark.site == Site::Land && !mark.usage.is_restricted();
    let soft = mark.surface == Surface::Soft;
    let served = runways && mark.serviced;
    let radius = half
        * match (served, soft) {
            (true, false) => 0.74,
            (true, true) => 0.64,
            _ => 0.6,
        };
    if served {
        let [wide, long] = [half * 0.34, half * if soft { 0.86 } else { 1.0 }];
        for [width, more] in [[wide + 2.4, 0.0], [wide, -1.2]] {
            let ink = if more < 0.0 { colour } else { DARK };
            for turn in [0.0, FRAC_PI_2] {
                let end = |side: f32| polar(at, side * (long + more - width / 2.0), turn);
                c.line(end(-1.0), end(1.0), width, ink);
            }
        }
    }
    if runways && soft {
        // The ground shows through the middle.
        c.ring(at, radius * 0.74, radius * 0.52 + 2.4, DARK);
        c.ring(at, radius * 0.74, radius * 0.52, colour);
        return;
    }
    if !served {
        c.disc(at, radius + 1.2, DARK);
    }
    c.disc(at, radius, colour);
    let letter = |c: &mut Canvas<'_>, text: &str| {
        c.text(at, bold(radius * 1.35, Theme::WHITE), text);
    };
    match mark.site {
        Site::Heliport => {
            c.disc(at, radius * 0.72, DARK);
            letter(c, "H");
        }
        Site::Water => anchor(c, at, radius * 0.72),
        Site::Land if mark.usage.is_restricted() => {
            if soft {
                c.disc(at, radius * 0.72, DARK);
            }
            letter(c, "R");
        }
        Site::Land if mark.surface == Surface::Hard => runway(c, at, radius),
        Site::Land => {}
    }
}

fn runway(c: &mut Canvas<'_>, at: Point, radius: f32) {
    let end = |side: f32| polar(at, side * radius * 0.62, 0.2);
    let ends = [end(-1.0), end(1.0)];
    c.path(&ends, radius * 0.24 + 1.6, DARK);
    c.path(&ends, radius * 0.24, Theme::WHITE);
}

fn anchor(c: &mut Canvas<'_>, at: Point, size: f32) {
    let place = |x: f32, y: f32| pt(at.x + x * size, at.y + y * size);
    c.line(place(0.0, -0.7), place(0.0, 0.8), 1.4, Theme::WHITE);
    c.line(place(-0.4, -0.35), place(0.4, -0.35), 1.4, Theme::WHITE);
    c.ring(place(0.0, -0.85), size * 0.16, 1.0, Theme::WHITE);
    let flukes = [place(-0.75, 0.2), place(-0.45, 0.7), place(0.0, 0.85)];
    c.path(&flukes, 1.4, Theme::WHITE);
    let flukes = [place(0.75, 0.2), place(0.45, 0.7), place(0.0, 0.85)];
    c.path(&flukes, 1.4, Theme::WHITE);
}

/// A navaid, `half` its size.
pub(crate) fn navaid(c: &mut Canvas<'_>, at: Point, half: f32, kind: NavaidKind, ground: Ground) {
    let white = ground == Ground::White;
    let body = if white { Theme::WHITE } else { NAVAID };
    let hexagon = |size: f32| -> [Point; 6] {
        [30.0_f32, 90.0, 150.0, 210.0, 270.0, 330.0].map(|deg| polar(at, size, deg.to_radians()))
    };
    let lobes = |size: f32| -> [Point; 8] {
        [
            (-0.64, -0.88),
            (-0.4, -0.78),
            (0.4, -0.78),
            (0.64, -0.88),
            (1.0, -0.3),
            (0.42, 0.88),
            (-0.42, 0.88),
            (-1.0, -0.3),
        ]
        .map(|(x, y)| pt(at.x + x * size, at.y + y * size))
    };
    match kind {
        NavaidKind::Ndb => return beacon(c, at, half, ground),
        NavaidKind::Vor => {
            c.edged_polygon(&hexagon(half * 0.8), body, 1.4, DARK);
            c.polygon(&hexagon(half * 0.44), DARK);
        }
        NavaidKind::VorDme => {
            let [wide, tall] = [half * 0.9, half * 0.7];
            c.edged_polygon(&block(at, wide, tall), body, 1.4, DARK);
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let place = |across: f32, down: f32| pt(at.x + x * across, at.y + y * down);
                let corner = [
                    place(wide * 0.42, tall * 0.68),
                    place(wide * 0.72, tall * 0.68),
                    place(wide * 0.72, tall * 0.3),
                ];
                c.path(&corner, 1.1, DARK);
            }
            c.polygon(&hexagon(half * 0.44), DARK);
        }
        NavaidKind::Dme => {
            c.outline(&square(at, half * 0.66), 3.6, DARK);
            c.outline(&square(at, half * 0.66), 1.6, body);
            c.polygon(&square(at, half * 0.2), DARK);
            c.polygon(&square(at, half * 0.09), body);
            return;
        }
        NavaidKind::Vortac => {
            let inside = if white { DARK } else { body };
            c.edged_polygon(&lobes(half), inside, 1.4, DARK);
            if white {
                c.polygon(&hexagon(half * 0.56), Theme::WHITE);
            }
            c.polygon(&hexagon(half * if white { 0.26 } else { 0.42 }), DARK);
        }
        NavaidKind::Tacan => {
            c.edged_polygon(&lobes(half), body, 1.4, DARK);
            c.polygon(&lobes(half * if white { 0.3 } else { 0.58 }), DARK);
        }
    }
    if !white {
        c.disc(at, half * 0.18, body);
    }
}

fn block(at: Point, wide: f32, tall: f32) -> [Point; 4] {
    [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .map(|(x, y)| pt(at.x + x * wide, at.y + y * tall))
}

/// A beacon: rings of dots that thin out from its middle.
fn beacon(c: &mut Canvas<'_>, at: Point, half: f32, ground: Ground) {
    let ink = if ground == Ground::White {
        BROWN
    } else {
        c.disc(at, half, DARK);
        LILAC
    };
    // Smaller dots than this fade into the ground.
    let dot = (half * 0.075).max(0.85);
    for (count, radius) in [(6_u8, 0.38_f32), (12, 0.6), (18, 0.84)] {
        for step in 0..count {
            let turn = (f32::from(step) + 0.5) * TAU / f32::from(count);
            c.disc(polar(at, half * radius, turn), dot, ink);
        }
    }
    c.ring(at, half * 0.13, half * 0.1, ink);
}

/// A fix, a reporting point, a stored waypoint or a place, `half` its size.
pub(crate) fn place(c: &mut Canvas<'_>, at: Point, half: f32, point: &NavPoint, ground: Ground) {
    match point.kind {
        PointKind::VisualPoint => {
            for step in 0..7_u8 {
                let from = f32::from(step) * TAU / 7.0 - 0.22;
                c.arc(at, half * 0.86, [from, 0.44], 1.8, ORANGE);
            }
            c.polygon(&triangle(at, half * 0.6), ORANGE);
        }
        PointKind::User => super::super::user_symbols::draw(c, at, half, point.symbol),
        PointKind::City => {
            c.disc(at, half * 0.5, Theme::BLACK);
            c.disc(at, half * 0.36, Theme::WHITE);
        }
        PointKind::Centre | PointKind::FlightService => {
            c.outline(&square(at, half * 0.8), 2.0, NAVAID);
        }
        _ => {
            let flat = [(0.0, -0.48), (0.78, 0.42), (-0.78, 0.42)]
                .map(|(x, y)| pt(at.x + x * half, at.y + y * half));
            let body = if ground == Ground::White {
                GREY
            } else {
                NAVAID
            };
            c.edged_polygon(&flat, body, 1.2, DARK);
        }
    }
}

/// How far from a point its mark in the database can be, nautical miles.
const SAME_NM: f64 = 0.02;

/// Draws what the database knows of `point`, `half` its size.
pub(crate) fn known(
    c: &mut Canvas<'_>,
    db: &dyn NavDb,
    (at, half): (Point, f32),
    point: &NavPoint,
    ground: Ground,
) {
    /// More than stand at one place.
    const TOGETHER: usize = 8;
    let corners = [225.0, 45.0].map(|course| point.at.moved(course, SAME_NM));
    let same =
        |other: &NavPoint| other.ident == point.ident && other.at.distance_nm(point.at) < SAME_NM;
    match point.kind {
        PointKind::Airport => {
            let marks = db.airport_marks(corners, TOGETHER);
            let mark = marks.into_iter().find(|mark| same(&mark.point));
            airport(c, at, half, &mark.unwrap_or_else(|| unknown(point)), ground);
        }
        PointKind::Vor | PointKind::Ndb => {
            let marks = db.navaid_marks(corners, TOGETHER);
            let mark = marks.into_iter().find(|mark| same(&mark.point));
            let kind = mark.unwrap_or_else(|| NavaidMark::of(point.clone())).kind;
            navaid(c, at, half * 0.8, kind, ground);
        }
        _ => place(c, at, half * 0.8, point, ground),
    }
}

/// The mark of an airport of which only its point is known.
pub(super) fn unknown(point: &NavPoint) -> AirportMark {
    AirportMark {
        point: point.clone(),
        site: Site::Land,
        surface: Surface::Unknown,
        serviced: false,
        usage: Usage::Unknown,
        instrument: false,
    }
}
