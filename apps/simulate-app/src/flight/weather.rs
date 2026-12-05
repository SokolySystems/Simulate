//! Live weather controls, telemetry, baro QNH sync, and GPU frame assembly on [`Flight`].

use glam::DVec3;
use sim_atmosphere::{AtmosphereField, AtmosphereSample, GeoidStandardAtmosphere};
use sim_core::AntiIceControls;
use sim_geo::{BodyEllipsoid, LocalFrame, UtcTime, ecef_to_geodetic};
use sim_render::WeatherRenderFrame;
use sim_weather::WeatherPreset;

use super::Flight;
use crate::esc_menu::Step;
use crate::esc_menu::view::{WeatherParamId, WeatherStatus};
use crate::weather_rig::SharedWeatherField;

impl Flight {
    /// Snapshot of current weather, METAR, wind triangle, icing, and anti-ice telemetry.
    #[must_use]
    pub fn weather_status(&self) -> WeatherStatus {
        let state = self.display_vehicle_state();
        let pos = ecef_to_geodetic(state.position_ecef);
        let utc = self.current_utc_or_epoch();
        let (hdg_deg, tas_m_s) = heading_and_tas(
            &state,
            &self.weather.shared(),
            self.weather.effective_utc(utc),
        );
        self.weather.telemetry_status(
            "KDOV",
            &pos,
            utc,
            hdg_deg,
            tas_m_s,
            self.sensors.altimeter_setting_hpa(),
        )
    }

    /// Evaluates the GPU volumetric [`WeatherRenderFrame`] for `observer_fixed_m`.
    #[must_use]
    pub fn weather_render_frame(&self, observer_fixed_m: DVec3) -> WeatherRenderFrame {
        if self.world().body() != BodyEllipsoid::WGS84 {
            return WeatherRenderFrame::CLEAR;
        }
        let state = self.display_vehicle_state();
        let pos = ecef_to_geodetic(observer_fixed_m);
        let utc = self.current_utc_or_epoch();
        let eff_utc = self.weather.effective_utc(utc);
        let sample = self.sample_weather_at(&pos, eff_utc);
        let tas = airspeed_m_s(&state, &sample);
        let rel_wind_ned = sample.wind_ned_m_s + sample.weather.gust_ned_m_s;
        let wind_cam = [
            rel_wind_ned.x as f32,
            rel_wind_ned.y as f32,
            rel_wind_ned.z as f32,
        ];
        self.weather
            .build_render_frame(&pos, utc, tas, wind_cam, false)
    }

    /// Selects curated weather `preset` anchored at the current aircraft location and UTC.
    pub fn select_weather_preset(&mut self, preset: WeatherPreset) {
        let pos = ecef_to_geodetic(self.vehicle_state().position_ecef);
        let utc = self.current_utc_or_epoch();
        self.weather.select_preset(preset, &pos, utc);
    }

    /// Cycles curated weather presets and returns the newly selected preset.
    pub fn cycle_weather_preset(&mut self, step: Step) -> WeatherPreset {
        let pos = ecef_to_geodetic(self.vehicle_state().position_ecef);
        let utc = self.current_utc_or_epoch();
        self.weather.cycle_preset(step, &pos, utc)
    }

    /// Steps one live custom weather parameter.
    pub fn step_weather_param(&mut self, param: WeatherParamId, step: Step) {
        let pos = ecef_to_geodetic(self.vehicle_state().position_ecef);
        let utc = self.current_utc_or_epoch();
        self.weather.step_custom_param(param, step, &pos, utc);
    }

    /// Toggles dynamic time-evolving weather vs frozen atmospheric state.
    pub fn toggle_weather_dynamic(&mut self) -> bool {
        let utc = self.current_utc_or_epoch();
        self.weather.toggle_dynamic(utc)
    }

    /// Returns the local ambient QNH (hPa) and updates the onboard sensor bus Kollsman setting.
    pub fn sync_baro_qnh(&mut self) -> f64 {
        let pos = ecef_to_geodetic(self.vehicle_state().position_ecef);
        let utc = self.weather.effective_utc(self.current_utc_or_epoch());
        let sample = self.sample_weather_at(&pos, utc);
        let qnh_hpa = (sample.weather.sea_level_pressure_pa / 100.0).clamp(940.0, 1_060.0);
        self.sensors.set_altimeter_setting_hpa(qnh_hpa);
        qnh_hpa
    }

    /// Toggles electric pitot probe heat on both weather physics and JSBSim system controls.
    pub fn toggle_pitot_heat(&mut self) -> bool {
        let on = self.weather.toggle_pitot_heat();
        self.update_system_controls(|sys| sys.pitot_heat = on);
        on
    }

    /// Toggles carburetor / alternate air heat on both weather physics and JSBSim system controls.
    pub fn toggle_carb_heat(&mut self) -> bool {
        let on = self.weather.toggle_carb_heat();
        self.update_system_controls(|sys| sys.carb_heat = on);
        on
    }

    /// Toggles structural, propeller, and windshield de-ice on both weather physics and JSBSim.
    pub fn toggle_airframe_deice(&mut self) -> bool {
        let on = self.weather.toggle_deice();
        self.update_system_controls(|sys| sys.deice_active = on);
        on
    }

    /// Toggles all aircraft anti-ice systems together.
    pub fn toggle_all_anti_ice(&mut self) -> AntiIceControls {
        let c = self.weather.toggle_all_anti_ice();
        self.update_system_controls(|sys| {
            sys.pitot_heat = c.pitot_heat;
            sys.carb_heat = c.carb_heat;
            sys.deice_active = c.airframe_deice;
        });
        c
    }

    pub(super) fn step_weather_after_physics(&mut self, dt_s: f64) {
        let state = self.vehicle_state();
        let pos = ecef_to_geodetic(state.position_ecef);
        let utc = self.weather.effective_utc(self.current_utc_or_epoch());
        let sample = self.sample_weather_at(&pos, utc);
        let tas = airspeed_m_s(&state, &sample);
        self.sensors.observe_air_data(sample.pressure_pa, tas);
        self.weather.step_visuals(dt_s, &sample, tas);
    }

    fn current_utc_or_epoch(&self) -> UtcTime {
        self.sim_epoch()
            .utc_at(self.now())
            .unwrap_or_else(|_| UtcTime::from_unix_seconds(1_780_000_000.0))
    }

    fn sample_weather_at(&self, pos: &sim_geo::Geodetic, utc: UtcTime) -> AtmosphereSample {
        self.weather
            .shared()
            .sample(pos, utc)
            .or_else(|_| GeoidStandardAtmosphere::new().sample(pos, utc))
            .unwrap_or(AtmosphereSample {
                temperature_k: 288.15,
                pressure_pa: 101_325.0,
                density_kg_m3: 1.225,
                speed_of_sound_m_s: 340.294,
                wind_ned_m_s: DVec3::ZERO,
                composition: sim_atmosphere::GasComposition::earth_dry_air(),
                weather: sim_atmosphere::WeatherState::CLEAR,
            })
    }
}

fn airspeed_m_s(state: &sim_core::VehicleState, sample: &AtmosphereSample) -> f64 {
    let geo = ecef_to_geodetic(state.position_ecef);
    let wind_ecef =
        LocalFrame::at(&geo).ned_to_ecef() * (sample.wind_ned_m_s + sample.weather.gust_ned_m_s);
    (state.velocity_ecef - wind_ecef).length()
}

fn heading_and_tas(
    state: &sim_core::VehicleState,
    weather: &SharedWeatherField,
    utc: UtcTime,
) -> (f64, f64) {
    let geo = ecef_to_geodetic(state.position_ecef);
    let frame = LocalFrame::at(&geo);
    let fwd_ecef = state.attitude * DVec3::X;
    let fwd_ned = frame.ecef_to_ned_vector(fwd_ecef);
    let hdg_deg = fwd_ned.y.atan2(fwd_ned.x).to_degrees().rem_euclid(360.0);
    let tas = weather.sample(&geo, utc).map_or_else(
        |_| state.velocity_ecef.length(),
        |s| airspeed_m_s(state, &s),
    );
    (hdg_deg, tas)
}
