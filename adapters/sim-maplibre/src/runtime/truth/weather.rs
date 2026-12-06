//! Weather state synchronization, aircraft-locked basis, runway light geometry, and
//! per-slot GPU uniform packing for [`TruthSceneMap`].

use std::collections::BTreeMap;

use glam::{DMat3, DMat4, Mat4};
use maplibre::headless::ViewSlotId;
use sim_geo::Geodetic;
use sim_render::{RunwayLightingVisual, WeatherRenderFrame};
use sim_scenery::LandingRunwayGeometry;

use super::{TruthSceneFrame, TruthSceneMap, sun_in_anchor_enu};
use crate::pose::local_enu_from_geodetic;
use crate::usd_pass::enu_from_aircraft;
use crate::weather_pass::WeatherSlotFrame;
use crate::{ConformalFrameStamp, SlotCameraRole};

impl TruthSceneMap {
    /// Updates the GPU volumetric cloud, precipitation, fog, and windshield weather state.
    pub fn set_weather(&mut self, weather: WeatherRenderFrame) {
        self.weather = weather;
    }

    /// Sets the active runway whose approach, threshold, edge, and PAPI lights glow through fog.
    pub fn set_weather_runway(&mut self, runway: Option<&LandingRunwayGeometry>) {
        self.weather_runway = runway.cloned();
    }

    pub(super) fn slot_weather_frame(
        &self,
        slot: ViewSlotId,
        viewport_px: [u32; 2],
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
            SlotCameraRole::CockpitInterior | SlotCameraRole::PilotEye | SlotCameraRole::HudForward
        );
        let (sun_enu, raw_daylight) = sun_in_anchor_enu(stamp, self.sun_ecef);
        let eff_daylight = attenuate_daylight(raw_daylight, self.weather);
        let night_factor = (1.0 - raw_daylight).clamp(0.0, 1.0);
        let body_from_enu = ownship_body_from_enu(stamp, frame);

        let mut weather = self.weather;
        if let Some(rwy) = self.weather_runway.as_ref().or(frame.polar_runway)
            && let Some(lights) = runway_lighting(stamp, rwy, weather, night_factor)
        {
            weather.runway_lights = lights;
        }
        WeatherSlotFrame::build(
            stamp,
            sun_enu,
            eff_daylight,
            night_factor,
            weather,
            is_cockpit_view,
            body_from_enu,
            [viewport_px[0] as f32, viewport_px[1] as f32],
        )
    }

    pub(super) fn publish_weather_draws(&self, draws: BTreeMap<ViewSlotId, WeatherSlotFrame>) {
        if let Ok(mut shared) = self.weather_draws.try_borrow_mut() {
            *shared = draws;
        }
    }
}

fn ownship_body_from_enu(stamp: &ConformalFrameStamp, frame: &TruthSceneFrame<'_>) -> Mat4 {
    let Some(ownship) = frame.aircraft.iter().find(|a| a.ownship) else {
        return Mat4::IDENTITY;
    };
    let Some(enu_from_body) = enu_from_aircraft(stamp, &ownship.placement) else {
        return Mat4::IDENTITY;
    };
    let enu_rot = DMat3::from_cols(
        enu_from_body.x_axis.truncate(),
        enu_from_body.y_axis.truncate(),
        enu_from_body.z_axis.truncate(),
    );
    DMat4::from_mat3(enu_rot.transpose()).as_mat4()
}

fn runway_lighting(
    stamp: &ConformalFrameStamp,
    rwy: &LandingRunwayGeometry,
    weather: WeatherRenderFrame,
    night_factor: f32,
) -> Option<RunwayLightingVisual> {
    let thr_geo = Geodetic {
        lat_rad: rwy.threshold.lat_rad,
        lon_rad: rwy.threshold.lon_rad,
        height_m: rwy.threshold_elevation_msl_m,
    };
    let far_geo = Geodetic {
        lat_rad: rwy.far_end.lat_rad,
        lon_rad: rwy.far_end.lon_rad,
        height_m: rwy.far_elevation_msl_m,
    };
    let thr_enu = local_enu_from_geodetic(stamp, &thr_geo, 0.0)?;
    let far_enu = local_enu_from_geodetic(stamp, &far_geo, 0.0)?;
    if thr_enu.length() > 22_000.0 && far_enu.length() > 22_000.0 {
        return None;
    }
    let low_vis = ((5_000.0 - weather.visibility_m) / 4_200.0).clamp(0.0, 1.0);
    let intensity = (0.35 + 0.65 * night_factor.max(low_vis)).clamp(0.0, 1.0);
    Some(RunwayLightingVisual {
        active: true,
        threshold_enu_m: [thr_enu.x as f32, thr_enu.y as f32, thr_enu.z as f32],
        far_end_enu_m: [far_enu.x as f32, far_enu.y as f32, far_enu.z as f32],
        width_m: (rwy.width_m as f32).clamp(15.0, 90.0),
        intensity,
    })
}

pub(super) fn attenuate_daylight(daylight: f32, weather: WeatherRenderFrame) -> f32 {
    if weather.is_clear() {
        return daylight;
    }
    let overcast = 1.0 - 0.55 * weather.overcast_ambient_dim.clamp(0.0, 1.0);
    (daylight * overcast + 0.45 * weather.lightning_flash.clamp(0.0, 1.0)).clamp(0.0, 1.5)
}
