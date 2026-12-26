//! Indicate's analog dials on an airframe's instrument faces.
//!
//! Every [`PartRole::DisplaySurface`] named `.../<slot>/<instrument>` after
//! an instrument-pack layout slot gets that slot's dial: its face rasterised
//! once by Indicate into a shared [`DisplayAtlas`] the face samples, and
//! solid hands with their painted tips on separate levels above the face. A needle is a [`PartRole::InstrumentNeedle`]
//! on its `(slot, pointer)` channel of [`sim_core::InstrumentNeedles`], so a
//! frame costs one rotation per needle and nothing is drawn or decoded.
//!
//! The face is printed once, under daylight, and lit like any painted part.
//! At night printed paint, the red limit lines included, keeps its hue and
//! shows only by the light that reaches it; luminous paint alone glows, by
//! the strength the face's alpha records, under the cockpit's ultraviolet
//! lamps. Nothing is re-printed when the light changes.

mod atlas;
mod card;
mod drum;
mod layered;
pub(super) use layered::Mount;
mod live;
mod needle;
mod placard;
pub(super) use placard::Inscription;
mod pressure;
mod print;
mod tape;
#[cfg(test)]
mod tests;

pub use atlas::DisplayAtlas;
pub(crate) use live::{BANDS, LiveFace, live_place};
pub use live::{LIVE_FACE_BAND_PX, LIVE_FACE_PX};
use placard::Placards;

use glam::{DMat4, Vec2, Vec3};
use indicate_instrument_scene::Rgba8;
use sim_core::InstrumentNeedles;
use sim_indicate::{FaceTable, PanelDials, PointerBuild, SlotDial, Typeface, bake_off_flag};
use tracing::warn;

use self::atlas::AtlasBuilder;
use self::needle::Solid;
use super::{PartRole, PartSurface, PbrMaterial, SurfaceDetail, UsdMeshPart};

/// Side of one baked face, pixels: about 10 px per millimetre of a
/// 3-1/8 in case, finer than a close look from the seat resolves, with a
/// panel's sixteen dials in a 3072 px square atlas.
pub(crate) const FACE_PX: u32 = 768;
/// Thickness of a needle's painted sheet.
const NEEDLE_THICKNESS_MM: f32 = 0.4;
/// Clearance of the hub cap over the topmost needle.
const HUB_CLEARANCE_MM: f32 = 0.3;
const HUB_SEGMENTS: u32 = 24;
/// Blackened brass of a hub cap.
const HUB: PbrMaterial = PbrMaterial {
    diffuse_rgb: [0.025, 0.025, 0.027],
    emissive_rgb: [0.0, 0.0, 0.0],
    metallic: 0.3,
    roughness: 0.4,
    opacity: 1.0,
};

fn linear(channel: u8) -> f32 {
    let c = f32::from(channel) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_rgb(colour: Rgba8) -> [f32; 3] {
    [linear(colour.r), linear(colour.g), linear(colour.b)]
}

/// Centre and radius of a square face quad, in its part's frame.
fn face_geometry(face: &UsdMeshPart) -> Option<(Vec3, f32)> {
    let first = face.vertices.first()?;
    let (mut lo, mut hi) = (Vec3::from(first.position), Vec3::from(first.position));
    for v in &face.vertices {
        lo = lo.min(Vec3::from(v.position));
        hi = hi.max(Vec3::from(v.position));
    }
    Some(((lo + hi) * 0.5, (hi.x - lo.x) * 0.5))
}

/// The slot dial a face part is named after. A face of an instrument the layout
/// has in another slot is a repeater: it shares that slot's print and hands.
fn dial_for<'a>(path: &str, dials: &'a PanelDials) -> Option<&'a SlotDial> {
    let mut segments = path.rsplit('/');
    let instrument = segments.next()?;
    let slot = segments.next()?;
    let fitted = || dials.slots().iter().filter(|d| d.instrument == instrument);
    fitted()
        .find(|d| d.name == slot)
        .or_else(|| fitted().next())
}

/// A face part's frame: its centre, half-side and metres per millimetre
/// of the dial printed on it.
pub(super) struct FaceFrame {
    pub(super) centre: Vec3,
    pub(super) m_per_mm: f32,
}

/// The red flag's bake, pixels: Indicate's proportions, 3.25 by 1.6.
const FLAG_PX: [u32; 2] = [260, 128];

/// Resolves the package's own dials and pinned lettering for either procedural
/// or composed OpenUSD faces. Plates share the first typeface's plain slot.
pub(super) fn attach_pack(
    parts: &mut Vec<UsdMeshPart>,
    pack: &sim_pack::InstrumentPackDocument,
    plates: Vec<Inscription>,
    artwork: sim_indicate::PanelArtwork,
    mounts: &[Mount],
) -> Option<DisplayAtlas> {
    if !parts.iter().any(|part| {
        matches!(
            part.role,
            PartRole::DisplaySurface | PartRole::NavReadout(_) | PartRole::EngineWindow(_)
        )
    }) {
        return None;
    }
    let (dials, refused) = PanelDials::from_pack(pack, &[]);
    for err in refused {
        warn!(error = %err, "instrument has no dial");
    }
    let dials = dials
        .printed(&artwork)
        .map_err(|err| warn!(error=%err, "instrument artwork"))
        .ok()?;
    let cases = layered::cases(parts, &artwork.layered)
        .map_err(|err| warn!(error = %err, "layered instruments"))
        .ok()?;
    let mounts: Vec<&Mount> = mounts.iter().chain(&cases).collect();
    let typefaces = sim_pack::resolve_typefaces(pack).unwrap_or_else(|err| {
        warn!(error = %err, "dials fall back to the reference face");
        Vec::new()
    });
    let parsed: Vec<(&str, Typeface<'_>)> = typefaces
        .iter()
        .filter_map(|pack| {
            let face = Typeface::parse(pack.typeface_face()?).ok()?;
            Some((pack.manifest().id.as_str(), face))
        })
        .collect();
    let faces = dials.lettering().faces(&parsed).unwrap_or_else(|err| {
        warn!(error = %err, "dials fall back to the reference face");
        Vec::new()
    });
    let slot = pack
        .typefaces
        .first()
        .and_then(|pin| dials.lettering().plain_slot(&pin.id))
        .unwrap_or_default();
    attach(
        parts,
        &dials,
        &FaceTable::new(&faces),
        &Placards {
            plates,
            slot,
            fixed: artwork.fixed,
        },
        &mounts,
    )
}

fn install_radios(
    parts: &mut [UsdMeshPart],
    atlas: &mut AtlasBuilder,
    index: u32,
    lettering: &FaceTable<'_>,
    placards: &Placards,
) -> Option<()> {
    let sheet = sim_indicate::bake_radio_alphabet(FACE_PX, lettering, placards.slot).ok()?;
    let uv_rect = atlas.place(index, [sheet.width, sheet.height], &sheet.rgba);
    for part in parts
        .iter_mut()
        .filter(|p| matches!(p.role, PartRole::NavReadout(_) | PartRole::EngineWindow(_)))
    {
        part.surface = PartSurface::Display {
            uv_rect,
            glow_rgb: [0.; 3],
        };
    }
    Some(())
}

/// Faces `parts` with `dials`, lettered in the faces `lettering` binds, and appends their
/// needles, drums and flags; the atlas the faces sample, or `None` when no
/// face matched a dial.
fn attach(
    parts: &mut Vec<UsdMeshPart>,
    dials: &PanelDials,
    lettering: &FaceTable<'_>,
    placards: &Placards,
    mounts: &[&Mount],
) -> Option<DisplayAtlas> {
    let faces: Vec<(usize, &SlotDial)> = parts
        .iter()
        .enumerate()
        .filter(|(_, part)| part.role == PartRole::DisplaySurface)
        .filter(|(index, _)| !mounts.iter().any(|m| m.index == *index))
        .filter_map(|(index, part)| Some((index, dial_for(&part.prim_path, dials)?)))
        .collect();
    let radios = parts
        .iter()
        .any(|p| matches!(p.role, PartRole::NavReadout(_) | PartRole::EngineWindow(_)));
    if faces.is_empty() && mounts.is_empty() && !radios && placards.plates.is_empty() {
        return None;
    }
    card::bind_backings(parts, dials);
    let started = web_time::Instant::now();
    let prints = print::Prints::bake(faces.iter().map(|(_, dial)| *dial), lettering);
    let lettered = placard::bake(parts, placards, lettering);
    let mut layered = layered::Artwork::collect(mounts);
    let cells = usize::from(radios) + prints.count() + lettered.len() + 1 + layered.count();
    let mut atlas = AtlasBuilder::new(u32::try_from(cells).ok()?, FACE_PX);
    let mut cell = 0_u32..;
    if radios {
        install_radios(parts, &mut atlas, cell.next()?, lettering, placards)?;
    }
    let flag = bake_off_flag(FLAG_PX[0], FLAG_PX[1])
        .ok()
        .and_then(|bake| Some(atlas.place(cell.next()?, [bake.width, bake.height], &bake.rgba)));
    let places = prints.place(&mut atlas, &mut cell)?;
    let mut moving = Vec::new();
    for (index, slot) in &faces {
        let (Some(place), Some(part)) = (places.get(&slot.slot), parts.get_mut(*index)) else {
            continue;
        };
        part.surface = place.surface(&slot.dial);
        moving.extend(needle_parts(part, slot));
        moving.extend(window_and_flag(part, slot, place.strip, flag));
    }
    placard::apply(parts, &mut atlas, &mut cell, lettered);
    layered.install(parts, mounts, lettering, &mut atlas, cell)?;
    parts.extend(moving);
    let atlas = atlas.finish();
    tracing::info!(
        dials = faces.len(),
        elapsed_ms = started.elapsed().as_secs_f64() * 1e3,
        "baked instrument dial faces"
    );
    Some(atlas)
}

/// Cuts `face`'s drum or tape window and returns its wheels or tape drum,
/// its cards and overlays, and its failure flag. `strip` is the window's
/// baked digit strip, or a tape's card with its rows.
fn window_and_flag(
    face: &mut UsdMeshPart,
    slot: &SlotDial,
    strip: Option<([f32; 4], Option<u32>)>,
    flag: Option<[f32; 4]>,
) -> Vec<UsdMeshPart> {
    let (Some((centre, radius_m)), Ok(build)) = (face_geometry(face), slot.dial.physical_build())
    else {
        return Vec::new();
    };
    let frame = FaceFrame {
        centre,
        m_per_mm: radius_m / build.face_radius_mm,
    };
    let mut out = Vec::new();
    let window = build.windows.first().copied().flatten();
    let tape = build.tapes.first().copied().flatten();
    match (window, tape, strip) {
        (Some(window), _, Some((strip, None))) => {
            if let Some(sector) = slot.dial.pressure_sector() {
                out.push(pressure::install(face, &frame, slot, strip, sector));
            } else {
                let aperture = drum::aperture_m(&frame, window.aperture_mm);
                drum::cut_window(face, centre, radius_m, aperture);
                out.extend(drum::drum_parts(face, &frame, slot, &window, strip));
            }
        }
        (None, Some(tape), Some((strip, Some(rows)))) => {
            let aperture = drum::aperture_m(&frame, tape.aperture_mm);
            drum::cut_window(face, centre, radius_m, aperture);
            out.push(tape::tape_part(face, &frame, slot, &tape, strip, rows));
        }
        _ => {}
    }
    if let Some(tube) = slot.dial.inclinometer() {
        let window = tape.map(|t| drum::aperture_m(&frame, t.aperture_mm));
        drum::recessed_strip(face, &frame, radius_m, tube, window);
    }
    out.extend(card::card_and_overlay_parts(face, &frame, slot));
    out.extend(flag.and_then(|flag| drum::flag_part(face, &frame, slot, flag)));
    out
}

/// The needle of `pointer`, hand `hand` of `slot`'s dial, at `rest`; `m`
/// metres per millimetre of the face.
fn pointer_part(
    face: &UsdMeshPart,
    slot: &SlotDial,
    hand: usize,
    pointer: &PointerBuild<'_>,
    rest: DMat4,
    m: f32,
) -> UsdMeshPart {
    let mut solid = Solid::default();
    let ball = slot.dial.inclinometer().filter(|b| b.hand == hand);
    if let Some(b) = ball {
        solid.ball(b.arm_mm * m, b.radius_mm * m);
    } else {
        let (path, scale) = slot
            .dial
            .raised_blade(hand)
            .map_or((pointer.outline_mm.points(), m), |blade| {
                (blade, m * slot.dial.face_radius_mm())
            });
        let outline: Vec<_> = path
            .iter()
            .map(|&[x, y]| Vec2::new(x * scale, -y * scale))
            .collect();
        solid.prism(&outline, 0.0, -NEEDLE_THICKNESS_MM * m);
        if slot.dial.has_opposed_blades(hand) {
            let opposite = outline.iter().map(|v| -*v).collect::<Vec<_>>();
            solid.prism(&opposite, 0.0, -NEEDLE_THICKNESS_MM * m);
        }
    }
    let paint = pointer.paint;
    UsdMeshPart {
        prim_path: format!("{}/Pointer{hand}", face.prim_path),
        role: PartRole::InstrumentNeedle,
        material: PbrMaterial {
            diffuse_rgb: linear_rgb(paint.day),
            emissive_rgb: [0.0; 3],
            metallic: if ball.is_some() { 0.28 } else { 0. },
            roughness: if ball.is_some() { 0.17 } else { 0.45 },
            opacity: 1.0,
        },
        double_sided: false,
        rest_to_aircraft: rest,
        custom_hinge_axis: None,
        needle_channel: InstrumentNeedles::channel(slot.slot, hand),
        control_joints: Vec::new(),
        detail: SurfaceDetail::default(),
        surface: paint
            .luminous
            .map_or(PartSurface::Material, |glow| PartSurface::Luminous {
                glow_rgb: linear_rgb(glow),
            }),
        vertices: solid.vertices,
        indices: solid.indices,
    }
}

/// One needle per hand and one cap per distinct spindle, including sub-dials.
fn needle_parts(face: &UsdMeshPart, slot: &SlotDial) -> Vec<UsdMeshPart> {
    let Some((centre, radius_m)) = face_geometry(face) else {
        return Vec::new();
    };
    let build = match slot.dial.physical_build() {
        Ok(build) => build,
        Err(err) => {
            warn!(slot = %slot.name, error = %err, "dial has no physical build");
            return Vec::new();
        }
    };
    let m = radius_m / build.face_radius_mm;
    let place = |pivot: [f32; 2], height_mm: f32| {
        let at = centre + Vec3::new(pivot[0] * m, -height_mm * m, -pivot[1] * m);
        face.rest_to_aircraft * DMat4::from_translation(at.as_dvec3())
    };
    let mut out = Vec::new();
    let mut hubs: Vec<([f32; 2], f32, f32)> = Vec::new();
    for (hand, pointer) in build.pointers.iter().enumerate() {
        let Some(pointer) = pointer else {
            continue;
        };
        let rest = place(pointer.pivot_mm, pointer.stack_height_mm);
        let needle = pointer_part(face, slot, hand, pointer, rest, m);
        if slot.dial.pressure_sector().is_some() {
            out.push(needle::carrier(&needle, pressure::carrier(hand, radius_m)));
        } else if slot.dial.has_opposed_blades(hand) {
            if let Some(blade) = slot.dial.raised_blade(hand) {
                let web = needle::bridge(blade, radius_m, pointer.hub_radius_mm * m);
                out.push(needle::carrier(&needle, web));
            }
        } else if let (Some(profile), Some(blade)) =
            (slot.dial.counterweight(hand), slot.dial.raised_blade(hand))
        {
            out.push(needle::carrier(
                &needle,
                needle::counterweight(profile, blade, radius_m, pointer.hub_radius_mm * m),
            ));
        }
        out.push(needle);
        let top = pointer.stack_height_mm + NEEDLE_THICKNESS_MM;
        if let Some((_, radius, height)) = hubs.iter_mut().find(|(p, _, _)| *p == pointer.pivot_mm)
        {
            *radius = radius.max(pointer.hub_radius_mm);
            *height = height.max(top);
        } else {
            hubs.push((pointer.pivot_mm, pointer.hub_radius_mm, top));
        }
    }
    for (i, (hub_pivot, hub_mm, top_mm)) in hubs.into_iter().enumerate() {
        if hub_mm <= 0. {
            continue;
        }
        let mut solid = Solid::default();
        solid.ferrule(hub_mm * m, -(top_mm + HUB_CLEARANCE_MM) * m, HUB_SEGMENTS);
        let name = if i == 0 {
            "Hub".to_owned()
        } else {
            format!("Hub{i}")
        };
        out.push(UsdMeshPart {
            prim_path: format!("{}/{name}", face.prim_path),
            role: PartRole::CabinInterior,
            material: HUB,
            double_sided: false,
            rest_to_aircraft: place(hub_pivot, 0.0),
            custom_hinge_axis: None,
            needle_channel: None,
            control_joints: Vec::new(),
            detail: SurfaceDetail::default(),
            surface: PartSurface::Material,
            vertices: solid.vertices,
            indices: solid.indices,
        });
    }
    out
}

/// The rotation (and a card's travel) of an instrument's moving part: a
/// needle about its local `+Y`, the dial normal, clockwise as the pilot sees
/// it; a card the same way, then down its turned vertical; a drum wheel back
/// about its local `+X` by a tenth of a turn per digit, which brings the
/// next digit, printed below the last, up into the window.
pub(super) fn moving_part_matrix(part: &UsdMeshPart, needles: &InstrumentNeedles) -> DMat4 {
    let Some(channel) = part.needle_channel else {
        return DMat4::IDENTITY;
    };
    match part.role {
        PartRole::InstrumentNeedle => DMat4::from_rotation_y(needles.angle_rad(channel)),
        PartRole::InstrumentDrum => {
            DMat4::from_rotation_x(-needles.wheel(channel) * std::f64::consts::TAU / 10.0)
        }
        PartRole::InstrumentCard => {
            let (turn, travel) = needles.card(channel);
            DMat4::from_rotation_y(turn)
                * DMat4::from_translation(glam::DVec3::new(0.0, 0.0, -travel))
        }
        _ => DMat4::IDENTITY,
    }
}

/// Whether an instrument's moving part shows: a hidden pointer, a drum with
/// no value and a flag down are not drawn.
pub(super) fn instrument_part_shown(
    part: &UsdMeshPart,
    needles: &sim_core::InstrumentNeedles,
) -> bool {
    if let PartRole::InstrumentPlate(link) = part.role {
        return link.pose(&needles.analog).is_some();
    }
    let Some(channel) = part.needle_channel else {
        return true;
    };
    match part.role {
        PartRole::InstrumentNeedle
            if (116..=124).contains(&channel)
                && part
                    .prim_path
                    .starts_with("/C172/Cabin/InstrumentPanel/Auxiliary/") =>
        {
            needles.auxiliary.is_some() && needles.visible(channel)
        }
        PartRole::InstrumentNeedle => needles.visible(channel),
        PartRole::InstrumentDrum => needles.drum_live(channel / sim_core::DRUM_WHEELS_PER_SLOT),
        PartRole::InstrumentFlag => needles.flagged(channel),
        PartRole::InstrumentCard => needles.card_visible(channel),
        _ => true,
    }
}
