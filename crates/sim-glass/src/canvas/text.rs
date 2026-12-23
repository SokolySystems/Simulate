//! Lettering: where a run sits, what it is made of, and the claim a numeral carries.

use indicate_instrument_scene::{Anchor, HAlign, Rgba8, VAlign};
use indicate_instrument_state::GroupId;

use super::Canvas;
use crate::{FaceId, GlassError, Point};

/// Which part of a run its point names, across.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
    /// The left end.
    Left,
    /// The middle.
    #[default]
    Centre,
    /// The right end.
    Right,
}

/// How a run is lettered. The point a run is drawn at is on its middle line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Text {
    /// The face.
    pub face: FaceId,
    /// The cap height, pixels.
    pub size: f32,
    /// The colour.
    pub colour: Rgba8,
    /// Which part of the run its point names.
    pub align: Align,
    /// The state group a numeral reports. A panel that is held to Indicate's provenance
    /// rules claims every numeral; a page's text claims nothing.
    pub group: Option<GroupId>,
}

impl Text {
    /// Centred lettering of `face` at the cap height `size`.
    #[must_use]
    pub const fn new(face: FaceId, size: f32, colour: Rgba8) -> Self {
        Self {
            face,
            size,
            colour,
            align: Align::Centre,
            group: None,
        }
    }

    /// The same lettering, its point naming the run's left end.
    #[must_use]
    pub const fn left(self) -> Self {
        Self {
            align: Align::Left,
            ..self
        }
    }

    /// The same lettering, its point naming the run's right end.
    #[must_use]
    pub const fn right(self) -> Self {
        Self {
            align: Align::Right,
            ..self
        }
    }

    /// The same lettering claimed for `group`.
    #[must_use]
    pub const fn of(self, group: GroupId) -> Self {
        Self {
            group: Some(group),
            ..self
        }
    }

    /// The same lettering in `colour`.
    #[must_use]
    pub const fn coloured(self, colour: Rgba8) -> Self {
        Self { colour, ..self }
    }

    /// The same lettering at the cap height `size`.
    #[must_use]
    pub const fn sized(self, size: f32) -> Self {
        Self { size, ..self }
    }
}

impl Canvas<'_> {
    /// Letters `text` with the middle of its capitals at `at`. A character the face lacks
    /// is lettered `?`.
    pub fn text(&mut self, at: Point, style: Text, text: &str) {
        if text.is_empty() {
            return;
        }
        let known;
        let text = if text.chars().all(|ch| self.faces.has(style.face, ch)) {
            text
        } else {
            known = self.replaced(style.face, text);
            &known
        };
        self.set_face(style.face);
        self.set_fill(style.colour);
        let anchor = Anchor {
            h: match style.align {
                Align::Left => HAlign::Left,
                Align::Centre => HAlign::Center,
                Align::Right => HAlign::Right,
            },
            v: VAlign::Middle,
        };
        self.write(|w| match style.group {
            Some(group) => w.text_attributed(group.to_u8(), at.x, at.y, style.size, anchor, text),
            None => w.text(at.x, at.y, style.size, anchor, text),
        });
    }

    fn replaced(&self, face: FaceId, text: &str) -> String {
        text.chars()
            .map(|ch| if self.faces.has(face, ch) { ch } else { '?' })
            .collect()
    }

    /// The width `text` takes in `style`, pixels.
    pub fn width(&mut self, style: Text, text: &str) -> f32 {
        let known = self.replaced(style.face, text);
        match self.faces.width(style.face, style.size, &known) {
            Ok(width) => width,
            Err(refused) => {
                self.note(Err(GlassError::from(refused)));
                0.0
            }
        }
    }

    /// Letters the runs one after another on one line, the point of the first naming the
    /// whole line's left end, middle or right end.
    pub fn runs(&mut self, at: Point, align: Align, runs: &[(Text, &str)]) {
        let widths: Vec<f32> = runs
            .iter()
            .map(|(style, text)| self.width(*style, text))
            .collect();
        let whole: f32 = widths.iter().sum();
        let mut x = match align {
            Align::Left => at.x,
            Align::Centre => at.x - whole / 2.0,
            Align::Right => at.x - whole,
        };
        let tallest = runs
            .iter()
            .fold(0.0_f32, |tall, (style, _)| tall.max(style.size));
        for ((style, text), width) in runs.iter().zip(widths) {
            // Smaller runs stand on the line of the tallest, as a unit does beside its value.
            let y = at.y + (tallest - style.size) / 2.0;
            self.text(crate::pt(x, y), style.left(), text);
            x += width;
        }
    }

    /// Letters `text` in no more than `width`, shrinking it to fit.
    pub fn text_within(&mut self, at: Point, style: Text, width: f32, text: &str) {
        let natural = self.width(style, text);
        let size = if natural > width && natural > 0.0 {
            style.size * width / natural
        } else {
            style.size
        };
        self.text(at, style.sized(size), text);
    }
}
