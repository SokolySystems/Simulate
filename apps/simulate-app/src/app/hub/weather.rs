//! Weather hub command dispatch for [`FlightApp`].

use tracing::info;

use super::FlightApp;
use crate::esc_menu::MenuCommand;

impl FlightApp {
    /// Handles a weather hub command, returning `true` when consumed.
    pub(super) fn apply_weather_command(&mut self, command: MenuCommand) -> bool {
        match command {
            MenuCommand::WeatherPreset(preset) => {
                self.flight.select_weather_preset(preset);
                info!(?preset, "selected weather preset");
            }
            MenuCommand::ToggleWeatherDynamic => {
                let dynamic = self.flight.toggle_weather_dynamic();
                info!(dynamic, "toggled dynamic weather evolution");
            }
            MenuCommand::SyncWeatherQnh => {
                let qnh_hpa = self.flight.sync_baro_qnh();
                if let Some(rig) = self.cockpit_rig.as_mut() {
                    rig.set_baro_hpa(&mut self.flight, qnh_hpa);
                }
                info!(qnh_hpa, "synchronized barometric altimeter to local QNH");
            }
            MenuCommand::TogglePitotHeat => {
                let on = self.flight.toggle_pitot_heat();
                info!(on, "toggled pitot heat");
            }
            MenuCommand::ToggleCarbHeat => {
                let on = self.flight.toggle_carb_heat();
                info!(on, "toggled carburetor heat");
            }
            MenuCommand::ToggleAirframeDeice => {
                let on = self.flight.toggle_airframe_deice();
                info!(on, "toggled airframe de-ice");
            }
            MenuCommand::StepWeatherParam(param, step) => {
                self.flight.step_weather_param(param, step);
            }
            _ => return false,
        }
        true
    }
}
