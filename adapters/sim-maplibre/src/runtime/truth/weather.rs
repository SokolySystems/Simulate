//! Weather state synchronization & per-slot GPU uniform packing for [`TruthSceneMap`].

use std::collections::BTreeMap;

use maplibre::headless::ViewSlotId;
use sim_render::WeatherRenderFrame;

use super::{TruthSceneFrame, TruthSceneMap, sun_in_anchor_enu};
use crate::weather_pass::WeatherSlotFrame;
use crate::{ConformalFrameStamp, SlotCameraRole};

impl TruthSceneMap {
    /// Updates the GPU volumetric cloud, precipitation, fog, and windshield weather state.
    pub fn set_weather(&mut self, weather: WeatherRenderFrame) {
        self.weather = weather;
    }

    pub(super) fn slot_weather_frame(
        &self,
        slot: ViewSlotId,
        stamp: &ConformalFrameStamp,
        frame: &TruthSceneFrame<'_>,
    ) -> WeatherSlotFrame {
        let ownship_role = frame
            .ownship_camera_roles
            .iter()
            .find(|(role_slot, _)| *role_slot == slot)
            .map_or(SlotCameraRole::External, |(_, role)| *role);
        let is_cockpit_view = matches!(
            ownship_role,
            SlotCameraRole::CockpitInterior | SlotCameraRole::PilotEye
        );
        let (sun_enu, daylight) = sun_in_anchor_enu(stamp, self.sun_ecef);
        let eff_daylight = attenuate_daylight(daylight, self.weather);
        WeatherSlotFrame::build(stamp, sun_enu, eff_daylight, self.weather, is_cockpit_view)
    }

    pub(super) fn publish_weather_draws(&self, draws: BTreeMap<ViewSlotId, WeatherSlotFrame>) {
        if let Ok(mut shared) = self.weather_draws.try_borrow_mut() {
            *shared = draws;
        }
    }
}

pub(super) fn attenuate_daylight(daylight: f32, weather: WeatherRenderFrame) -> f32 {
    if weather.is_clear() {
        return daylight;
    }
    let overcast = 1.0 - 0.55 * weather.overcast_ambient_dim.clamp(0.0, 1.0);
    (daylight * overcast + 0.45 * weather.lightning_flash.clamp(0.0, 1.0)).clamp(0.0, 1.5)
}
