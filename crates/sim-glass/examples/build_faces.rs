//! Writes the faces a glass panel letters in.
//!
//! `cargo run -p sim-glass --example build_faces -- <directory with the B612 TTFs>`
//! writes `b612-bold.idtf` and `b612-regular.idtf` from the outlines there, and
//! `sim-flight.idtf` from the strokes drawn in [`flight`].

#[path = "build_faces/flight.rs"]
mod flight;

use std::error::Error;
use std::path::Path;

use indicate_instrument_glyphs::typeface::{
    FaceDef, GlyphDef, Kern, Shape, StrokeDef, encode_face, encoded_len,
};
use ttf_parser::{Face, GlyphId, OutlineBuilder};

/// Characters beyond ASCII that a page letters.
const BEYOND_ASCII: [char; 4] = ['°', '±', '²', '×'];
/// Lines each curve is flattened into.
const CURVE_LINES: u16 = 5;

type AnyError = Box<dyn Error>;

/// A character, its glyph, its advance and its contours in font units.
type Glyph = (char, GlyphId, u16, Vec<Vec<[i16; 2]>>);

fn main() -> Result<(), AnyError> {
    let source = std::env::args()
        .nth(1)
        .ok_or("name the directory that holds B612-Bold.ttf and B612-Regular.ttf")?;
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/faces");
    for (file, id) in [("B612-Bold", "b612-bold"), ("B612-Regular", "b612-regular")] {
        let ttf = std::fs::read(Path::new(&source).join(format!("{file}.ttf")))?;
        std::fs::write(target.join(format!("{id}.idtf")), outline_face(&ttf, id)?)?;
    }
    std::fs::write(target.join("sim-flight.idtf"), stroke_face()?)?;
    Ok(())
}

#[derive(Default)]
struct Contours {
    done: Vec<Vec<[i16; 2]>>,
    open: Vec<[f32; 2]>,
}

impl Contours {
    fn curve(&mut self, at: impl Fn(f32) -> [f32; 2]) {
        for step in 1..=CURVE_LINES {
            self.open.push(at(f32::from(step) / f32::from(CURVE_LINES)));
        }
    }

    fn pen(&self) -> [f32; 2] {
        self.open.last().copied().unwrap_or_default()
    }
}

impl OutlineBuilder for Contours {
    fn move_to(&mut self, x: f32, y: f32) {
        self.open = vec![[x, y]];
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.open.push([x, y]);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let [x0, y0] = self.pen();
        self.curve(|t| {
            let u = 1.0 - t;
            [
                u * u * x0 + 2.0 * u * t * x1 + t * t * x,
                u * u * y0 + 2.0 * u * t * y1 + t * t * y,
            ]
        });
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let [x0, y0] = self.pen();
        self.curve(|t| {
            let u = 1.0 - t;
            let (a, b, c, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
            [
                a * x0 + b * x1 + c * x2 + d * x,
                a * y0 + b * y1 + c * y2 + d * y,
            ]
        });
    }
    fn close(&mut self) {
        let mut contour: Vec<[i16; 2]> = self
            .open
            .drain(..)
            .map(|[x, y]| [x.round() as i16, y.round() as i16])
            .collect();
        contour.dedup();
        if contour.len() > 1 && contour.first() == contour.last() {
            contour.pop();
        }
        if contour.len() >= 3 {
            self.done.push(contour);
        }
    }
}

fn characters() -> Vec<char> {
    let mut characters: Vec<char> = (' '..='~').chain(BEYOND_ASCII).collect();
    characters.sort_unstable();
    characters
}

fn outline_face(ttf: &[u8], id: &str) -> Result<Vec<u8>, AnyError> {
    let face = Face::parse(ttf, 0)?;
    let characters = characters();
    let mut glyphs: Vec<Glyph> = Vec::new();
    for ch in &characters {
        let glyph = face
            .glyph_index(*ch)
            .ok_or_else(|| format!("no glyph for {ch}"))?;
        let mut contours = Contours::default();
        face.outline_glyph(glyph, &mut contours);
        let advance = face.glyph_hor_advance(glyph).ok_or("no advance")?;
        glyphs.push((*ch, glyph, advance, contours.done));
    }
    let borrowed: Vec<Vec<&[[i16; 2]]>> = glyphs
        .iter()
        .map(|(_, _, _, contours)| contours.iter().map(Vec::as_slice).collect())
        .collect();
    let defs: Vec<GlyphDef<'_>> = glyphs
        .iter()
        .zip(&borrowed)
        .map(|((ch, _, advance, _), contours)| GlyphDef {
            ch: *ch,
            alternate: 0,
            advance: *advance,
            shape: Shape::Outline(contours),
        })
        .collect();
    let kerning = kerning(
        &face,
        &glyphs
            .iter()
            .map(|(ch, id, ..)| (*ch, *id))
            .collect::<Vec<_>>(),
    );
    encode(&FaceDef {
        id,
        units_per_em: face.units_per_em(),
        cap_height: u16::try_from(face.capital_height().ok_or("no cap height")?)?,
        ascender: face.ascender(),
        descender: face.descender(),
        default_pen: 0,
        alternates: &[],
        glyphs: &defs,
        kerning: &kerning,
    })
}

fn kerning(face: &Face<'_>, glyphs: &[(char, GlyphId)]) -> Vec<Kern> {
    let Some(table) = face.tables().kern else {
        return Vec::new();
    };
    let mut pairs = Vec::new();
    for (left, left_id) in glyphs {
        for (right, right_id) in glyphs {
            let adjust: i16 = table
                .subtables
                .into_iter()
                .filter(|sub| sub.horizontal)
                .filter_map(|sub| sub.glyphs_kerning(*left_id, *right_id))
                .sum();
            if adjust != 0 {
                pairs.push(Kern {
                    left: *left,
                    right: *right,
                    adjust,
                });
            }
        }
    }
    pairs
}

fn stroke_face() -> Result<Vec<u8>, AnyError> {
    let drawn = flight::glyphs()?;
    let strokes: Vec<Vec<StrokeDef<'_>>> = drawn
        .iter()
        .map(|glyph| {
            glyph
                .strokes
                .iter()
                .map(|(start, segments)| StrokeDef {
                    start: *start,
                    segments,
                })
                .collect()
        })
        .collect();
    let defs: Vec<GlyphDef<'_>> = drawn
        .iter()
        .zip(&strokes)
        .map(|(glyph, strokes)| GlyphDef {
            ch: glyph.ch,
            alternate: 0,
            advance: glyph.advance,
            shape: Shape::Stroke(strokes),
        })
        .collect();
    encode(&FaceDef {
        id: "sim-flight",
        units_per_em: flight::UNITS_PER_EM,
        cap_height: flight::CAP_HEIGHT,
        ascender: flight::CAP_HEIGHT as i16,
        descender: -flight::DESCENT,
        default_pen: flight::PEN,
        alternates: &[],
        glyphs: &defs,
        kerning: &[],
    })
}

fn encode(def: &FaceDef<'_>) -> Result<Vec<u8>, AnyError> {
    let mut bytes = vec![0; encoded_len(def)];
    let written = encode_face(def, &mut bytes)?;
    bytes.truncate(written);
    Ok(bytes)
}
