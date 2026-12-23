//! Keeps shapes within the coordinates a scene can hold.
//!
//! A map draws a route or an airspace wherever it goes, which at a close range is far
//! outside the picture. A scene refuses a coordinate beyond its limit, and one refused
//! command loses the whole picture, so shapes are cut off some way outside it.

use crate::{Point, polar, pt};

/// Shapes are cut off this far from where they are drawn from, across and along; several
/// times the largest display, and well within a scene's limit when a frame shifts them.
pub(super) const REACH: f32 = 8_000.0;
/// Corners a circle that is cut off has.
const ROUND: u8 = 120;

/// One side of the square that shapes are cut off at.
#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

const SIDES: [Side; 4] = [Side::Left, Side::Right, Side::Top, Side::Bottom];

impl Side {
    /// How far inside this side `p` is.
    fn inside(self, p: Point) -> f32 {
        match self {
            Self::Left => p.x + REACH,
            Self::Right => REACH - p.x,
            Self::Top => p.y + REACH,
            Self::Bottom => REACH - p.y,
        }
    }
}

/// Whether the canvas can take `p` as it is.
pub(super) fn reaches(p: Point) -> bool {
    p.x.abs() <= REACH && p.y.abs() <= REACH
}

/// Where `from` to `to` is `a` inside a side at its start and `b` at its end, the place
/// it crosses that side.
fn crossing(from: Point, to: Point, a: f32, b: f32) -> Point {
    let part = a / (a - b);
    pt(
        from.x + (to.x - from.x) * part,
        from.y + (to.y - from.y) * part,
    )
}

/// The part of a line within reach.
pub(super) fn line(mut from: Point, mut to: Point) -> Option<[Point; 2]> {
    if !(finite(from) && finite(to)) {
        return None;
    }
    for side in SIDES {
        let (a, b) = (side.inside(from), side.inside(to));
        match (a >= 0.0, b >= 0.0) {
            (true, true) => {}
            (true, false) => to = crossing(from, to, a, b),
            (false, true) => from = crossing(from, to, a, b),
            (false, false) => return None,
        }
    }
    Some([from, to])
}

/// The parts of a chain of lines within reach.
pub(super) fn path(points: &[Point]) -> Vec<Vec<Point>> {
    let mut parts: Vec<Vec<Point>> = Vec::new();
    for (from, to) in points.iter().zip(points.iter().skip(1)) {
        let Some([a, b]) = line(*from, *to) else {
            continue;
        };
        match parts.last_mut() {
            Some(part) if part.last() == Some(&a) => part.push(b),
            _ => parts.push(vec![a, b]),
        }
    }
    parts
}

/// The part of a polygon within reach. Where it was cut off its edge runs along the
/// square, outside the picture.
pub(super) fn polygon(points: &[Point]) -> Vec<Point> {
    let mut kept: Vec<Point> = points.iter().copied().filter(|p| finite(*p)).collect();
    for side in SIDES {
        let mut cut = Vec::with_capacity(kept.len() + 4);
        let before = kept.last().copied();
        for (from, to) in before.iter().chain(&kept).zip(&kept) {
            let (a, b) = (side.inside(*from), side.inside(*to));
            if (a >= 0.0) != (b >= 0.0) {
                cut.push(crossing(*from, *to, a, b));
            }
            if b >= 0.0 {
                cut.push(*to);
            }
        }
        kept = cut;
    }
    kept
}

/// The corners of a circle too large or too far away to draw as one.
pub(super) fn far_circle(centre: Point, radius: f32) -> Option<Vec<Point>> {
    if reaches(pt(centre.x.abs() + radius, centre.y.abs() + radius)) {
        return None;
    }
    let corner = |step| {
        polar(
            centre,
            radius,
            f32::from(step) / f32::from(ROUND) * std::f32::consts::TAU,
        )
    };
    Some((0..=ROUND).map(corner).collect())
}

fn finite(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}
