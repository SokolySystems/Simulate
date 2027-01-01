//! What of an aircraft is drawn in one frame, and where: the parts a camera sees, moved
//! by their joints and lit by their lamps.

use glam::DMat4;
use sim_core::AirframeArticulation;

use super::roles::role_visible_to_camera;
use super::{PartRole, PbrMaterial, SlotCameraRole, UsdAircraftAsset, dials, gear, joints};

/// Evaluated per-frame transform and shading state for one [`UsdMeshPart`](super::UsdMeshPart).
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
    /// The colour of a lamp behind the part, whose red, green and blue scale those of its
    /// emission; white for a part that no such lamp lights.
    pub emissive_tint: [f32; 3],
    /// Propeller phase angle in radians (`[0, TAU)`) for procedural shutter-blur wedges.
    pub prop_phase_rad: f32,
    /// Blade pitch at three quarters radius in radians for the projected blur.
    pub blade_pitch_rad: f32,
    /// Azimuthal shutter-exposure blur angle in radians for the spinning propeller disc.
    pub shutter_blur_rad: f32,
    /// Whether this draw is the procedural motion-blurred propeller disc.
    pub is_prop_disc: bool,
}

impl UsdPartDraw {
    /// The linear radiance that a part of `material` gives off in this draw.
    #[must_use]
    pub fn emission_of(&self, material: &PbrMaterial) -> [f32; 3] {
        let ([r, g, b], [tr, tg, tb]) = (material.emissive_rgb, self.emissive_tint);
        [r * tr, g * tg, b * tb].map(|c| c * self.emissive_scale)
    }
}

impl UsdAircraftAsset {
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
        self.evaluate_draws_with_poses(articulation, camera_role, shutter_s, |_| None, |_| None)
    }

    /// [`Self::evaluate_draws_exposed`] applying optional USD airframe-frame delta transforms
    /// from `pose_override(part_index)` in place of `sim:control*` joint evaluation, and the
    /// light of a panel lamp from `lamp_light(part_index)`. A lamp that has none is dark.
    pub(crate) fn evaluate_draws_with_poses(
        &self,
        articulation: &AirframeArticulation,
        camera_role: SlotCameraRole,
        shutter_s: f64,
        pose_override: impl Fn(usize) -> Option<DMat4>,
        lamp_light: impl Fn(usize) -> Option<[f32; 3]>,
    ) -> Vec<UsdPartDraw> {
        let mount_vib = joints::mount_vibration_matrix(articulation.engine_vibration_rad);
        let mut draws = Vec::with_capacity(self.parts.len());
        // Keep the unpowered lens visible by reflection alone. The electrical
        // controls scale emission from zero to the existing full-power levels.
        let lamps = ExteriorLamps::new(articulation);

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
            let lamp = (part.role == PartRole::PanelLamp).then_some(part_index);
            let panel_light = lamp.and_then(&lamp_light);
            let (opacity, emissive_scale, is_prop_disc) = match part.role {
                PartRole::PropellerBlades => (prop_vis.blade_opacity, 1.0, false),
                PartRole::PropellerDisc => (prop_vis.disc_opacity, 1.0, true),
                PartRole::InstrumentPlate(link)
                    if articulation.instrument_needles.analog.travel.is_some() =>
                {
                    (
                        part.material.opacity
                            * link.exposure(&articulation.instrument_needles.analog),
                        1.,
                        false,
                    )
                }
                _ if ExteriorLamps::powered(part) => (
                    part.material.opacity,
                    lamps.emission(part.role, &part.prim_path),
                    false,
                ),
                PartRole::PanelLamp if panel_light.is_none() => (part.material.opacity, 0.0, false),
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
                emissive_tint: panel_light.unwrap_or([1.0; 3]),
                prop_phase_rad: disc_phase(part, is_prop_disc, prop_vis.phase_rad),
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

/// The 172S skin shares materials between independent circuits. Resolve the few
/// emissive parts only, after culling. The pulse envelopes have already been applied.
// Positive Y rotation moves the +X blade towards -Z in disc UV.
fn disc_phase(part: &super::UsdMeshPart, disc: bool, radians: f32) -> f32 {
    if disc && !part.prim_path.starts_with("/X500/") {
        (-joints::shaft_sign(part) as f32 * radians).rem_euclid(std::f32::consts::TAU)
    } else {
        radians
    }
}

struct ExteriorLamps {
    beacon: f32,
    landing: f32,
    taxi: f32,
    navigation: [f32; 3],
    strobes: [f32; 2],
}

impl ExteriorLamps {
    fn powered(part: &super::UsdMeshPart) -> bool {
        matches!(part.role, PartRole::BeaconLight | PartRole::LandingLight)
            || (matches!(part.role, PartRole::Rudder | PartRole::CabinExterior)
                && part.material.emissive_rgb != [0.; 3])
    }

    fn new(art: &AirframeArticulation) -> Self {
        Self {
            beacon: lamp_emission(art.lights.beacon_flash_norm, 2.70),
            landing: lamp_emission(art.lights.landing_light_norm, 3.28),
            taxi: lamp_emission(art.electrical.taxi_norm, 3.28),
            navigation: art.electrical.navigation_norm.map(|v| lamp_emission(v, 1.)),
            strobes: art.electrical.strobe_norm.map(|v| lamp_emission(v, 2.70)),
        }
    }

    fn emission(&self, role: PartRole, path: &str) -> f32 {
        let [port, starboard, white] = self.navigation;
        let [left, right] = self.strobes;
        match path {
            "/C172/Airframe/StrobeLeft" => left,
            "/C172/Airframe/StrobeRight" => right,
            "/C172/Airframe/TaxiLight" => self.taxi,
            "/C172/Airframe/NavLightLeft" => port,
            "/C172/Airframe/NavLightRight" => starboard,
            "/C172/ControlSurfaces/Rudder/Filament" => white,
            _ if role == PartRole::BeaconLight => self.beacon,
            _ if role == PartRole::LandingLight => self.landing,
            _ => 1.,
        }
    }
}
