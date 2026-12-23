//! The faces a panel letters in, and the face slots that name them in a scene.

use indicate_instrument_glyphs::typeface::{Face, FaceTable, TextStyle, Typeface, TypefaceError};
use indicate_instrument_scene::FaceSlot;

use crate::GlassError;

static BOLD: &[u8] = include_bytes!("../assets/faces/b612-bold.idtf");
static REGULAR: &[u8] = include_bytes!("../assets/faces/b612-regular.idtf");
static FLIGHT: &[u8] = include_bytes!("../assets/faces/sim-flight.idtf");

/// How much the condensed faces are narrowed.
const CONDENSED: f32 = 0.82;

/// A face a panel letters in. Its discriminant is its slot in a scene.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FaceId {
    /// Labels, buttons and pages.
    Bold = 1,
    /// Running text.
    Regular = 2,
    /// Flight instrument numerals and annunciations: a constant-width stroke.
    Flight = 3,
    /// [`Self::Bold`] narrowed, for tables and long names.
    Condensed = 4,
}

impl FaceId {
    /// The slot that names this face in a scene.
    #[must_use]
    pub const fn slot(self) -> FaceSlot {
        FaceSlot(self as u8)
    }
}

/// The faces, read once and bound to their slots.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Faces {
    slots: [Face<'static>; 5],
}

impl Faces {
    /// Reads the embedded faces and checks their hashes.
    pub fn load() -> Result<Self, GlassError> {
        let bold = Typeface::parse(BOLD)?;
        let condensed = TextStyle {
            condense: CONDENSED,
            ..TextStyle::REGULAR
        };
        Ok(Self {
            slots: [
                Face::Reference,
                Face::typeface(bold, TextStyle::REGULAR)?,
                Face::typeface(Typeface::parse(REGULAR)?, TextStyle::REGULAR)?,
                Face::typeface(Typeface::parse(FLIGHT)?, TextStyle::REGULAR)?,
                Face::typeface(bold, condensed)?,
            ],
        })
    }

    /// The slot table a backend draws a panel's scenes with.
    #[must_use]
    pub const fn table(&self) -> FaceTable<'_> {
        FaceTable::new(&self.slots)
    }

    /// The advance width of `text` at the cap height `size`.
    pub fn width(&self, face: FaceId, size: f32, text: &str) -> Result<f32, TypefaceError> {
        self.table().face(face as u8).advance_width(size, text)
    }

    /// Whether `face` can letter `ch`.
    #[must_use]
    pub fn has(&self, face: FaceId, ch: char) -> bool {
        let mut buffer = [0_u8; 4];
        self.width(face, 1.0, ch.encode_utf8(&mut buffer)).is_ok()
    }
}
