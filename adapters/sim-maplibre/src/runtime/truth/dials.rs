//! Redraw instruments against the last completed cockpit view.
//! Freeze the aircraft placement and light with the view so the instrument
//! bezels stay exactly registered even during rapid turns.

use super::{AircraftSlotView, SlotCameraRole, TruthSceneFrame, TruthSceneMap};
use crate::{
    atmosphere::post::redraw_dials,
    usd_pass::{
        AircraftInstance, AssetKey, DialLayer, UsdPassState, ownship_in, pack_slot_draws,
        sun_in_anchor_enu,
    },
};
use sim_core::InstrumentNeedles;

#[derive(Clone, Copy)]
pub(super) struct PanelEye {
    aircraft: AircraftInstance,
    role: SlotCameraRole,
    asset: AssetKey,
    hide_controls: bool,
    sun: glam::DVec3,
    daylight: f32,
}

impl TruthSceneMap {
    pub(super) fn panel_eye(&self, frame: &TruthSceneFrame<'_>) -> Option<PanelEye> {
        let role = frame
            .ownship_camera_roles
            .iter()
            .find(|(id, _)| *id == self.otw_slot)?
            .1;
        if !matches!(
            role,
            SlotCameraRole::CockpitInterior | SlotCameraRole::PilotEye
        ) {
            return None;
        }
        let aircraft = *ownship_in(frame.aircraft, self.otw_slot)?;
        let library = self.aircraft_library.try_borrow().ok()?;
        let (asset, _) = library.asset_for_instance(true, aircraft.model_id)?;
        let (sun, raw) = sun_in_anchor_enu(frame.otw_stamp.as_ref()?, self.sun_ecef);
        Some(PanelEye {
            aircraft,
            role,
            asset,
            hide_controls: self.hide_cockpit_controls,
            sun,
            daylight: super::weather::attenuate_daylight(raw, self.weather),
        })
    }

    /// Refreshes the physical cockpit dials at a new instrument timestamp.
    /// Returns false if the caller must render a new outside view instead.
    pub fn refresh_dials(&mut self, role: SlotCameraRole, needles: InstrumentNeedles) -> bool {
        self.update_dials(role, needles).is_some()
    }

    fn update_dials(&mut self, role: SlotCameraRole, needles: InstrumentNeedles) -> Option<()> {
        let stamp = self.last_otw_stamp.as_ref()?;
        let mut eye = self
            .panel_eye
            .filter(|eye| role == eye.role && self.hide_cockpit_controls == eye.hide_controls)?;
        let slot = self.otw_slot;
        let world = &self.map.context().world;
        let gpu = world.resources.get::<UsdPassState>()?.gpu.as_ref()?;
        let slot_gpu = gpu.slots.get(&slot)?;
        let library = self.aircraft_library.try_borrow().ok()?;
        let (key, asset) = library.asset_for_instance(true, eye.aircraft.model_id)?;
        if key != eye.asset {
            return None;
        }
        let view = AircraftSlotView {
            stamp,
            sun_enu: eye.sun,
            daylight: eye.daylight,
            ownship_role: role,
            slot,
            shutter_s: self.shutter_s,
            hide_cockpit_controls: eye.hide_controls,
            wipers_on_glass: false,
            rain: 0.,
        };
        eye.aircraft.articulation.instrument_needles = needles;
        let mut draws = pack_slot_draws(&library, &[eye.aircraft], None, &view);
        draws.retain(|d| {
            library.ownship_has_cockpit_override(key, d.part_index)
                || asset.parts().get(d.part_index).is_some_and(|p| {
                    p.role.is_cabin()
                        || (p.role == crate::PartRole::CabinGlass && !d.exterior_windshield)
                })
        });
        let host = self.runtime.host_gpu();
        let device = &host.device;
        let layer = DialLayer::for_slot(
            &mut self.dial_layer,
            device,
            gpu,
            self.otw_size,
            draws.len(),
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("cockpit instrument refresh"),
        });
        let faces = layer.draw(&mut encoder, &host.queue, gpu, slot_gpu, asset, &draws)?;
        if faces.1 == [0; 4] {
            return Some(());
        }
        let output = self.map.view_slot_color_view(slot)?;
        redraw_dials(device, &mut encoder, world, slot, faces, output)?;
        host.queue.submit([encoder.finish()]);
        Some(())
    }
}
