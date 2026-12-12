//! Weather hub command dispatch for [`FlightApp`].

use tracing::info;
use winit::event_loop::EventLoopProxy;

use super::super::AppEvent;
use super::FlightApp;
use crate::error::AppSimError;
use crate::esc_menu::MenuCommand;
use crate::flight::Flight;
use crate::platform;
use crate::weather_rig::StartupWeatherConfig;

impl FlightApp {
    /// Initialises the simulation with optional CLI startup weather and icing overrides.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "native CLI startup presets")
    )]
    pub fn new_with_startup_weather(
        proxy: EventLoopProxy<AppEvent>,
        host: platform::Host,
        startup: Option<StartupWeatherConfig>,
    ) -> Result<Self, AppSimError> {
        let mut flight = Flight::new()?;
        let sky_mode = startup.as_ref().and_then(|c| c.sky_mode);
        if let Some(cfg) = startup.as_ref() {
            flight.apply_startup_weather(cfg)?;
        }
        let mut app = Self::with_flight(proxy, host, flight)?;
        if let Some(mode) = sky_mode {
            app.sky.set_mode(mode);
        }
        Ok(app)
    }

    /// Enter free flight directly with the scene's aircraft, fleet and initial camera.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn new_in_scene(
        proxy: EventLoopProxy<AppEvent>,
        host: platform::Host,
        flight: Flight,
        view: sim_scenario::OperatorViewportMode,
        sky: Option<sim_navigate::SkyTimeMode>,
    ) -> Result<Self, AppSimError> {
        let mut app = Self::with_flight(proxy, host, flight)?;
        app.startup_view = Some(view);
        app.after_spawn();
        if let Some(mode) = sky {
            app.sky.set_mode(mode);
        }
        Ok(app)
    }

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
            MenuCommand::CycleWiperMode => {
                let mode = self.flight.cycle_wiper_mode();
                info!(?mode, "cycled cockpit windshield wiper");
            }
            MenuCommand::ToggleClearViewScreen => {
                let on = self.flight.toggle_clear_view_screen();
                info!(on, "toggled heated Clear View Screen disc");
            }
            MenuCommand::ToggleRainRepellent => {
                let on = self.flight.toggle_rain_repellent();
                info!(on, "toggled hydrophobic windshield rain repellent");
            }
            MenuCommand::StepWeatherParam(param, step) => {
                self.flight.step_weather_param(param, step);
            }
            _ => return false,
        }
        true
    }
}
