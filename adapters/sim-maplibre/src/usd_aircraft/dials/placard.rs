//! Placards lettered onto their plates: each [`PartRole::DisplaySurface`]
//! named after a placard gets its wording baked once into the dial atlas, in
//! the panel's own typeface.

mod outline;

use glam::Vec3;
use indicate_instrument_scene::FaceSlot;
use sim_indicate::{FaceBake, FaceTable, bake_placard, bake_placard_with_colors};
use tracing::warn;

use super::FACE_PX;
use super::atlas::AtlasBuilder;
use crate::usd_aircraft::{PartRole, PartSurface, UsdMeshPart};

/// Pack drawings that are the picture on a lit screen rather than print.
const SCREENS: [&str; 5] = [
    "avaps_dropsonde_display",
    "doppler_tdr_console",
    "flight_director_profile",
    "laptop_chart",
    "weather_radar_ppi",
];

/// A plate on a mesh. Stencils use the host finish as their background.
#[derive(Debug, Clone)]
pub(crate) struct Inscription {
    /// Path of the printed surface in the model.
    pub(crate) path: String,
    /// Lines set in the panel typeface.
    pub(crate) text: String,
    /// Optional even-odd outline in plate UVs, one endpoint pair per edge.
    pub(crate) ink_edges: Vec<[f32; 2]>,
    /// Opaque sRGB paint where the lettering is applied directly.
    pub(crate) stencil_srgb: Option<[u8; 3]>,
}

/// An airframe's placards and the face slot they are lettered in.
#[derive(Debug, Clone, Default)]
pub(crate) struct Placards {
    /// Labels indexed by their supporting surfaces.
    pub(crate) plates: Vec<Inscription>,
    /// Pack drawings indexed by the case slot. These have no moving hand.
    pub(crate) fixed: std::collections::BTreeMap<String, sim_indicate::FixedFace>,
    /// The slot of the face they are lettered in.
    pub(crate) slot: FaceSlot,
}

/// Name of the pack drawing printed on the part at `prim_path`, if it is a
/// case without a hand of its own.
pub(super) fn drawing_key(prim_path: &str) -> Option<&str> {
    ["/empty", "/rotor", "/print"]
        .into_iter()
        .find_map(|suffix| prim_path.strip_suffix(suffix))?
        .rsplit('/')
        .next()
}

/// Rectangular prints use their projected extents even when wrapped over
/// a cylinder. On a sector the printed baseline is the arc midway between
/// its two rims. The radial edges give the included angle in either winding.
fn aspect(part: &UsdMeshPart) -> f32 {
    let corner = |i: usize| {
        part.vertices
            .get(i)
            .map_or(Vec3::ZERO, |v| Vec3::from(v.position))
    };
    let [a, b, c, d] = [0, 1, 2, 3].map(corner);
    let left = a - d;
    let right = b - c;
    let height = left.length();
    if height == 0. {
        return 1.;
    }
    let top = a.distance(b);
    let bottom = c.distance(d);
    if part.vertices.len() > 4 && (top - bottom).abs() > 0.000001 {
        let sine = ((left - right).length() / (2. * height)).min(1.);
        if sine > 1e-5 {
            return (top + bottom) * 0.5 * sine.asin() / (sine * height);
        }
    }
    top / height
}

/// Placards share cells with an unprinted border on all four sides.
/// Full-size round dials keep their own cell and UV span.
#[derive(Default)]
pub(super) struct Sheet {
    height: u32,
    rgba: Vec<u8>,
    tiles: Vec<(usize, [u32; 4])>,
    x: u32,
    y: u32,
}

impl Sheet {
    fn fits(&self, w: u32, h: u32) -> bool {
        let y = if self.x + w > FACE_PX {
            self.height
        } else {
            self.y
        };
        y + h <= FACE_PX
    }

    fn push(&mut self, index: usize, image: FaceBake) {
        let FaceBake {
            width: w,
            height: h,
            rgba,
        } = image;
        if self.x + w > FACE_PX {
            self.x = 0;
            self.y = self.height;
        }
        self.height = self.height.max(self.y + h);
        self.rgba.resize((self.height * FACE_PX * 4) as usize, 0);
        for (row, line) in rgba.chunks_exact((4 * w) as usize).enumerate() {
            let offset = (((self.y + row as u32) * FACE_PX + self.x) * 4) as usize;
            if let Some(dst) = self.rgba.get_mut(offset..offset + line.len()) {
                dst.copy_from_slice(line);
            }
        }
        self.tiles.push((index, [self.x, self.y, w, h]));
        self.x += w;
    }
}

/// Give short legends the same letter resolution as longer strips.
/// Clamping both dimensions together preserves the glyph proportions on tall plates.
fn dimensions(part: &UsdMeshPart, text: &str) -> [u32; 2] {
    let ratio = aspect(part).max(0.05);
    let h = (text.lines().count().max(1) as f32 * 64.).min(FACE_PX as f32 / ratio.max(1.));
    [(ratio * h).round().max(8.) as u32, h.round().max(8.) as u32]
}

pub(super) fn bake(
    parts: &[UsdMeshPart],
    placards: &Placards,
    faces: &FaceTable<'_>,
) -> Vec<Sheet> {
    let mut baked: Vec<_> = parts
        .iter()
        .enumerate()
        .filter(|(_, part)| part.role == PartRole::DisplaySurface)
        .filter_map(|(index, part)| {
            if let Some(key) = drawing_key(&part.prim_path)
                && let Some(drawing) = placards.fixed.get(key)
            {
                return match drawing.bake(FACE_PX, faces, placards.slot) {
                    Ok(face) => Some((index, face)),
                    Err(err) => {
                        warn!(slot = key, error = %err, "fixed dial did not bake");
                        None
                    }
                };
            }
            let label = placards.plates.iter().find(|l| l.path == part.prim_path)?;
            let text = &label.text;
            let [width, height] = dimensions(part, text);
            let backing = part.material.diffuse_rgb;
            let [r, g, b] = backing;
            // A light housing can have white and black markings. An
            // explicit stencil overrides the default contrast rule.
            let dark = (0.2126 * r + 0.7152 * g + 0.0722 * b > 0.18).then_some([19, 18, 16]);
            let stencil = label.stencil_srgb.or(dark);
            if !label.ink_edges.is_empty() {
                let colors = stencil.map_or([[14; 3], [222, 220, 210]], |ink| {
                    [backing.map(super::atlas::to_srgb_byte), ink]
                });
                if let Some(face) = outline::print(&label.ink_edges, width, height, colors) {
                    return Some((index, face));
                }
            }
            let image = if let Some(ink) = stencil {
                let colors = [backing.map(super::atlas::to_srgb_byte), ink];
                bake_placard_with_colors(text, width, height, faces, placards.slot, colors)
            } else {
                bake_placard(text, width, height, faces, placards.slot)
            };
            match image {
                Ok(bake) => Some((index, bake)),
                Err(err) => {
                    warn!(placard = %part.prim_path, error = %err, "placard did not bake");
                    None
                }
            }
        })
        .collect();
    baked.sort_by_key(|(_, image)| std::cmp::Reverse((image.height, image.width)));
    let mut sheets: Vec<Sheet> = Vec::new();
    for (index, image) in baked {
        if let Some(sheet) = sheets
            .iter_mut()
            .find(|s| s.fits(image.width, image.height))
        {
            sheet.push(index, image);
        } else {
            let mut sheet = Sheet::default();
            sheet.push(index, image);
            sheets.push(sheet);
        }
    }
    sheets
}

/// Places each baked placard in `atlas` and prints its plate with it.
pub(super) fn apply(
    parts: &mut [UsdMeshPart],
    atlas: &mut AtlasBuilder,
    cell: &mut impl Iterator<Item = u32>,
    baked: Vec<Sheet>,
) {
    for (cell, sheet) in cell.zip(baked) {
        let [u, v, du, dv] = atlas.place(cell, [FACE_PX, sheet.height], &sheet.rgba);
        let scale = dv / sheet.height as f32;
        let sx = du / FACE_PX as f32;
        for (index, [x, y, w, h]) in sheet.tiles {
            if let Some(part) = parts.get_mut(index) {
                let uv_rect = [
                    u + sx * x as f32,
                    v + scale * y as f32,
                    sx * w as f32,
                    scale * h as f32,
                ];
                let screen = drawing_key(&part.prim_path).is_some_and(|key| SCREENS.contains(&key));
                part.surface = if screen {
                    PartSurface::Screen { uv_rect }
                } else {
                    PartSurface::Display {
                        uv_rect,
                        glow_rgb: [0.0; 3],
                    }
                };
            }
        }
    }
}
