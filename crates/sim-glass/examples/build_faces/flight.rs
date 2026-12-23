//! The flight instrument face: capitals and numerals of one stroke width with rounded
//! corners, drawn on a grid six units high. A small letter is its capital at the size of
//! a unit beside a value.

use std::error::Error;

use indicate_instrument_glyphs::typeface::Seg;

/// Font units of one grid unit.
const GRID: f32 = 100.0;
/// Font units per em.
pub const UNITS_PER_EM: u16 = 900;
/// Cap height, font units: the grid's height and the pen's.
pub const CAP_HEIGHT: u16 = 680;
/// How far a comma hangs, font units.
pub const DESCENT: i16 = 160;
/// Pen width, font units.
pub const PEN: u16 = 92;
/// Half the pen: the grid's origin inside the glyph's box.
const BEARING: f32 = 46.0;
/// Space on each side of a glyph beyond its pen, font units.
const SIDE: f32 = 52.0;
/// Size of a small letter against its capital.
const SMALL: f32 = 0.68;
/// Lines a rounded corner is flattened into.
const CORNER_LINES: u8 = 4;

/// `character width | stroke | stroke`: a stroke is grid points joined by lines, `r<n>`
/// before them rounds their corners by `n`, and `z` after them closes it.
const DRAWN: &str = "\
0 3.7 | r1.3 0,0 3.7,0 3.7,6 0,6 z
1 2.2 | 0.2,4.9 1.5,6 1.5,0 | 0.2,0 2.8,0
2 3.7 | r1.3 0,4.7 0,6 3.7,6 3.7,3.4 0,1.4 0,0 | 0,0 3.7,0
3 3.7 | r1.3 0,4.9 0,6 3.6,6 3.6,3.15 1.3,3.15 | r1.3 1.3,3.15 3.7,3.15 3.7,0 0,0 0,1.1
4 3.8 | 2.8,0 2.8,6 0,1.7 3.8,1.7
5 3.7 | r1.3 3.4,6 0.2,6 0.1,3.5 3.7,3.8 3.7,0 0,0 0,1.0
6 3.7 | r1.3 3.4,5.2 3.4,6 0,6 0,0 3.7,0 3.7,3.5 0,3.5 0,2.4
7 3.6 | 0,6 3.6,6 1.3,0
8 3.7 | r1.2 0.1,3.15 0.1,6 3.6,6 3.6,3.15 z | r1.3 0,0 3.7,0 3.7,3.15 0,3.15 z
9 3.7 | r1.3 0.3,0.8 0.3,0 3.7,0 3.7,6 0,6 0,2.5 3.7,2.5 3.7,3.6
A 3.9 | r1.0 0,0 0,4.2 1.1,6 2.8,6 3.9,4.2 3.9,0 | 0,2.3 3.9,2.3
B 3.7 | r1.2 0,3.15 3.5,3.15 3.5,6 0,6 0,0 3.7,0 3.7,3.15 2.4,3.15
C 3.7 | r1.3 3.7,4.7 3.7,6 0,6 0,0 3.7,0 3.7,1.3
D 3.8 | r1.6 0,0 0,6 | r1.6 0,6 3.8,6 3.8,0 0,0
E 3.4 | 3.4,6 0,6 0,0 3.4,0 | 0,3.1 2.8,3.1
F 3.4 | 3.4,6 0,6 0,0 | 0,3.0 2.8,3.0
G 3.8 | r1.3 3.8,4.7 3.8,6 0,6 0,0 3.8,0 3.8,2.8 2.2,2.8
H 3.8 | 0,0 0,6 | 3.8,0 3.8,6 | 0,3.1 3.8,3.1
I 1.8 | 0,6 1.8,6 | 0,0 1.8,0 | 0.9,0 0.9,6
J 3.3 | r1.3 3.3,6 3.3,0 0,0 0,1.6
K 3.7 | 0,0 0,6 | 3.6,6 0,2.7 | 1.2,3.7 3.7,0
L 3.3 | 0,6 0,0 3.3,0
M 4.4 | 0,0 0,6 2.2,2.6 4.4,6 4.4,0
N 3.9 | 0,0 0,6 3.9,0 3.9,6
O 4.0 | r1.4 0,0 4,0 4,6 0,6 z
P 3.7 | r1.3 0,0 0,6 3.7,6 3.7,2.7 0,2.7
Q 4.0 | r1.4 0,0 4,0 4,6 0,6 z | 2.4,1.6 4.3,-0.5
R 3.7 | r1.3 0,0 0,6 3.7,6 3.7,2.8 0,2.8 | 2.0,2.8 3.8,0
S 3.7 | r1.25 3.6,4.9 3.6,6 0.1,6 0.1,3.2 3.7,3.0 3.7,0 0,0 0,1.1
T 3.8 | 0,6 3.8,6 | 1.9,6 1.9,0
U 3.8 | r1.4 0,6 0,0 3.8,0 3.8,6
V 4.0 | 0,6 2,0 4,6
W 5.0 | 0,6 1.2,0 2.5,4.2 3.8,0 5,6
X 3.9 | 0,0 3.9,6 | 0,6 3.9,0
Y 4.0 | 0,6 2,2.9 4,6 | 2,2.9 2,0
Z 3.7 | 0,6 3.7,6 0,0 3.7,0
- 2.8 | 0.2,3 2.6,3
+ 3.2 | 0,3 3.2,3 | 1.6,4.6 1.6,1.4
/ 2.8 | 0,-0.4 2.8,6.4
. 0.3 | 0.15,0 0.15,0.12
, 0.5 | 0.4,0.1 0.05,-1.0
: 0.3 | 0.15,1.3 0.15,1.42 | 0.15,4.2 0.15,4.32
% 4.2 | 0.3,0 3.9,6 | r0.7 0,4.2 1.5,4.2 1.5,6 0,6 z | r0.7 2.7,0 4.2,0 4.2,1.8 2.7,1.8 z
( 1.4 | r1.3 1.4,6.4 0,5.0 0,1.0 1.4,-0.4
) 1.4 | r1.3 0,6.4 1.4,5.0 1.4,1.0 0,-0.4
_ 3.4 | 0,0 3.4,0
= 3.0 | 0,2 3,2 | 0,4 3,4
' 0.3 | 0.15,6 0.15,4.4
\" 1.5 | 0.15,6 0.15,4.4 | 1.3,6 1.3,4.4
! 0.3 | 0.15,6 0.15,2 | 0.15,0 0.15,0.12
? 3.4 | r1.3 0,4.8 0,6 3.4,6 3.4,3.4 1.6,3.0 1.6,1.8 | 1.6,0 1.6,0.12
< 2.8 | 2.8,5.4 0,3 2.8,0.6
> 2.8 | 0,5.4 2.8,3 0,0.6
# 4.0 | 1,0 1.5,6 | 2.6,0 3.1,6 | 0,2 4,2 | 0,4 4,4
& 4.0 | r1.0 4,0 0.6,4.6 0.6,6 2.8,6 2.8,4.4 0,2.4 0,0 2.6,0 4,2.4
* 2.8 | 1.4,5.6 1.4,2.6 | 0.1,4.9 2.7,3.3 | 0.1,3.3 2.7,4.9
° 1.5 | r0.74 0,4.5 1.5,4.5 1.5,6 0,6 z";

/// One stroke: where the pen starts and the lines it draws.
pub type Stroke = ([i16; 2], Vec<Seg>);

/// One drawn glyph.
pub struct Drawn {
    /// The character.
    pub ch: char,
    /// Advance, font units.
    pub advance: u16,
    /// The strokes.
    pub strokes: Vec<Stroke>,
}

struct Path {
    points: Vec<[f32; 2]>,
    radius: f32,
    closed: bool,
}

/// Every glyph, in code point order.
pub fn glyphs() -> Result<Vec<Drawn>, Box<dyn Error>> {
    let mut drawn = vec![Drawn {
        ch: ' ',
        advance: 300,
        strokes: Vec::new(),
    }];
    for line in DRAWN.lines() {
        let mut parts = line.split('|');
        let mut head = parts.next().ok_or("an empty line")?.split_whitespace();
        let ch = head
            .next()
            .and_then(|c| c.chars().next())
            .ok_or("no character")?;
        let width: f32 = head.next().ok_or("no width")?.parse()?;
        let paths = parts.map(path).collect::<Result<Vec<_>, _>>()?;
        drawn.push(glyph(ch, width, &paths, 1.0));
        if ch.is_ascii_uppercase() {
            drawn.push(glyph(ch.to_ascii_lowercase(), width, &paths, SMALL));
        }
    }
    drawn.sort_by_key(|glyph| glyph.ch);
    Ok(drawn)
}

fn path(text: &str) -> Result<Path, Box<dyn Error>> {
    let mut path = Path {
        points: Vec::new(),
        radius: 0.0,
        closed: false,
    };
    for word in text.split_whitespace() {
        if word == "z" {
            path.closed = true;
        } else if let Some(radius) = word.strip_prefix('r') {
            path.radius = radius.parse()?;
        } else {
            let (x, y) = word.split_once(',').ok_or("a point is x,y")?;
            path.points.push([x.parse()?, y.parse()?]);
        }
    }
    Ok(path)
}

fn glyph(ch: char, width: f32, paths: &[Path], scale: f32) -> Drawn {
    let place = |[x, y]: [f32; 2]| {
        [
            (SIDE + BEARING + x * GRID * scale).round() as i16,
            (BEARING + y * (f32::from(CAP_HEIGHT) - f32::from(PEN)) / 6.0 * scale).round() as i16,
        ]
    };
    let strokes = paths
        .iter()
        .filter_map(|path| {
            let mut points = rounded(path).into_iter().map(place).collect::<Vec<_>>();
            points.dedup();
            let start = *points.first()?;
            let lines = points.into_iter().skip(1).map(Seg::Line).collect();
            Some((start, lines))
        })
        .collect();
    Drawn {
        ch,
        advance: (2.0 * (SIDE + BEARING) + width * GRID * scale).round() as u16,
        strokes,
    }
}

/// The path with each corner between two lines cut to an arc.
fn rounded(path: &Path) -> Vec<[f32; 2]> {
    let count = path.points.len();
    let at = |index: usize| path.points.get(index % count).copied().unwrap_or_default();
    let corners = if path.closed { 0..count } else { 1..count - 1 };
    let mut out = Vec::new();
    if !path.closed {
        out.push(at(0));
    }
    for index in corners {
        out.extend(corner(
            at(index + count - 1),
            at(index),
            at(index + 1),
            path.radius,
        ));
    }
    if path.closed {
        out.extend(out.first().copied());
    } else {
        out.push(at(count - 1));
    }
    out
}

fn corner(before: [f32; 2], corner: [f32; 2], after: [f32; 2], radius: f32) -> Vec<[f32; 2]> {
    if radius <= 0.0 {
        return vec![corner];
    }
    let toward = |to: [f32; 2]| {
        let (dx, dy) = (to[0] - corner[0], to[1] - corner[1]);
        let length = dx.hypot(dy);
        let cut = radius.min(length / 2.0);
        [corner[0] + dx / length * cut, corner[1] + dy / length * cut]
    };
    let (from, to) = (toward(before), toward(after));
    (0..=CORNER_LINES)
        .map(|step| {
            // A conic that bulges like a circle's quarter.
            let t = f32::from(step) / f32::from(CORNER_LINES);
            let u = 1.0 - t;
            let weight = std::f32::consts::FRAC_1_SQRT_2;
            let (a, b, c) = (u * u, 2.0 * u * t * weight, t * t);
            let sum = a + b + c;
            [
                (a * from[0] + b * corner[0] + c * to[0]) / sum,
                (a * from[1] + b * corner[1] + c * to[1]) / sum,
            ]
        })
        .collect()
}
