//! Articulated OpenUSD aircraft asset composition (`openusd` + `openusd-schemas`),
//! per-camera-role kinematic evaluation, per-tail livery composition, and `.usda` scene export.

use std::sync::Arc;

use glam::{DMat4, DVec3};
use openusd::ar::AssetBuffer;
use sim_core::AirframeArticulation;

use crate::MapAdapterError;

mod builtin;
mod cabin_light;
mod controls;
mod dials;
mod export;
mod finish;
mod gear;
mod joints;
mod livery_compose;
mod livery_loader;
mod loader;
mod occlusion;
mod probe_map;
mod procedural;
mod resolver;
mod roles;
mod runtime_packs;
mod skin;
#[cfg(test)]
mod tests;

pub use builtin::BuiltinAirframe;
#[cfg(test)]
use builtin::embedded_c172_usdc;
pub use cabin_light::WindowLight;
pub use controls::{ControlChannel, ControlJoint};
pub(crate) use dials::{BANDS, LiveFace, faces_of, live_place};
pub use dials::{DisplayAtlas, LIVE_FACE_BAND_PX, LIVE_FACE_PX};
pub use export::{UsdCameraSample, UsdRunwaySample, UsdSceneExportInput, export_scene_usda};
pub use finish::{Relief, SootStreak, SurfaceDetail};
pub(crate) use resolver::EmbeddedUsdResolver;
use roles::role_visible_to_camera;
pub use roles::{PartRole, SlotCameraRole};
pub use skin::{SkinFormat, SkinMap, SkinTextures};

/// Decoded `UsdPreviewSurface` PBR material parameters for GPU shading.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PbrMaterial {
    /// Linear base/diffuse reflectance RGB in `[0, 1]`.
    pub diffuse_rgb: [f32; 3],
    /// Linear emissive radiance RGB.
    pub emissive_rgb: [f32; 3],
    /// Metallic factor in `[0, 1]`.
    pub metallic: f32,
    /// Perceptual roughness in `[0, 1]`.
    pub roughness: f32,
    /// Rest opacity in `[0, 1]` (`< 1.0` selects the translucent pass).
    pub opacity: f32,
}

impl Default for PbrMaterial {
    fn default() -> Self {
        Self {
            diffuse_rgb: [0.85, 0.87, 0.90],
            emissive_rgb: [0.0, 0.0, 0.0],
            metallic: 0.1,
            roughness: 0.35,
            opacity: 1.0,
        }
    }
}

/// How a part's surface is coloured beyond its material.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PartSurface {
    /// Its material alone.
    #[default]
    Material,
    /// Painted by the asset's baked [`SkinTextures`], sampled through texture coordinates.
    Skin,
    /// Printed from the asset's [`DisplayAtlas`]: `uv` `0..1` maps onto `uv_rect`.
    Display {
        /// Where the part's texture sits in the atlas.
        uv_rect: [f32; 4],
        /// Linear colour of the luminous paint's glow.
        glow_rgb: [f32; 3],
    },
    /// A lit screen: its picture, on the atlas's `uv_rect`, is the light it gives off.
    Screen {
        /// Where the picture sits in the atlas.
        uv_rect: [f32; 4],
    },
    /// A wire of `radius_m`. Where it is thinner than a line of the picture it is drawn a
    /// line wide and as faint as the share of that line it covers, so it never breaks up.
    Strand {
        /// Radius of the wire, metres.
        radius_m: f32,
    },
    /// Painted all over in luminous paint glowing `glow_rgb` under the cockpit's lamps.
    Luminous {
        /// Linear colour of the glow.
        glow_rgb: [f32; 3],
    },
}

/// Interleaved GPU-ready vertex extracted from a composed OpenUSD `UsdGeomMesh`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UsdMeshVertex {
    /// Prim-local position `(x_right, y_fwd, z_up)` in metres.
    pub position: [f32; 3],
    /// Prim-local unit normal `(nx, ny, nz)`.
    pub normal: [f32; 3],
    /// Texture / polar coordinate `(u, v)` from `primvars:st`.
    pub uv: [f32; 2],
    /// Baked ambient occlusion (`1.0` fully open), scaling sky and environment light.
    pub occlusion: f32,
    /// Prim-local unit tangent along increasing `u`, `w` bitangent handedness (`±1`).
    pub tangent: [f32; 4],
    /// Baked daylight through the windows of an enclosed cabin; outdoors, the sky hidden by
    /// the airframe itself.
    pub window: WindowLight,
}

impl UsdMeshVertex {
    /// The tangent of a vertex whose part samples no tangent-space map.
    pub const NO_TANGENT: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
}

/// One articulated mesh part decoded from a composed OpenUSD aircraft stage.
#[derive(Clone, Debug)]
pub struct UsdMeshPart {
    /// Full composed USD prim path (e.g. `/C172/ControlSurfaces/FlapLeft/Surface`).
    pub prim_path: String,
    /// Semantic articulation role.
    pub role: PartRole,
    /// Resolved `UsdPreviewSurface` material.
    pub material: PbrMaterial,
    /// Whether backfaces should be rendered (`UsdGeomGprim.doubleSided`).
    pub double_sided: bool,
    /// Rest transform from mesh-local space to aircraft root (`+X` right, `+Y` fwd, `+Z` up).
    pub rest_to_aircraft: DMat4,
    /// Optional custom hinge axis (`sim:hingeAxis`, e.g. swept rudder hinge).
    pub custom_hinge_axis: Option<DVec3>,
    /// The [`sim_core::InstrumentNeedles`] channel an instrument part follows.
    pub needle_channel: Option<usize>,
    /// The joints a [`PartRole::CockpitControl`] moves on, outermost first.
    pub control_joints: Vec<ControlJoint>,
    /// Procedural paint finish: panel seams, weathering and soot.
    pub detail: SurfaceDetail,
    /// What colours the surface beyond the material.
    pub surface: PartSurface,
    /// Triangulated vertex buffer.
    pub vertices: Vec<UsdMeshVertex>,
    /// Triangle index buffer (`0..vertices.len()`).
    pub indices: Vec<u32>,
}

/// Evaluated per-frame transform and shading state for one [`UsdMeshPart`].
#[derive(Clone, Copy, Debug)]
pub struct UsdPartDraw {
    /// Index into [`UsdAircraftAsset::parts`].
    pub part_index: usize,
    /// Transform from part-local coordinates to aircraft root (`+X` right, `+Y` fwd, `+Z` up).
    pub part_to_aircraft: DMat4,
    /// Effective opacity after RPM blade/disc crossfade and camera-role filtering.
    pub opacity: f32,
    /// Dynamic emissive multiplier (e.g. flashing anti-collision fin beacon).
    pub emissive_scale: f32,
    /// Propeller phase angle in radians (`[0, TAU)`) for procedural shutter-blur wedges.
    pub prop_phase_rad: f32,
    /// Blade pitch at three quarters radius in radians for the projected blur.
    pub blade_pitch_rad: f32,
    /// Azimuthal shutter-exposure blur angle in radians for the spinning propeller disc.
    pub shutter_blur_rad: f32,
    /// Whether this draw is the procedural motion-blurred propeller disc.
    pub is_prop_disc: bool,
}

/// Composed OpenUSD aircraft model ready for GPU upload and kinematic evaluation.
#[derive(Clone, Debug)]
pub struct UsdAircraftAsset {
    parts: Vec<UsdMeshPart>,
    radius_m: f32,
    lowest_z_m: f32,
    skin: Option<Arc<SkinTextures>>,
    display_atlas: Option<Arc<DisplayAtlas>>,
    live_screens: dials::LiveScreens,
    uv_flood_lamp_m: Option<DVec3>,
    enclosed_cabin: bool,
}

impl UsdAircraftAsset {
    /// Decodes and composes an OpenUSD aircraft stage from in-memory `.usdc` or `.usda` bytes.
    pub fn from_usd_bytes(
        identifier: &str,
        bytes: impl Into<AssetBuffer>,
    ) -> Result<Self, MapAdapterError> {
        loader::load_aircraft(
            identifier,
            EmbeddedUsdResolver::single(identifier, bytes.into()),
            None,
            None,
        )
    }

    /// Composes the stage rooted at `root` from static-keyed in-memory layers.
    pub fn from_usd_layers(
        root: &str,
        layers: impl IntoIterator<Item = (&'static str, AssetBuffer)>,
    ) -> Result<Self, MapAdapterError> {
        Self::from_usd_layers_owned(root, layers.into_iter().map(|(k, v)| (k.to_owned(), v)))
    }

    /// Composes the stage rooted at `root` from runtime-named in-memory layers.
    pub fn from_usd_layers_owned(
        root: &str,
        layers: impl IntoIterator<Item = (String, AssetBuffer)>,
    ) -> Result<Self, MapAdapterError> {
        Self::compose_layers(root, layers, None)
    }

    /// The package supplies validated instrument bindings for the stage's
    /// display surfaces. A bare stage has no authority to choose a pack.
    fn compose_layers_with_donor(
        root: &str,
        layers: impl IntoIterator<Item = (String, AssetBuffer)>,
        instruments: Option<&sim_pack::InstrumentPackDocument>,
        donor: Option<&UsdAircraftAsset>,
    ) -> Result<Self, MapAdapterError> {
        let mut resolver = EmbeddedUsdResolver::default();
        for (name, bytes) in layers {
            resolver.insert(&name, bytes);
        }
        loader::load_aircraft_with_donor(
            &resolver::normalize_asset_key(root),
            resolver,
            None,
            donor,
            instruments,
        )
    }

    fn compose_layers(
        root: &str,
        layers: impl IntoIterator<Item = (String, AssetBuffer)>,
        instruments: Option<&sim_pack::InstrumentPackDocument>,
    ) -> Result<Self, MapAdapterError> {
        Self::compose_layers_with_donor(root, layers, instruments, None)
    }

    pub(crate) fn from_parts(parts: Vec<UsdMeshPart>) -> Self {
        let radius_m = occlusion::bounding_radius(&parts);
        let lowest_z_m = occlusion::lowest_point_z(&parts);
        Self {
            parts,
            radius_m,
            lowest_z_m,
            skin: None,
            display_atlas: None,
            live_screens: Default::default(),
            uv_flood_lamp_m: None,
            enclosed_cabin: false,
        }
    }

    /// Daylight adaptation for eyes looking around a shaded cabin. An open
    /// cockpit, exterior view or external surface keeps the scene exposure.
    pub(crate) fn cabin_daylight(
        &self,
        part: PartRole,
        camera: SlotCameraRole,
        daylight: f32,
    ) -> f32 {
        if self.enclosed_cabin
            && matches!(
                camera,
                SlotCameraRole::CockpitInterior | SlotCameraRole::PilotEye
            )
            && part.is_cabin()
        {
            daylight
        } else {
            0.0
        }
    }

    /// The baked skin its [`PartSurface::Skin`] parts sample.
    #[must_use]
    pub fn skin(&self) -> Option<&Arc<SkinTextures>> {
        self.skin.as_ref()
    }

    /// Where the cockpit's ultraviolet flood lamp sits, aircraft frame, if present.
    #[must_use]
    pub fn uv_flood_lamp_m(&self) -> Option<DVec3> {
        self.uv_flood_lamp_m
    }

    /// The screens a host draws on, by name, with the width and height of each picture in
    /// pixels.
    pub fn live_screens(&self) -> impl Iterator<Item = (&str, [u32; 2])> {
        self.live_screens
            .iter()
            .map(|(name, size)| (name.as_str(), *size))
    }

    /// The printed faces its [`PartSurface::Display`] parts sample.
    #[must_use]
    pub fn display_atlas(&self) -> Option<&Arc<DisplayAtlas>> {
        self.display_atlas.as_ref()
    }

    /// An airframe whose vertices carry ambient occlusion baked from its own rest pose.
    pub(crate) fn airframe(name: &str, mut parts: Vec<UsdMeshPart>) -> Self {
        let started = web_time::Instant::now();
        occlusion::bake(&mut parts);
        let vertices: usize = parts.iter().map(|p| p.vertices.len()).sum();
        tracing::info!(
            name,
            vertices,
            elapsed_ms = started.elapsed().as_secs_f64() * 1e3,
            "baked airframe ambient occlusion"
        );
        Self::from_parts(parts)
    }

    /// An airframe whose occlusion comes from `baked`, a table baked ahead of time, or
    /// from a bake here when there is none or it does not fit the parts.
    pub(crate) fn airframe_with_occlusion(
        name: &str,
        mut parts: Vec<UsdMeshPart>,
        baked: Option<&[u8]>,
    ) -> Self {
        if let Some(table) = baked {
            if occlusion::apply_baked(&mut parts, table) {
                return Self::from_parts(parts);
            }
            tracing::error!(
                name,
                bytes = table.len(),
                "baked ambient occlusion does not fit the airframe; baking it now"
            );
        }
        Self::airframe(name, parts)
    }

    /// Height of the lowest rest-pose vertex on the aircraft `+Z` axis, in metres.
    #[must_use]
    pub fn lowest_point_z_m(&self) -> f32 {
        self.lowest_z_m
    }

    /// Radius about the aircraft origin enclosing every rest-pose vertex, in metres.
    #[must_use]
    pub fn bounding_radius_m(&self) -> f32 {
        self.radius_m
    }

    /// Ordered mesh parts in the composed aircraft stage.
    #[must_use]
    pub fn parts(&self) -> &[UsdMeshPart] {
        &self.parts
    }

    /// Total triangle count across all composed parts.
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.parts.iter().map(|p| p.indices.len() / 3).sum()
    }

    /// Evaluates articulated part transforms and camera-role visibility for one frame.
    #[must_use]
    pub fn evaluate_draws(
        &self,
        articulation: &AirframeArticulation,
        camera_role: SlotCameraRole,
    ) -> Vec<UsdPartDraw> {
        self.evaluate_draws_exposed(articulation, camera_role, Self::DISPLAY_SHUTTER_S)
    }

    /// Exposure over which a turning propeller smears for the eye or a display camera.
    pub const DISPLAY_SHUTTER_S: f64 = 1.0 / 60.0;

    /// [`Self::evaluate_draws`] for a camera whose shutter stays open `shutter_s` seconds.
    #[must_use]
    pub fn evaluate_draws_exposed(
        &self,
        articulation: &AirframeArticulation,
        camera_role: SlotCameraRole,
        shutter_s: f64,
    ) -> Vec<UsdPartDraw> {
        self.evaluate_draws_with_poses(articulation, camera_role, shutter_s, |_| None)
    }

    /// [`Self::evaluate_draws_exposed`] applying optional USD airframe-frame delta transforms
    /// from `pose_override(part_index)` in place of `sim:control*` joint evaluation.
    pub(crate) fn evaluate_draws_with_poses(
        &self,
        articulation: &AirframeArticulation,
        camera_role: SlotCameraRole,
        shutter_s: f64,
        pose_override: impl Fn(usize) -> Option<DMat4>,
    ) -> Vec<UsdPartDraw> {
        let mount_vib = joints::mount_vibration_matrix(articulation.engine_vibration_rad);
        let mut draws = Vec::with_capacity(self.parts.len());
        // Keep the unpowered lens visible by reflection alone. The electrical
        // controls scale emission from zero to the existing full-power levels.
        let beacon_emissive = lamp_emission(articulation.lights.beacon_flash_norm, 2.70);
        let land_emissive = lamp_emission(articulation.lights.landing_light_norm, 3.28);

        for (part_index, part) in self.parts.iter().enumerate() {
            if !role_visible_to_camera(part.role, camera_role) {
                continue;
            }
            if (part.needle_channel.is_some() || matches!(part.role, PartRole::InstrumentPlate(_)))
                && !dials::instrument_part_shown(part, &articulation.instrument_needles)
            {
                continue;
            }
            if gear::gear_part_stowed(part, articulation) {
                continue;
            }
            let engine_idx = joints::engine_index_for_path(&part.prim_path);
            let prop_vis = articulation.propeller_visual_for_engine(engine_idx, shutter_s);
            let (opacity, emissive_scale, is_prop_disc) = match part.role {
                PartRole::PropellerBlades => (prop_vis.blade_opacity, 1.0, false),
                PartRole::PropellerDisc => (prop_vis.disc_opacity, 1.0, true),
                PartRole::BeaconLight => (part.material.opacity, beacon_emissive, false),
                PartRole::LandingLight => (part.material.opacity, land_emissive, false),
                _ => (part.material.opacity, 1.0, false),
            };
            if opacity <= 0.005 {
                continue;
            }
            let part_to_aircraft = if let Some(delta) = pose_override(part_index) {
                mount_vib * delta * part.rest_to_aircraft
            } else if joints::part_may_articulate(part) {
                mount_vib * part.rest_to_aircraft * joints::joint_delta_matrix(part, articulation)
            } else {
                mount_vib * part.rest_to_aircraft
            };
            draws.push(UsdPartDraw {
                part_index,
                part_to_aircraft,
                opacity,
                emissive_scale,
                // Positive Y rotation moves the +X blade towards -Z in disc UV.
                prop_phase_rad: if is_prop_disc
                    && (part.prim_path.starts_with("/P38g/")
                        || part.prim_path.starts_with("/Wp3d/"))
                {
                    (-prop_vis.phase_rad).rem_euclid(std::f32::consts::TAU)
                } else {
                    prop_vis.phase_rad
                },
                blade_pitch_rad: prop_vis.blade_angle_deg.to_radians(),
                shutter_blur_rad: prop_vis.shutter_blur_angle_rad,
                is_prop_disc,
            });
        }
        draws
    }
}

fn lamp_emission(power: f64, peak: f32) -> f32 {
    if power.is_finite() {
        peak * power.clamp(0.0, 1.0) as f32
    } else {
        0.0
    }
}
