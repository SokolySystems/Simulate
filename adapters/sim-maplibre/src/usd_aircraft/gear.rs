//! 172S visual suspension. See vehicles/c172s/design/visual.md for the
//! weighing, pressure assumptions and relationship to ground_reactions.
//! Distances here are metres in model axes (+X right, +Y ahead, +Z up).

use super::{PartRole, UsdMeshPart};
use glam::{DMat3, DMat4, DVec3};
use sim_core::AirframeArticulation;

const NOSE_RADIUS: f64 = 0.1775;
const MAIN_RADIUS: f64 = 0.2223;
const FREE_RUN: f64 = 0.640_091_807_868_215;
const FREE_DROP: f64 = 0.3757;

/// Wheel mounts carry the free rolling radius along their spin axis.
/// The traffic asset and earlier layers lack that S-model attribute.
fn wheel(part: &UsdMeshPart, radius: f64) -> bool {
    part.custom_hinge_axis
        .is_some_and(|v| v.abs_diff_eq(DVec3::X * radius, 1e-7))
        && part.prim_path.starts_with("/C172/LandingGear/")
}

fn squash(total: f64, parked: f64) -> f64 {
    // Series springs at the surveyed load. Limit tyre compression past
    // twice that load so the rim never reaches the contact patch.
    (total * 0.022 / parked).clamp(0., 0.044)
}

pub(super) fn nose_stroke(part: &UsdMeshPart, total: f64) -> f64 {
    if wheel(part, NOSE_RADIUS) {
        (total - squash(total, 0.075)).clamp(0., 0.120)
    } else {
        total
    }
}

/// The effective spring chord swings about the sill. The boss at its
/// outboard end remains 132 mm inboard of the wheel centre.
fn chord(side: f64, total: f64) -> (DVec3, f64) {
    let lift = total - squash(total, 0.055);
    let drop = FREE_DROP - lift;
    let run = (FREE_RUN.mul_add(FREE_RUN, FREE_DROP * FREE_DROP) - drop * drop)
        .max(0.)
        .sqrt();
    let turn = side * (drop.atan2(run) - FREE_DROP.atan2(FREE_RUN));
    (DVec3::new(side * (run - FREE_RUN), 0., lift), turn)
}

pub(super) fn main_lift(part: &UsdMeshPart, total: f64) -> DVec3 {
    if wheel(part, MAIN_RADIUS) {
        chord(part.rest_to_aircraft.w_axis.x.signum(), total).0
    } else {
        DVec3::Z * total
    }
}

pub(super) fn spring(part: &UsdMeshPart, total: f64) -> Option<DMat4> {
    let lever = part.custom_hinge_axis?;
    if !part.prim_path.starts_with("/C172/Airframe/") || lever.y.abs() < 0.5 {
        return None;
    }
    let (offset, turn) = chord(-lever.y.signum(), total);
    Some(DMat4::from_translation(offset) * DMat4::from_rotation_y(turn))
}

impl UsdMeshPart {
    /// Loaded tyre plane in mesh coordinates. Supply local vertical in
    /// aircraft axes and the draw transform including steering and spin.
    /// Clamp the tread's dot product with xyz from below by w (metres).
    /// Non-tyres and suspended wheels have no plane.
    pub fn tread_plane(
        &self,
        art: &AirframeArticulation,
        up: DVec3,
        part_to_aircraft: DMat4,
    ) -> Option<glam::DVec4> {
        let [nose, left, right] = art.gear_compression_m;
        let (radius, load, parked) = match self.role {
            PartRole::NoseWheel => (NOSE_RADIUS, nose, 0.075),
            PartRole::WheelLeft => (MAIN_RADIUS, left, 0.055),
            PartRole::WheelRight => (MAIN_RADIUS, right, 0.055),
            _ => return None,
        };
        let tread = self.prim_path.ends_with("/Tire") || self.prim_path.ends_with("/TireSidewall");
        if !tread || load <= 0. || !wheel(self, radius) {
            return None;
        }
        let normal = DMat3::from_mat4(part_to_aircraft)
            .transpose()
            .mul_vec3(up)
            .normalize();
        let height = (radius - squash(load, parked)) * up.z;
        (height > 0.).then(|| normal.extend(-height))
    }
}
