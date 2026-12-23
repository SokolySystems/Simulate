//! The triangles of letters, kept from one frame to the next.
//!
//! Cutting an outline into triangles takes far longer than placing them, and a screen
//! letters the same few glyphs at the same few sizes in every frame.

use std::collections::HashMap;

use indicate_instrument_glyphs::typeface::{
    Face, FaceTable, PlacedGlyph, Triangle, TypefaceError, tessellate_glyph,
};

#[cfg(test)]
mod tests;

/// Glyphs kept before all are let go of. A screen has some hundreds; one whose letters
/// grow and shrink all the time would add without end.
const MOST: usize = 4_096;

/// The triangles of the glyphs a screen has lettered, all in the faces of one table.
#[derive(Debug, Default)]
pub struct GlyphCache {
    glyphs: HashMap<Key, Vec<Triangle>>,
}

/// What a glyph's triangles depend on, besides the table of faces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Key {
    slot: u8,
    ch: char,
    size: u32,
    tolerance: u32,
}

/// The faces a scene is lettered in, with the letters cut before.
pub(super) struct Lettering<'a, 'f> {
    pub(super) faces: &'a FaceTable<'f>,
    pub(super) cache: &'a mut GlyphCache,
}

impl Lettering<'_, '_> {
    /// Gives `sink` the triangles of `text` in the face of `slot`, with the run's pen
    /// origin at (0, 0).
    pub(super) fn cut(
        &mut self,
        slot: u8,
        (size, text): (f32, &str),
        tolerance: f32,
        mut sink: impl FnMut(Triangle),
    ) -> Result<(), TypefaceError> {
        let face: Face<'_> = self.faces.face(slot);
        let mut failure = Ok(());
        face.layout(size, text, |placed| {
            if failure.is_ok() {
                let key = Key {
                    slot,
                    ch: placed.ch,
                    size: size.to_bits(),
                    tolerance: tolerance.to_bits(),
                };
                failure = self.cache.glyph(key, placed, tolerance).map(|triangles| {
                    let [x, y] = placed.xform.origin;
                    for triangle in triangles {
                        sink(triangle.map(|[px, py]| [x + px, y + py]));
                    }
                });
            }
        })?;
        failure
    }
}

impl GlyphCache {
    /// The triangles of `placed` around its own pen origin.
    fn glyph(
        &mut self,
        key: Key,
        placed: &PlacedGlyph<'_>,
        tolerance: f32,
    ) -> Result<&[Triangle], TypefaceError> {
        if self.glyphs.len() >= MOST && !self.glyphs.contains_key(&key) {
            self.glyphs.clear();
        }
        match self.glyphs.entry(key) {
            std::collections::hash_map::Entry::Occupied(known) => Ok(known.into_mut()),
            std::collections::hash_map::Entry::Vacant(new) => {
                let mut own = *placed;
                own.xform.origin = [0.0; 2];
                let mut triangles = Vec::new();
                tessellate_glyph(&own, tolerance, &mut |triangle| triangles.push(triangle))?;
                Ok(new.insert(triangles))
            }
        }
    }
}
