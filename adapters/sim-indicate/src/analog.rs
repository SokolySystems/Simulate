//! Rigid instrument plates authored in Indicate. The catalogue carries
//! standard scene commands, so both packages can build independently.
//! A model selects a profile and an optional receiver per instrument case.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use indicate_instrument_raster::{FrameId, FramebufferDims, render_with_faces};
use indicate_instrument_scene::validate_layers;
use serde::Deserialize;

use crate::{FaceBake, FaceTable, PanelError};

pub mod auxiliary;
mod flags;
mod flight_deck;
mod law;
mod mechanics;
mod readout;
use mechanics::Drive;
pub use mechanics::{Link, Pose, airframe, bearing_pointer, gyros};

#[cfg(test)]
mod tests;

const INDEX: &str = include_str!("../assets/light-aircraft/plates.json");
const SCENES: &[u8] = include_bytes!("../assets/light-aircraft/plates.scenes");

/// Design size of each scene. A circle inscribed in this square spans the face.
pub const SIDE: u32 = 768;

/// Physical plate construction.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub enum Surface {
    /// Apply the printed scale to the existing instrument face.
    Face,
    /// Mount a separate circular card on the spindle.
    Disc,
    /// Raise the outlines above the face.
    Relief,
}

/// One plate of a layered instrument.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plate {
    /// How the model represents the artwork.
    pub surface: Surface,
    /// Distance towards the pilot in millimetres from the face.
    pub height_mm: f32,
    /// Size of the design circle as a fraction of the case opening.
    pub radius: f32,
    drive: Drive,
    start: usize,
    end: usize,
    /// Number of the drawing, for a plate drawn here rather than exported.
    #[serde(skip)]
    drawing: Option<usize>,
    /// Whether the plate gives off its own light, as a lamp or a screen does.
    #[serde(default)]
    pub lit: bool,
}

/// The radio that an instrument or a display window shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Input {
    /// The case contains no radio instrument.
    #[default]
    None,
    /// The first navigation receiver.
    Nav1,
    /// The second navigation receiver.
    Nav2,
    /// The direction finder. It has a window; its indicator needs no choice of receiver.
    Adf,
    /// The distance measuring set, which has a window only.
    Dme,
    /// The transponder, which has a window only.
    Transponder,
}

impl Plate {
    /// The Indicate scene for this plate, in pilot coordinates.
    #[must_use]
    pub fn scene(&self) -> &'static [u8] {
        self.drawing
            .map_or_else(|| SCENES.get(self.start..self.end), flight_deck::scene)
            .unwrap_or_default()
    }

    /// Bind this plate to its instrument's receiver and size.
    #[must_use]
    pub fn bind(&self, input: Input, face_radius_m: f32) -> Link {
        Link::new(self.drive, input, face_radius_m)
    }

    /// Rasterise a printed card once during model composition.
    pub fn bake(&self, faces: &FaceTable<'_>) -> Result<FaceBake, PanelError> {
        let mut rgba = vec![0_u8; (SIDE * SIDE * 4) as usize];
        render_with_faces(
            self.scene(),
            &mut rgba,
            FramebufferDims::tight(SIDE, SIDE),
            FrameId {
                frame_generation: 1,
                render_generation: 1,
            },
            faces,
        )
        .map_err(|source| PanelError::Raster {
            panel: "analog plate",
            source,
        })?;
        // Luminous paint on scales. Preserve the colour of the attitude drum.
        for [r, g, b, alpha] in rgba.as_chunks_mut::<4>().0 {
            *alpha = (*r).min(*g).min(*b).saturating_sub(145).saturating_mul(3);
        }
        Ok(FaceBake {
            width: SIDE,
            height: SIDE,
            rgba,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalogue {
    side: u32,
    profiles: BTreeMap<String, Vec<Plate>>,
}

fn catalogue() -> Option<Catalogue> {
    let book: Catalogue = serde_json::from_str(INDEX).ok()?;
    if book.side != SIDE {
        return None;
    }
    for plates in book.profiles.values() {
        if plates.iter().filter(|p| p.surface == Surface::Face).count() != 1 {
            return None;
        }
        for p in plates {
            if !(0.0..=2.0).contains(&p.radius) || !p.height_mm.is_finite() {
                return None;
            }
            validate_layers(p.scene()).ok()?;
        }
    }
    Some(book)
}

/// Resolve a case by its stable profile name and declared radio input.
/// Refuse a navigation head without a receiver or a gyro bound to a radio.
#[must_use]
pub fn profile(name: &str, input: Input) -> Option<&'static [Plate]> {
    static BOOK: OnceLock<Option<Catalogue>> = OnceLock::new();
    let book = BOOK.get_or_init(catalogue).as_ref()?;
    let plates = match book.profiles.get(name) {
        Some(plates) => plates.as_slice(),
        None => flight_deck::profile(name)?,
    };
    let course = plates.iter().any(|p| p.drive == Drive::NavFlag);
    let fits = match input {
        Input::Nav1 | Input::Nav2 => course,
        Input::None => !course,
        Input::Adf | Input::Dme | Input::Transponder => false,
    };
    fits.then_some(plates)
}
