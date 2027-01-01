//! `maplibre` render-graph plugin drawing OpenUSD aircraft into a map's view slots.
//!
//! The pass runs after `SCENE_3D_PASS` and before `OVERLAY_PASS`, loading the slot's
//! colour (MSAA when enabled) and reversed-Z depth so terrain hides aircraft and
//! aircraft hide one another. Each view slot owns its own uniform buffer, so several
//! slots drawn in one multi-view frame never overwrite each other's draws.
//!
//! Matrices are composed in `f64` relative to the slot's camera anchor, on the same
//! mean sphere `maplibre` draws terrain on, and only then narrowed to `f32`.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use glam::{DMat4, DVec3};
use maplibre::{
    headless::{Placement3d, ViewSlotId, environment::HeadlessEnvironment},
    kernel::Kernel,
    overlay::OVERLAY_PASS,
    plugin::{Plugin, PluginError},
    render::{Renderer, draw_graph::node::SCENE_3D_PASS},
    schedule::{RenderStageLabel, Schedule},
    tcs::world::World,
};
use sim_core::AirframeArticulation;

use crate::{
    ConformalFrameStamp, PartRole, PartSurface, SlotCameraRole, pose::clip_from_anchor_enu,
};

mod cockpit_poses;
mod draw_block;
pub(crate) use draw_block::{DrawBlock, PackedDraw, enu_from_aircraft, sun_in_anchor_enu};
mod gpu;
mod library;
mod live_faces;
mod node;
mod panel_lamps;
mod prim_binding;
pub(crate) mod rain;
mod shadow;
mod skiway;
mod sky;
#[cfg(test)]
mod tests;
mod textures;
pub(crate) mod vertex;

pub(crate) use gpu::{DialLayer, UsdPassState, create_draw_bind_group_layout};
pub(crate) use library::{AircraftLibrary, AssetKey, SharedAircraftLibrary};
pub use library::{OwnshipVisualKind, StructuralDatum, TrafficModelId};
pub(crate) use live_faces::unfit;
pub(crate) use node::{USD_SHADOW_PASS, cabin_silhouette, draw_reflected_ownship, resolves_scene};
pub(crate) use shadow::{ShadowFrame, ownship_in, ownship_shadow};
pub(crate) use skiway::PolarSkiwayKey;
pub(crate) use sky::SkyLight;
pub(crate) use textures::AssetTexturesGpu;
#[cfg(test)]
pub(crate) use textures::first_fitting_level;

/// Draw-graph node label of the aircraft pass (opaque parts + distant traffic translucents).
pub const USD_AIRCRAFT_PASS: &str = "usd_aircraft_pass";
/// Draw-graph node label for ownship translucent parts drawn after clouds and tonemapping.
pub const USD_AIRCRAFT_TRANSLUCENT_PASS: &str = "usd_aircraft_translucent_pass";

/// Bytes per draw in a slot's uniform buffer (the dynamic-offset alignment).
pub(crate) const DRAW_STRIDE: u64 = 256;
/// Bytes of the `Draw` uniform block the shader reads.
pub(crate) const DRAW_BYTES: usize = 256;
/// Draw kind of a part printed from the asset's display atlas.
const KIND_DISPLAY: f32 = 4.0;
/// Draw kind of a lit screen, whose picture is the light it gives off.
const KIND_SCREEN: f32 = 4.25;
/// Draw kind of a part painted by the asset's baked skin.
pub(crate) const KIND_SKIN: f32 = 5.0;
/// Draw kind of an infinity-collimated reflector gunsight combiner glass.
const KIND_GUNSIGHT: f32 = 7.0;
/// Shader draw kind of a wire kept at least a line of the picture wide.
const KIND_STRAND: f32 = 8.0;
/// Radiance of luminous paint under the cockpit's ultraviolet flood lamp at
/// full night, at the lamp's reference distance: enough to read a dial by,
/// far below a sunlit face.
const LUMINOUS_RADIANCE: f32 = 0.6;
/// Radiance of a screen's white by day: plain to read in a daylit cabin, and
/// well below the sunlit world outside (assumed).
const SCREEN_RADIANCE: f32 = 0.35;
/// Share of it left once the crew have turned their screens down for the
/// night, which spares their eyes and keeps the colours apart (assumed).
const SCREEN_NIGHT_SHARE: f32 = 0.25;

/// One aircraft to draw: placement, articulation, and whether it is ownship.
#[derive(Clone, Copy, Debug)]
pub struct AircraftInstance {
    /// Position (MSL) and orientation of the model's `+X` right, `+Y` forward, `+Z` up axes
    /// in local East-North-Up, with per-slot visibility.
    pub placement: Placement3d,
    /// Control surfaces, propeller, gear, and lights.
    pub articulation: AirframeArticulation,
    /// Whether this is the vehicle the cameras ride on; its parts follow each slot's
    /// [`SlotCameraRole`], while traffic is always seen whole.
    pub ownship: bool,
    /// Height of the ground beneath, in the same mean-sea-level reference as
    /// `placement.altitude_meters`; ownship's sun shadow falls on it, and `None` (unknown
    /// ground) leaves the shadow on the airframe only.
    pub ground_height_m: Option<f64>,
    /// Optional registered non-ownship airframe handle for mixed-type traffic or ground NPCs.
    pub model_id: Option<TrafficModelId>,
}

/// One slot's aircraft this frame: its draws, opaque before translucent and far before
/// near, and ownship's sun shadow.
#[derive(Clone, Debug)]
pub(crate) struct SlotScene {
    pub(crate) draws: Vec<PackedDraw>,
    pub(crate) shadow: Option<ShadowFrame>,
    pub(crate) sky: SkyLight,
}

/// Every slot's aircraft scene this frame.
pub(crate) type SlotDraws = Rc<RefCell<BTreeMap<ViewSlotId, SlotScene>>>;

/// Registers the aircraft pass and its prepare system on a truth-scene map.
pub(crate) struct UsdScene3dPlugin {
    library: SharedAircraftLibrary,
    draws: SlotDraws,
    shadow_map_size: u32,
}

impl UsdScene3dPlugin {
    pub(crate) fn new(
        library: &SharedAircraftLibrary,
        draws: &SlotDraws,
        shadow_map_size: u32,
    ) -> Self {
        Self {
            library: Rc::clone(library),
            draws: Rc::clone(draws),
            shadow_map_size: shadow_map_size.max(1),
        }
    }
}

impl Plugin<HeadlessEnvironment> for UsdScene3dPlugin {
    fn build(
        &self,
        schedule: &mut Schedule,
        _kernel: Rc<Kernel<HeadlessEnvironment>>,
        world: &mut World,
        renderer: &mut Renderer,
    ) -> Result<(), PluginError> {
        world.resources.insert(gpu::UsdPassState::default());
        let library = Rc::clone(&self.library);
        let draws = Rc::clone(&self.draws);
        let shadow_map_size = self.shadow_map_size;
        schedule.add_system_to_stage(RenderStageLabel::Prepare, move |ctx: &mut _| {
            gpu::prepare(ctx, &library, &draws, shadow_map_size);
            Ok(())
        })?;
        let draw_graph = &mut renderer.render_graph;
        draw_graph.add_node(USD_AIRCRAFT_PASS, node::UsdAircraftPassNode)?;
        draw_graph.add_node(
            USD_AIRCRAFT_TRANSLUCENT_PASS,
            node::UsdAircraftTranslucentPassNode,
        )?;
        draw_graph.add_node(USD_SHADOW_PASS, node::AircraftShadowNode)?;
        draw_graph.add_node_edge(SCENE_3D_PASS, USD_SHADOW_PASS)?;
        draw_graph.add_node_edge(USD_SHADOW_PASS, USD_AIRCRAFT_PASS)?;
        draw_graph.add_node_edge(USD_AIRCRAFT_PASS, USD_AIRCRAFT_TRANSLUCENT_PASS)?;
        draw_graph.add_node_edge(USD_AIRCRAFT_TRANSLUCENT_PASS, OVERLAY_PASS)?;
        Ok(())
    }
}

/// Inputs shared by every draw of one slot.
pub(crate) struct AircraftSlotView<'a> {
    pub(crate) stamp: &'a ConformalFrameStamp,
    pub(crate) sun_enu: DVec3,
    pub(crate) daylight: f32,
    pub(crate) ownship_role: SlotCameraRole,
    pub(crate) slot: ViewSlotId,
    /// Exposure time of the camera drawing the slot, seconds (propeller blur).
    pub(crate) shutter_s: f64,
    /// Whether ownship 3D cockpit controls (yoke/stick/column) are hidden in interior views.
    pub(crate) hide_cockpit_controls: bool,
    /// Whether the windshield pass is drawing the sweeping wiper itself.
    pub(crate) wipers_on_glass: bool,
    /// Liquid rain retained by the exterior finish, zero to one.
    pub(crate) rain: f32,
}

/// Transform pair placing a part into anchor ENU and clip space.
#[derive(Clone, Copy)]
struct PartTransforms {
    enu_from_part: DMat4,
    clip_from_enu: DMat4,
    uv_lamp_enu: Option<DVec3>,
    interior_shell: bool,
    cabin_daylight: f32,
    /// How far the eye sits inside the cabin this part furnishes, whatever the daylight.
    seated: f32,
    readout: Option<[[f32; 4]; 2]>,
}

/// Packs every visible aircraft part of `aircraft` (plus any polar skiway) for one slot;
/// ownship draws the library's selected airframe (nothing when hidden) and traffic the
/// scene's asset.
pub(crate) fn pack_slot_draws(
    library: &AircraftLibrary,
    aircraft: &[AircraftInstance],
    polar_skiway: Option<(AssetKey, &sim_scenery::LandingRunwayGeometry)>,
    view: &AircraftSlotView<'_>,
) -> Vec<PackedDraw> {
    let clip_from_enu = clip_from_anchor_enu(view.stamp);
    let mut packed: Vec<(f64, PackedDraw)> = Vec::new();
    pack_polar_skiway(library, polar_skiway, clip_from_enu, view, &mut packed);
    for instance in aircraft {
        pack_instance(library, instance, clip_from_enu, view, &mut packed);
    }
    // Group opaque draws by pipeline/texture state; sort translucent back to front.
    packed.sort_by(|(da, a), (db, b)| {
        a.translucent.cmp(&b.translucent).then_with(|| {
            if a.translucent {
                db.total_cmp(da)
            } else {
                (a.asset, a.double_sided, a.part_index).cmp(&(
                    b.asset,
                    b.double_sided,
                    b.part_index,
                ))
            }
        })
    });
    packed.into_iter().map(|(_, draw)| draw).collect()
}

fn pack_polar_skiway(
    library: &AircraftLibrary,
    polar_skiway: Option<(AssetKey, &sim_scenery::LandingRunwayGeometry)>,
    clip_from_enu: DMat4,
    view: &AircraftSlotView<'_>,
    packed: &mut Vec<(f64, PackedDraw)>,
) {
    let Some((asset_key, runway)) = polar_skiway else {
        return;
    };
    let Some(asset) = library.get(asset_key) else {
        return;
    };
    let Some(enu_from_skiway) =
        enu_from_aircraft(view.stamp, &skiway::skiway_placement(runway, view.stamp))
    else {
        return;
    };
    for part_draw in
        asset.evaluate_draws(&AirframeArticulation::default(), SlotCameraRole::External)
    {
        if let Some(part) = asset.parts().get(part_draw.part_index) {
            packed.push(pack_part(
                asset_key,
                part,
                &part_draw,
                PartTransforms {
                    enu_from_part: enu_from_skiway * part_draw.part_to_aircraft,
                    clip_from_enu,
                    uv_lamp_enu: None,
                    interior_shell: false,
                    cabin_daylight: 0.0,
                    seated: 0.0,
                    readout: None,
                },
                view,
            ));
        }
    }
}

/// Whether the crew see the inner face of `part`, a skin panel round their cabin.
fn is_shell_seen_from_inside(part: &crate::UsdMeshPart) -> bool {
    // These S-model sheets retain historical paint-batch names. They close
    // the door and cowl apertures and must participate in cabin occlusion.
    let path = &part.prim_path;
    let structural = (path.starts_with("/C172/Airframe/Doors/") && path.ends_with("/CabinStripe"))
        || path == "/C172/Airframe/NoseCowlingStripe";
    matches!(
        part.role,
        PartRole::CabinInterior | PartRole::CabinExterior | PartRole::NoseCowling
    ) && !path.contains("Livery")
        && (structural || !path.contains("Stripe"))
}

fn pack_instance(
    library: &AircraftLibrary,
    instance: &AircraftInstance,
    clip_from_enu: DMat4,
    view: &AircraftSlotView<'_>,
    packed: &mut Vec<(f64, PackedDraw)>,
) {
    if !instance
        .placement
        .view_mask
        .matches_current(Some(view.slot))
    {
        return;
    }
    let Some((asset_key, asset)) = library.asset_for_instance(instance.ownship, instance.model_id)
    else {
        return;
    };
    let Some(enu_from_aircraft) = enu_from_aircraft(view.stamp, &instance.placement) else {
        return;
    };
    let role = if instance.ownship {
        view.ownship_role
    } else {
        SlotCameraRole::External
    };
    let uv_lamp_enu = asset
        .uv_flood_lamp_m()
        .map(|lamp| enu_from_aircraft.transform_point3(lamp));
    let inside = matches!(
        role,
        SlotCameraRole::CockpitInterior | SlotCameraRole::PilotEye
    );
    let hide_controls = inside && view.hide_cockpit_controls;
    let vertical = enu_from_aircraft.row(2).truncate();
    let rain = rain::Coat::new(asset, instance, view.rain);
    let reflections = draw_block::reflections(asset, inside, enu_from_aircraft);
    for part_draw in
        library.evaluate_instance_draws(asset_key, asset, instance, role, view.shutter_s)
    {
        let Some(part) = asset.parts().get(part_draw.part_index) else {
            continue;
        };
        let own_cockpit = instance.ownship && role == SlotCameraRole::CockpitInterior;
        let wiper_on_glass =
            view.wipers_on_glass && own_cockpit && part.prim_path.contains("/Wipers/");
        if wiper_on_glass || (hide_controls && part.on_control_column()) {
            continue;
        }
        let interior_shell = own_cockpit && is_shell_seen_from_inside(part);
        let (distance, mut draw) = pack_part(
            asset_key,
            part,
            &part_draw,
            PartTransforms {
                enu_from_part: enu_from_aircraft * part_draw.part_to_aircraft,
                clip_from_enu,
                uv_lamp_enu,
                interior_shell,
                cabin_daylight: asset.cabin_daylight(part.role, role, view.daylight),
                seated: asset.cabin_daylight(part.role, role, 1.0),
                readout: draw_block::readout(part.role, &instance.articulation.instrument_needles),
            },
            view,
        );
        if let Some((field, frame)) = reflections
            && let Some(col) = field.for_part(part_draw.part_index)
        {
            draw.uniform.display = frame.extend(2. + f32::from(col)).to_array();
        }
        #[cfg(feature = "survey-light")]
        draw.survey_flash(instance.ownship, asset.survey_range_m);
        rain.apply(&mut draw, part);
        draw.apply_instance(instance, part, vertical, part_draw.part_to_aircraft);
        packed.push((distance, draw));
    }
}

fn material_kind(part: &crate::UsdMeshPart, disc: bool, translucent: bool, radio: bool) -> f32 {
    if disc {
        if part.prim_path.contains("Wp3d") || part.prim_path.contains("4Blade") {
            3.8
        } else if part.prim_path.contains("P38") || part.prim_path.contains("3Blade") {
            3.0
        } else {
            2.0
        }
    } else if matches!(part.surface, PartSurface::Strand { .. }) {
        KIND_STRAND
    } else if translucent {
        if part.prim_path.ends_with("/GunsightReflector") {
            KIND_GUNSIGHT
        } else {
            1.0
        }
    } else if radio {
        6.0
    } else if part.surface == PartSurface::Skin {
        KIND_SKIN
    } else if matches!(part.surface, PartSurface::Display { .. }) {
        KIND_DISPLAY
    } else if matches!(part.surface, PartSurface::Screen { .. }) {
        KIND_SCREEN
    } else {
        0.0
    }
}

/// One part's draw and its distance from the camera, for back-to-front sorting.
fn pack_part(
    asset: AssetKey,
    part: &crate::UsdMeshPart,
    part_draw: &crate::UsdPartDraw,
    xforms: PartTransforms,
    view: &AircraftSlotView<'_>,
) -> (f64, PackedDraw) {
    let enu_from_part = xforms.enu_from_part;
    let clip_from_enu = xforms.clip_from_enu;
    let uv_lamp_enu = xforms.uv_lamp_enu;
    let translucent = part_draw.is_prop_disc
        || part_draw.opacity < 0.999
        || matches!(part.surface, PartSurface::Strand { .. });
    let kind = material_kind(
        part,
        part_draw.is_prop_disc,
        translucent,
        xforms.readout.is_some(),
    );
    let material = part.material;
    let (glow, display) = match part.surface {
        PartSurface::Material | PartSurface::Skin => ([0.0; 3], [0.0; 4]),
        PartSurface::Display { uv_rect, glow_rgb } => (glow_rgb, uv_rect),
        PartSurface::Screen { uv_rect } => ([0.0; 3], uv_rect),
        PartSurface::Luminous { glow_rgb } => (glow_rgb, [0.0; 4]),
        PartSurface::Strand { radius_m } => ([0.0; 3], [radius_m, 0.0, 0.0, 0.0]),
    };
    let (glow, lamp) = uv_flood(glow, uv_lamp_enu, view.daylight);
    let opacity = pane_opacity(part.role, part_draw.opacity);
    let [r, g, b] = material.diffuse_rgb;
    let block = DrawBlock {
        clip_from_part: (clip_from_enu * enu_from_part).as_mat4(),
        enu_from_part: enu_from_part.as_mat4(),
        base_color: [r, g, b, opacity],
        emissive: if kind == KIND_SCREEN {
            let light = screen_radiance(view.daylight);
            [light, light, light, material.metallic]
        } else {
            let [r, g, b] = part_draw.emission_of(&material);
            let [gr, gg, gb] = glow;
            [r + gr, g + gg, b + gb, material.metallic]
        },
        params: draw_block::draw_params(part, part_draw, kind, xforms.seated),
        sun: [
            view.sun_enu.x as f32,
            view.sun_enu.y as f32,
            view.sun_enu.z as f32,
            xforms.cabin_daylight,
        ],
        detail: xforms.readout.unwrap_or_else(|| part.detail.uniform_rows()),
        display,
        lamp,
    };
    (
        enu_from_part.w_axis.truncate().length(),
        PackedDraw {
            asset,
            part_index: part_draw.part_index,
            translucent,
            double_sided: part.double_sided || translucent || xforms.interior_shell,
            casts_shadow: false,
            dial_detail: part.role.is_dial_detail(),
            cabin_occluder: xforms.interior_shell && !translucent,
            exterior_windshield: false,
            post_weather: false,
            uniform: block,
        },
    )
}

/// Luminous paint glows only under the ultraviolet flood lamp a pilot
/// switches on at dusk: the glow's radiance at the lamp's reference
/// distance, and the shader's `lamp` row (the lamp's position in the slot's
/// ENU frame and how far it is turned up). A part without luminous paint
/// gets `w = -1`, and so does one on an airframe without a lamp, whose glow
/// is then scaled here alone.
fn uv_flood(glow: [f32; 3], lamp: Option<DVec3>, daylight: f32) -> ([f32; 3], [f32; 4]) {
    let level = 1.0 - daylight;
    let radiant = glow.map(|c| c * LUMINOUS_RADIANCE);
    match lamp {
        Some(p) if glow.iter().any(|c| *c > 0.0) => {
            (radiant, [p.x as f32, p.y as f32, p.z as f32, level])
        }
        _ => (radiant.map(|c| c * level), [0.0, 0.0, 0.0, -1.0]),
    }
}

fn screen_radiance(daylight: f32) -> f32 {
    SCREEN_RADIANCE * (SCREEN_NIGHT_SHARE + (1.0 - SCREEN_NIGHT_SHARE) * daylight)
}

// Cap the haze of ordinary cabin glazing. Dense sun filters need their
// authored absorption in glass() to attenuate the sky behind the blade.
fn pane_opacity(role: PartRole, opacity: f32) -> f32 {
    if role == PartRole::CabinGlass && opacity < 0.70 {
        opacity.min(0.28)
    } else {
        opacity
    }
}
