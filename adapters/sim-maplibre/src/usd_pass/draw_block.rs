//! Per-part uniforms shared by direct and reflected aircraft draws.

use super::{AssetKey, DRAW_BYTES};
use crate::{
    ConformalFrameStamp,
    pose::{anchor_enu_from_local_enu, local_enu_from_geodetic},
};
use glam::{DMat3, DMat4, DQuat, DVec3, Mat4};
use maplibre::headless::Placement3d;
use sim_geo::{Geodetic, LocalFrame};

/// One packed draw of one part in one slot.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PackedDraw {
    pub(crate) asset: AssetKey,
    pub(crate) part_index: usize,
    pub(crate) translucent: bool,
    pub(crate) double_sided: bool,
    /// Ownship's opaque parts fill the slot's shadow map.
    pub(crate) casts_shadow: bool,
    /// The small dial stack can be omitted from the water mirror.
    pub(crate) dial_detail: bool,
    pub(crate) cabin_occluder: bool,
    /// Exterior cockpit/canopy glazing on ownship that receives windshield rain & ice.
    pub(crate) exterior_windshield: bool,
    /// Ownship translucent parts drawn after weather/clouds/tonemap so clouds never paint over
    /// the reflector gunsight reticle, canopy glazing, or spinning propeller blur.
    pub(crate) post_weather: bool,
    pub(crate) uniform: DrawBlock,
}

/// The shader's `Draw` block, packed little-endian without `unsafe`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DrawBlock {
    pub(crate) clip_from_part: Mat4,
    pub(crate) enu_from_part: Mat4,
    pub(crate) base_color: [f32; 4],
    pub(crate) emissive: [f32; 4],
    pub(crate) params: [f32; 4],
    pub(crate) sun: [f32; 4],
    /// [`crate::SurfaceDetail`] rows: panel pitch and weathering, then soot.
    pub(crate) detail: [[f32; 4]; 2],
    /// Where a display part's `uv` lands in the atlas, `[u0, v0, du, dv]`.
    /// Negative w instead encodes a loaded wheel plane in local metres.
    pub(crate) display: [f32; 4],
    /// The ultraviolet flood lamp lighting the part's luminous paint: its
    /// position in the slot's ENU frame and level, `w < 0` for none.
    /// Without a lamp, y carries rain on exposed paint. A survey
    /// flash uses x for intensity and w = −2.
    pub(crate) lamp: [f32; 4],
}

impl DrawBlock {
    pub(crate) fn to_le_bytes(&self) -> [u8; DRAW_BYTES] {
        let floats = self
            .clip_from_part
            .to_cols_array()
            .into_iter()
            .chain(self.enu_from_part.to_cols_array())
            .chain(self.base_color)
            .chain(self.emissive)
            .chain(self.params)
            .chain(self.sun)
            .chain(self.detail.into_iter().flatten())
            .chain(self.display)
            .chain(self.lamp);
        let mut out = [0_u8; DRAW_BYTES];
        for (chunk, value) in out.as_chunks_mut::<4>().0.iter_mut().zip(floats) {
            *chunk = value.to_le_bytes();
        }
        out
    }
}

/// The `params` row: roughness or disc pitch, propeller phase or how far the eye sits inside
/// with the part, grain pitch or shutter blur, and the shader's draw kind.
pub(super) fn draw_params(
    part: &crate::UsdMeshPart,
    part_draw: &crate::UsdPartDraw,
    kind: f32,
    seated: f32,
) -> [f32; 4] {
    let material = part.material;
    [
        if part_draw.is_prop_disc {
            part_draw.blade_pitch_rad
        } else {
            material.roughness
        },
        if part_draw.is_prop_disc {
            part_draw.prop_phase_rad
        } else {
            seated
        },
        if part_draw.is_prop_disc {
            part_draw.shutter_blur_rad
        } else {
            part.detail.grain_pitch_m
        },
        kind,
    ]
}

/// Four printable ASCII codes fit exactly in a 24-bit float mantissa.
/// The shader looks them up in the same alphabet for both radios.
pub(super) fn radio_codes(line: [u8; 16]) -> [f32; 4] {
    let mut words = [0.; 4];
    for (word, bytes) in words.iter_mut().zip(line.as_chunks::<4>().0) {
        let code = bytes.iter().rev().fold(0_u32, |v, &c| {
            v * 64 + u32::from(c.saturating_sub(32).min(63))
        });
        *word = code as f32;
    }
    words
}

/// Model transform from the aircraft's USD axes into the slot's anchor ENU frame.
pub(crate) fn enu_from_aircraft(
    stamp: &ConformalFrameStamp,
    placement: &Placement3d,
) -> Option<DMat4> {
    let geodetic = Geodetic {
        lat_rad: placement.position.latitude.to_radians(),
        lon_rad: placement.position.longitude.to_radians(),
        height_m: placement.altitude_meters + stamp.geoid_undulation_m,
    };
    let offset = local_enu_from_geodetic(stamp, &geodetic, stamp.geoid_undulation_m)?;
    let [x, y, z, w] = placement.orientation.enu_from_body;
    let local_from_body = DMat3::from_quat(DQuat::from_xyzw(x, y, z, w).normalize());
    let anchor_from_local = anchor_enu_from_local_enu(
        stamp,
        placement.position.latitude,
        placement.position.longitude,
    );
    let rotation = anchor_from_local * local_from_body;
    rotation.is_finite().then(|| {
        DMat4::from_cols(
            rotation.x_axis.extend(0.0),
            rotation.y_axis.extend(0.0),
            rotation.z_axis.extend(0.0),
            offset.extend(1.0),
        )
    })
}

/// Direction to the sun in the slot's anchor ENU frame and a daylight factor in `[0, 1]`.
pub(crate) fn sun_in_anchor_enu(stamp: &ConformalFrameStamp, sun_ecef: DVec3) -> (DVec3, f32) {
    let anchor = Geodetic::from_degrees(stamp.anchor.lat_deg, stamp.anchor.lon_deg, 0.0);
    let local = LocalFrame::at(&anchor);
    let sun = sun_ecef.normalize_or(local.up());
    let enu = DVec3::new(
        sun.dot(local.east()),
        sun.dot(local.north()),
        sun.dot(local.up()),
    );
    let t = ((enu.z + 0.05) / 0.25).clamp(0.0, 1.0);
    (enu, (t * t * (3.0 - 2.0 * t)) as f32)
}

pub(super) fn reflections(
    asset: &crate::UsdAircraftAsset,
    inside: bool,
    pose: DMat4,
) -> Option<(&crate::usd_aircraft::gloss::Field, glam::Vec3)> {
    let field = asset.gloss.as_ref().filter(|_| inside)?;
    Some((field, reflection_frame(pose)))
}

/// On a reflecting opaque part, the spare display rectangle holds the
/// ENU-to-cabin rotation (w ≥ 0) and the column plus two. Keep the window
/// fixed in the cabin as a switch moves. The normal still moves with it.
fn reflection_frame(enu_from_aircraft: DMat4) -> glam::Vec3 {
    let q = DQuat::from_mat4(&enu_from_aircraft).normalize().conjugate();
    let v = if q.w < 0. { -q } else { q };
    glam::Vec3::new(v.x as f32, v.y as f32, v.z as f32)
}

impl PackedDraw {
    #[cfg(feature = "survey-light")]
    pub(super) fn survey_flash(&mut self, ownship: bool, range_m: f32) {
        if ownship && range_m > 0. && matches!(self.uniform.lamp, [_, _, _, w] if w < 0.) {
            self.uniform.lamp = [range_m * range_m, 0., 0., -2.];
        }
    }

    /// Apply per-instance visibility and the loaded contact patch to a posed draw.
    pub(super) fn apply_instance(
        &mut self,
        instance: &super::AircraftInstance,
        part: &crate::UsdMeshPart,
        vertical: DVec3,
        part_to_aircraft: DMat4,
    ) {
        if let Some(plane) = part.tread_plane(&instance.articulation, vertical, part_to_aircraft) {
            self.uniform.display = plane.as_vec4().to_array();
        }
        self.casts_shadow = instance.ownship && !self.translucent;
        self.exterior_windshield = super::gpu::is_exterior_windshield(instance.ownship, part);
        self.post_weather = instance.ownship && self.translucent;
    }
}

/// Pack the same atlas codes as a radio. Zero in the last component preserves
/// the legacy radio palette. A negative width denotes reflected ink.
pub(super) fn readout(
    role: crate::PartRole,
    needles: &sim_core::InstrumentNeedles,
) -> Option<[[f32; 4]; 2]> {
    match role {
        crate::PartRole::NavReadout(_)
            if needles.auxiliary.is_some_and(|w| !w.avionics_powered) =>
        {
            Some([[0.; 4]; 2])
        }
        crate::PartRole::NavReadout(input) => {
            Some([radio_codes(input.readout(&needles.analog)), [0.; 4]])
        }
        crate::PartRole::EngineWindow(window) => {
            let line = window.line(needles.auxiliary.as_ref());
            let [r, g, b] = line.rgb;
            let width = f32::from(line.columns);
            Some([
                radio_codes(line.bytes),
                [r, g, b, if line.lit { width } else { -width }],
            ])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::{
        InstrumentNeedles,
        analog::auxiliary::{Warnings, Windows},
    };
    use sim_indicate::analog::auxiliary::Window;

    #[test]
    fn switched_supply_blanks_only_fitted_radio_heads() {
        let mut n = InstrumentNeedles::default();
        let [one, _] = &mut n.analog.receivers;
        one.tuning = sim_core::analog::Tuning::Vhf(108700);
        let role = crate::PartRole::NavReadout(sim_indicate::analog::Input::Nav1);
        let on = readout(role, &n);
        assert!(on.is_some_and(|[codes, _]| codes != [0.; 4]));
        n.auxiliary = Some(Windows::default());
        assert_eq!(readout(role, &n), Some([[0.; 4]; 2]));
        n.auxiliary = Some(Windows {
            avionics_powered: true,
            ..Default::default()
        });
        assert_eq!(readout(role, &n), on);
    }

    #[test]
    fn shunt_panel_uses_reflected_registers_and_emitting_legends() {
        let mut n = InstrumentNeedles::default();
        let hours = crate::PartRole::EngineWindow(Window::Hours);
        let fuel = crate::PartRole::EngineWindow(Window::Fuel);
        assert!(readout(hours, &n).is_some_and(|[codes, _]| codes == [0.; 4]));
        n.auxiliary = Some(Windows {
            oil_tenths: Some(3456),
            warnings: Warnings {
                fuel: [true, false],
                ..Default::default()
            },
            ..Default::default()
        });
        assert!(readout(hours, &n).is_some_and(|[codes, [_, _, _, w]]| codes
            == radio_codes(*b"0345.6          ")
            && w == -6.));
        assert!(readout(fuel, &n).is_some_and(|[codes, [_, _, _, w]]| codes
            == radio_codes(*b"L LOW FUEL      ")
            && w == 12.));
        assert!(readout(crate::PartRole::CabinInterior, &n).is_none());
    }
}
