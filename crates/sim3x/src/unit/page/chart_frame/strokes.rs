//! Lines that mean something by their pattern: dashes, blocks and teeth.
//!
//! A pattern runs on through the corners of its line. An outline has hundreds of short
//! sides, and one that began anew at each of them would be drawn solid.

use sim_glass::{Canvas, Point, Rect, Rgba8, pt};

use super::super::super::painter::SCREEN;

/// Points of one chain of teeth, fewer than a scene's longest line.
const CHAIN_POINTS: usize = 480;

/// A pattern along a line, pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Pattern {
    /// Length of what is drawn.
    pub(crate) mark: f32,
    /// From the start of one mark to the start of the next.
    pub(crate) step: f32,
}

impl Pattern {
    /// Dashes, as most dashed lines have them.
    pub(crate) const DASHES: Self = Self {
        mark: 9.0,
        step: 16.2,
    };
    /// Dots.
    const DOTS: Self = Self {
        mark: 3.6,
        step: 6.6,
    };
}

/// A side of a line: where it starts, its direction, its length and how far along the
/// line it starts.
#[derive(Debug, Clone, Copy)]
struct Side {
    from: Point,
    along: [f32; 2],
    length: f32,
    gone: f32,
}

impl Side {
    fn at(&self, distance: f32) -> Point {
        let [x, y] = self.along;
        let on = distance - self.gone;
        pt(self.from.x + x * on, self.from.y + y * on)
    }

    /// The part of it in `window`, as distances along the whole line. A ring of the
    /// aircraft's reach may be far larger than the screen.
    fn seen(&self, window: Rect) -> Option<[f32; 2]> {
        let [x, y] = self.along;
        let span = [x * self.length, y * self.length];
        let shares = seen(self.from, span, window)?;
        Some(shares.map(|share| self.gone + share * self.length))
    }
}

fn sides(points: &[Point]) -> impl Iterator<Item = Side> + '_ {
    let pairs = points.iter().zip(points.iter().skip(1));
    pairs
        .scan(0.0_f32, |gone, (a, b)| {
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let length = dx.hypot(dy);
            let side = Side {
                from: *a,
                along: [dx / length, dy / length],
                length,
                gone: *gone,
            };
            *gone += length;
            Some(side)
        })
        .filter(|side| side.length > 0.0)
}

/// Draws a chain of lines in dashes.
pub(crate) fn dashed(c: &mut Canvas<'_>, points: &[Point], width: f32, colour: Rgba8) {
    patterned(c, SCREEN, points, Pattern::DASHES, width, colour);
}

/// Draws a chain of lines in dots.
pub(crate) fn dotted(c: &mut Canvas<'_>, points: &[Point], width: f32, colour: Rgba8) {
    patterned(c, SCREEN, points, Pattern::DOTS, width, colour);
}

/// Draws what shows in `window` of a chain of lines in `pattern`. A line's ends stand out by
/// half its width, which a mark leaves room for.
pub(crate) fn patterned(
    c: &mut Canvas<'_>,
    window: Rect,
    points: &[Point],
    pattern: Pattern,
    width: f32,
    colour: Rgba8,
) {
    let Pattern { mark, step } = pattern;
    for side in sides(points) {
        let Some([enters, leaves]) = side.seen(window) else {
            continue;
        };
        let first = (enters / step).floor() as u32;
        let last = (leaves / step).ceil() as u32;
        for number in first..last {
            let start = number as f32 * step + width / 2.0;
            let end = start + (mark - width).max(0.1);
            let (from, to) = (start.max(enters), end.min(leaves));
            if from < to {
                c.line(side.at(from), side.at(to), width, colour);
            }
        }
    }
}

/// Draws what shows in `window` of the closed line `outline`, with teeth on its inner side.
pub(crate) fn toothed(
    c: &mut Canvas<'_>,
    window: Rect,
    outline: &[Point],
    width: f32,
    colour: Rgba8,
) {
    const APART: f32 = 7.0;
    const TOOTH: f32 = 5.0;
    let inward = if clockwise(outline) { TOOTH } else { -TOOTH };
    let mut chain: Vec<Point> = Vec::new();
    for side in sides(outline) {
        let Some([enters, leaves]) = side.seen(window) else {
            c.path(&std::mem::take(&mut chain), width, colour);
            continue;
        };
        let [x, y] = side.along;
        chain.push(side.at(enters));
        let first = (enters / APART).ceil() as u32;
        let last = (leaves / APART).floor() as u32;
        for number in first..=last {
            let foot = side.at(number as f32 * APART);
            let tip = pt(foot.x - y * inward, foot.y + x * inward);
            chain.extend([foot, tip, foot]);
            if chain.len() > CHAIN_POINTS {
                c.path(&std::mem::take(&mut chain), width, colour);
                chain.push(foot);
            }
        }
        chain.push(side.at(leaves));
    }
    c.path(&chain, width, colour);
}

/// Draws what shows in `window` of a chain of lines as blocks that stand across it.
pub(crate) fn blocks(c: &mut Canvas<'_>, window: Rect, points: &[Point], colour: Rgba8) {
    const APART: f32 = 6.5;
    const WIDE: f32 = 3.0;
    const HALF: f32 = 1.8;
    for side in sides(points) {
        let Some([enters, leaves]) = side.seen(window) else {
            continue;
        };
        let [x, y] = side.along;
        let first = (enters / APART).ceil() as u32;
        let last = (leaves / APART).floor() as u32;
        for number in first..=last {
            let at = side.at(number as f32 * APART);
            let end = |half: f32| pt(at.x - y * half, at.y + x * half);
            c.line(end(HALF), end(-HALF), WIDE, colour);
        }
    }
}

/// Whether a closed line runs clockwise on the screen, where y grows downward.
fn clockwise(outline: &[Point]) -> bool {
    let next = outline.iter().cycle().skip(1);
    let doubled: f32 = outline
        .iter()
        .zip(next)
        .map(|(a, b)| a.x * b.y - b.x * a.y)
        .sum();
    doubled > 0.0
}

/// Which part of the line from `a` along `along` lies in `rect`, as shares of its length.
fn seen(a: Point, along: [f32; 2], rect: Rect) -> Option<[f32; 2]> {
    let [dx, dy] = along;
    let sides = [
        (-dx, a.x - rect.x),
        (dx, rect.right() - a.x),
        (-dy, a.y - rect.y),
        (dy, rect.bottom() - a.y),
    ];
    let (mut enters, mut leaves) = (0.0_f32, 1.0_f32);
    for (towards, room) in sides {
        if towards == 0.0 {
            if room < 0.0 {
                return None;
            }
        } else if towards < 0.0 {
            enters = enters.max(room / towards);
        } else {
            leaves = leaves.min(room / towards);
        }
    }
    (enters < leaves).then_some([enters, leaves])
}
