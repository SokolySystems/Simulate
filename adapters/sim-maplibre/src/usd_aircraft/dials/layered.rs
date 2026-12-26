//! Compose the cases declared on USD display surfaces and by an instrument
//! pack's artwork. Identical compass cards share one atlas cell even when
//! different receivers turn them. The raised plates of a lit screen take their
//! colours from a cell of swatches, since a screen gives off its own picture.

use glam::{DMat4, Vec2, Vec3};
use indicate_instrument_scene::{Cmd, PaintMode, Rgba8, SceneCmds};
use sim_indicate::analog::{Input, Plate, SIDE, Surface, profile};
use sim_indicate::{FaceTable, LayeredCase, Shape};

use super::atlas::AtlasBuilder;
use super::card::{outline, plate_part};
use super::needle::Solid;
use crate::{MapAdapterError, PartRole, PartSurface, UsdMeshPart};

pub(in crate::usd_aircraft) struct Mount {
    pub(super) index: usize,
    /// Use the square turn and lettered heading shutters on the early panel.
    pub(in crate::usd_aircraft) conventional: bool,
    input: Input,
    plates: &'static [Plate],
}

impl Mount {
    /// The radio whose display window names it as its `receiver`.
    pub(in crate::usd_aircraft) fn window(
        receiver: Option<&str>,
    ) -> Result<Input, MapAdapterError> {
        match receiver {
            Some("NAV1") => Ok(Input::Nav1),
            Some("NAV2") => Ok(Input::Nav2),
            Some("ADF") => Ok(Input::Adf),
            Some("DME") => Ok(Input::Dme),
            Some("XPDR") => Ok(Input::Transponder),
            _ => Err(MapAdapterError::OpenUsd {
                detail: format!("invalid radio receiver {receiver:?}"),
            }),
        }
    }
    pub(in crate::usd_aircraft) fn new(
        index: usize,
        name: &str,
        receiver: Option<&str>,
    ) -> Result<Self, MapAdapterError> {
        let invalid = || MapAdapterError::OpenUsd {
            detail: format!("invalid instrument profile {name} with receiver {receiver:?}"),
        };
        let input = if receiver.is_some() {
            Self::window(receiver)?
        } else {
            Input::None
        };
        let plates = profile(name, input).ok_or_else(invalid)?;
        Ok(Self {
            index,
            conventional: false,
            input,
            plates,
        })
    }
}

/// The layered instruments `cases` declares for the faces of `parts`, found by
/// the slot that is the last folder of a face's path.
pub(super) fn cases(
    parts: &[UsdMeshPart],
    cases: &[LayeredCase],
) -> Result<Vec<Mount>, MapAdapterError> {
    let mut mounts = Vec::new();
    for (index, part) in parts.iter().enumerate() {
        let slot = part.prim_path.rsplit('/').nth(1);
        if part.role != PartRole::DisplaySurface {
            continue;
        }
        let case = cases
            .iter()
            .find(|case| case.slots.iter().any(|name| Some(name.as_str()) == slot));
        if let Some(case) = case {
            let receiver = case.receiver.as_deref();
            mounts.push(Mount::new(index, &case.profile, receiver)?);
        }
    }
    Ok(mounts)
}

const _: () = assert!(SIDE == super::FACE_PX);
const WHITE: Rgba8 = Rgba8::rgb(255, 255, 255);
const SCALE: f32 = 2.0 / SIDE as f32;
const RELIEF_M: f32 = 0.00016;

/// Side of one colour swatch, pixels: wide enough to sample at its middle.
const SWATCH_PX: u32 = 32;

/// The colours of the raised plates on lit screens.
#[derive(Default)]
struct Palette {
    inks: Vec<Rgba8>,
    /// The atlas cell the swatches fill, and where it lies.
    cell: Option<(u32, [f32; 4])>,
}

impl Palette {
    fn surface(&mut self, ink: Rgba8) -> Option<PartSurface> {
        let (_, [u, v, du, dv]) = self.cell?;
        let index = self.inks.iter().position(|&i| i == ink).unwrap_or_else(|| {
            self.inks.push(ink);
            self.inks.len() - 1
        });
        let columns = SIDE / SWATCH_PX;
        let index = u32::try_from(index).ok()?;
        let middle = |i: u32| (i as f32 + 0.5) / columns as f32;
        Some(PartSurface::Screen {
            uv_rect: [
                u + du * middle(index % columns),
                v + dv * middle(index / columns),
                0.,
                0.,
            ],
        })
    }

    fn paint(&self) -> Vec<u8> {
        let columns = SIDE / SWATCH_PX;
        let mut rgba = vec![0_u8; (SIDE * SIDE * 4) as usize];
        for (at, px) in (0_u32..).zip(rgba.as_chunks_mut::<4>().0) {
            let (x, y) = (at % SIDE / SWATCH_PX, at / SIDE / SWATCH_PX);
            if let Some(ink) = self.inks.get((y * columns + x) as usize) {
                *px = [ink.r, ink.g, ink.b, 255];
            }
        }
        rgba
    }
}

#[derive(Default)]
pub(super) struct Artwork {
    prints: Vec<(&'static Plate, [f32; 4])>,
    /// Whether any plate is on a lit screen.
    lit: bool,
}

impl Artwork {
    pub(super) fn collect(mounts: &[&Mount]) -> Self {
        let mut images = Self::default();
        for plate in mounts.iter().flat_map(|m| m.plates) {
            images.lit |= plate.lit;
            if plate.surface != Surface::Relief && images.surface(plate).is_none() {
                images.prints.push((plate, [0.; 4]));
            }
        }
        images
    }

    pub(super) fn count(&self) -> usize {
        self.prints.len() + usize::from(self.lit)
    }

    fn surface(&self, plate: &Plate) -> Option<PartSurface> {
        let (_, rect) = self
            .prints
            .iter()
            .find(|(p, _)| p.scene() == plate.scene())?;
        Some(if plate.lit {
            PartSurface::Screen { uv_rect: *rect }
        } else {
            PartSurface::Display {
                uv_rect: *rect,
                glow_rgb: [0.39, 0.46, 0.31],
            }
        })
    }

    /// The print of `plate` on the quad `face`, whose width it spans.
    fn printed_on(&self, plate: &Plate, face: &UsdMeshPart, radius: f32) -> Option<PartSurface> {
        let share = half_height(face) / radius;
        let crop = |[u, v, du, dv]: [f32; 4]| [u, v + 0.5 * dv * (1. - share), du, dv * share];
        Some(match self.surface(plate)? {
            PartSurface::Screen { uv_rect } => PartSurface::Screen {
                uv_rect: crop(uv_rect),
            },
            PartSurface::Display { uv_rect, glow_rgb } => PartSurface::Display {
                uv_rect: crop(uv_rect),
                glow_rgb,
            },
            other => other,
        })
    }

    pub(super) fn install(
        &mut self,
        parts: &mut Vec<UsdMeshPart>,
        mounts: &[&Mount],
        lettering: &FaceTable<'_>,
        atlas: &mut AtlasBuilder,
        mut cells: impl Iterator<Item = u32>,
    ) -> Option<()> {
        for (plate, rect) in &mut self.prints {
            let image = plate.bake(lettering).ok()?;
            *rect = atlas.place(cells.next()?, [image.width, image.height], &image.rgba);
        }
        let mut palette = Palette::default();
        if self.lit {
            let index = cells.next()?;
            palette.cell = Some((index, atlas.place(index, [SIDE; 2], &palette.paint())));
        }
        let mut moving = Vec::new();
        for mount in mounts {
            moving.extend(self.mounted(parts.get_mut(mount.index)?, mount, &mut palette)?);
        }
        if let Some((index, _)) = palette.cell {
            atlas.place(index, [SIDE; 2], &palette.paint());
        }
        parts.extend(moving);
        Some(())
    }

    /// Prints the face of `mount` and returns the plates in front of it.
    fn mounted(
        &self,
        face: &mut UsdMeshPart,
        mount: &Mount,
        palette: &mut Palette,
    ) -> Option<Vec<UsdMeshPart>> {
        let (centre, radius) = super::face_geometry(face)?;
        let mut moving = Vec::new();
        for (i, plate) in mount.plates.iter().enumerate() {
            let lift = Vec3::NEG_Y * (plate.height_mm * 0.001);
            let rest = face.rest_to_aircraft * DMat4::from_translation((centre + lift).as_dvec3());
            let name = format!("{}/Plate{i}", face.prim_path);
            let role = PartRole::InstrumentPlate(plate.bind(mount.input, radius));
            match plate.surface {
                Surface::Face => face.surface = self.printed_on(plate, face, radius)?,
                Surface::Disc => {
                    let mut disc = printed_disc(name, role, rest, radius * plate.radius);
                    disc.surface = self.surface(plate)?;
                    moving.push(disc);
                }
                Surface::Relief => {
                    let scene = if mount.conventional {
                        plate.conventional_relief()?
                    } else {
                        plate.scene()
                    };
                    for (paint, (color, solid)) in relief(scene, radius)?.into_iter().enumerate() {
                        // The markings can overlap. Separate the paint layers
                        // slightly so a stripe stays on top of its shutter.
                        let offset =
                            DMat4::from_translation(glam::DVec3::NEG_Y * paint as f64 * 0.000025);
                        let path = format!("{name}/{paint}");
                        let mut part = plate_part(path, role, color, solid, rest * offset);
                        if plate.lit {
                            part.surface = palette.surface(color)?;
                        }
                        moving.push(part);
                    }
                }
            }
        }
        Some(moving)
    }
}

/// Half the height of the quad `face`.
fn half_height(face: &UsdMeshPart) -> f32 {
    let z = |v: &crate::UsdMeshVertex| v.position[2];
    let top = face.vertices.iter().map(z).fold(f32::MIN, f32::max);
    let foot = face.vertices.iter().map(z).fold(f32::MAX, f32::min);
    0.5 * (top - foot)
}

fn printed_disc(name: String, role: PartRole, rest: DMat4, radius: f32) -> UsdMeshPart {
    let mut disc = Solid::default();
    disc.cap(radius, 0.0002, 0.0, 96);
    for v in &mut disc.vertices {
        let [x, _, z] = v.position;
        v.uv = [0.5 + 0.5 * x / radius, 0.5 - 0.5 * z / radius];
    }
    plate_part(name, role, WHITE, disc, rest)
}

/// An arc stroke from `start` through `sweep`, radians. Indicate turns clockwise from three
/// o'clock, a shape from twelve.
fn bow(center: [f32; 2], radius: f32, [start, sweep]: [f32; 2], width: f32) -> Shape<'static> {
    let from_deg = start.to_degrees() + 90.;
    Shape::Arc {
        center,
        radius,
        from_deg,
        to_deg: from_deg + sweep.to_degrees(),
        width,
    }
}

/// Adds `shape` to the last of `sheets`, or to a new one when the paint changes.
fn cut(
    sheets: &mut Vec<(Rgba8, Solid)>,
    paint: Rgba8,
    shape: &Shape<'_>,
    radius: f32,
) -> Option<()> {
    let path: Vec<_> = outline(shape)
        .into_iter()
        .map(|p| (p * SCALE - Vec2::new(1., -1.)) * radius)
        .collect();
    if sheets.last().is_none_or(|(color, _)| *color != paint) {
        sheets.push((paint, Solid::default()));
    }
    sheets.last_mut()?.1.prism(&path, 0., -RELIEF_M);
    Some(())
}

// Relief uses the subset of Indicate's scene vocabulary that can be cut
// directly from a sheet. Text stays on the baked scales.
fn relief(scene: &[u8], radius: f32) -> Option<Vec<(Rgba8, Solid)>> {
    let mut sheets: Vec<(Rgba8, Solid)> = Vec::new();
    let mut fill = WHITE;
    let mut pen = (WHITE, 1.0);
    let mut stack = Vec::new();
    for item in SceneCmds::new(scene).ok()? {
        let polygon;
        let (paint, shape) = match item.ok()? {
            Cmd::BeginLayer { .. } | Cmd::EndLayer { .. } => continue,
            Cmd::Save => {
                stack.push((fill, pen));
                continue;
            }
            Cmd::Restore => {
                (fill, pen) = stack.pop()?;
                continue;
            }
            Cmd::FillColor { color } => {
                fill = color;
                continue;
            }
            Cmd::Stroke { color, width } => {
                pen = (color, width);
                continue;
            }
            Cmd::Line { x1, y1, x2, y2 } => (
                pen.0,
                Shape::Line {
                    from: [x1, y1],
                    to: [x2, y2],
                    width: pen.1,
                },
            ),
            Cmd::Arc {
                cx,
                cy,
                r,
                start,
                sweep,
            } => (pen.0, bow([cx, cy], r, [start, sweep], pen.1)),
            Cmd::Rect {
                mode: PaintMode::Fill,
                x,
                y,
                w,
                h,
            } => (fill, Shape::Rect([x, y, w, h])),
            Cmd::Circle {
                mode: PaintMode::Fill,
                cx,
                cy,
                r,
            } => (
                fill,
                Shape::Disc {
                    center: [cx, cy],
                    radius: r,
                },
            ),
            Cmd::Polygon {
                mode: PaintMode::Fill,
                points,
            } => {
                polygon = points.iter().collect::<Vec<_>>();
                (fill, Shape::Polygon(&polygon))
            }
            _ => return None,
        };
        cut(&mut sheets, paint, &shape, radius)?;
    }
    Some(sheets)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_relief_plate_has_physical_sheets() -> Result<(), String> {
        for (name, input) in [
            ("pictorial-attitude", Input::None),
            ("turn-coordinator", Input::None),
            ("slaved-hsi", Input::Nav1),
            ("vor-ils", Input::Nav1),
            ("vor-loc", Input::Nav2),
            ("adf", Input::None),
            ("marker-lamps", Input::None),
            ("attitude-display", Input::None),
            ("situation-display", Input::Nav1),
            ("standby-attitude", Input::None),
            ("radar-altimeter", Input::None),
            ("angle-of-attack", Input::None),
            ("flap-position", Input::None),
            ("air-temperature", Input::None),
            ("brake-pressure", Input::None),
            ("gear-position", Input::None),
        ] {
            for p in profile(name, input).ok_or(name)? {
                if p.surface != Surface::Relief {
                    continue;
                }
                let sheets = relief(p.scene(), 0.034).ok_or_else(|| format!("{name} {p:?}"))?;
                assert!(!sheets.is_empty());
                assert!(sheets.iter().all(|(_, s)| !s.indices.is_empty()));
            }
        }
        Ok(())
    }
}
