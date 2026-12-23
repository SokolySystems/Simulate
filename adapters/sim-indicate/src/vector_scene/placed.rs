//! Several scenes placed on one screen, as one list of triangles.

use indicate_instrument_glyphs::PANEL_GLYPHS;
use indicate_instrument_glyphs::typeface::FaceTable;
use indicate_instrument_scene::validate_layers;
use sim_render::VectorVertex;

use super::letters::{GlyphCache, Lettering};
use super::mesh::Mesh;
use super::state::StateStack;
use super::{VectorSceneError, walk};
use crate::PanelError;

/// A scene and the rectangle of the screen it is drawn in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedScene<'a> {
    /// The encoded scene, in its rectangle's own coordinates.
    pub scene: &'a [u8],
    /// Left, top, width and height on the screen, in the screen's design units.
    pub rect: [f32; 4],
}

/// Tessellates `scenes` in order into `out`, lettered in `faces`, for a screen `design`
/// design units in size drawn on a `target` of physical pixels. Each scene is clipped to
/// its rectangle and paints over the ones before it. The letters cut are kept in `letters`,
/// which is for `faces` alone. On error `out` is empty, so a screen is never shown with one
/// of its scenes missing.
pub fn tessellate_placed_scenes_into<'a>(
    scenes: impl IntoIterator<Item = PlacedScene<'a>>,
    design: [f32; 2],
    target: [u32; 2],
    (faces, letters): (&FaceTable<'_>, &mut GlyphCache),
    out: &mut Vec<VectorVertex>,
) -> Result<(), PanelError> {
    let mut letters = Lettering {
        faces,
        cache: letters,
    };
    place(scenes, design, target, &mut letters, out).map_err(|source| {
        out.clear();
        PanelError::VectorScene { source }
    })
}

fn place<'a>(
    scenes: impl IntoIterator<Item = PlacedScene<'a>>,
    design: [f32; 2],
    target: [u32; 2],
    letters: &mut Lettering<'_, '_>,
    out: &mut Vec<VectorVertex>,
) -> Result<(), VectorSceneError> {
    let [design_w, design_h] = design;
    let [target_w, target_h] = target;
    let usable = |d: f32| d.is_finite() && d > 0.0;
    if !usable(design_w) || !usable(design_h) || target_w == 0 || target_h == 0 {
        return Err(VectorSceneError::EmptyFrame {
            design_w,
            design_h,
            target_w,
            target_h,
        });
    }
    PANEL_GLYPHS.verify()?;
    let scale = [target_w as f32 / design_w, target_h as f32 / design_h];
    let mut mesh = Mesh::with_buffer(scale, std::mem::take(out));
    for placed in scenes {
        validate_layers(placed.scene)?;
        let [x, y, w, h] = placed.rect;
        let mut state = StateStack::new(target, scale);
        state.clip_rect([x, y, w, h], 0)?;
        state.translate(x, y, 0)?;
        walk(placed.scene, letters, &mut state, &mut mesh)?;
    }
    *out = mesh.into_vertices();
    Ok(())
}
