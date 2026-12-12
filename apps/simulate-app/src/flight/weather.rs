//! Live weather controls, telemetry, baro QNH sync, and GPU frame assembly on [`Flight`].

use glam::{DQuat, DVec3};
use sim_atmosphere::{AtmosphereField, AtmosphereSample, GeoidStandardAtmosphere};
use sim_core::AntiIceControls;
use sim_geo::{BodyEllipsoid, Geodetic, LocalFrame, UtcTime, ecef_to_geodetic};
use sim_render::{Camera, WeatherRenderFrame, WindshieldEquipment, WindshieldWiperMode};
use sim_weather::WeatherPreset;

use super::Flight;
use super::mode::{FreeSpawn, Mode};
use crate::error::AppSimError;
use crate::esc_menu::Step;
use crate::esc_menu::view::{WeatherParamId, WeatherStatus};
use crate::supervisor_rig::{
    DELAWARE_RUNWAY_BEARING_RAD, DELAWARE_RUNWAY_HEIGHT_M, DELAWARE_RUNWAY_LAT_DEG,
    DELAWARE_RUNWAY_LON_DEG,
};
use crate::vehicles::FreeFlightVehicle;
use crate::weather_rig::{
    SharedWeatherField, StartupVehicle, StartupWeatherConfig, compute_windshield_inputs,
    equipment_for_aircraft,
};

impl Flight {
    /// Installed cockpit windshield hardware & propulsion layout for the active vehicle.
    #[must_use]
    pub fn windshield_equipment(&self) -> WindshieldEquipment {
        let veh = self.free_vehicle();
        let is_rotor = veh == Some(FreeFlightVehicle::AviateX500Direct);
        let id = veh.and_then(|v| self.vehicle_aircraft_id(v));
        equipment_for_aircraft(id, is_rotor)
    }

    /// Returns whether external hangar aircraft `aircraft_id` is loaded in this session.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn has_external_aircraft(&self, aircraft_id: &str) -> bool {
        self.liveries.external_slot_by_id(aircraft_id).is_some()
    }

    fn resolve_startup_vehicle(
        &self,
        veh: StartupVehicle,
    ) -> Result<FreeFlightVehicle, AppSimError> {
        match veh {
            StartupVehicle::C172s => Ok(FreeFlightVehicle::JsbsimC172),
            StartupVehicle::C172p => Ok(FreeFlightVehicle::JsbsimC172p),
            StartupVehicle::P38g => Ok(FreeFlightVehicle::JsbsimP38g),
            StartupVehicle::X500 => Ok(FreeFlightVehicle::AviateX500Direct),
            StartupVehicle::Tu160 => self
                .liveries
                .external_slot_by_id("tu-160")
                .map(FreeFlightVehicle::External)
                .ok_or(AppSimError::ExternalAircraftMissing {
                    aircraft_id: "tu-160",
                }),
            StartupVehicle::Tu95ms => self
                .liveries
                .external_slot_by_id("tu-95ms")
                .map(FreeFlightVehicle::External)
                .ok_or(AppSimError::ExternalAircraftMissing {
                    aircraft_id: "tu-95ms",
                }),
        }
    }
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

    /// Pre-configures startup weather and seeded icing failures before the first rendered frame.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "native CLI startup presets")
    )]
    pub fn apply_startup_weather(&mut self, cfg: &StartupWeatherConfig) -> Result<(), AppSimError> {
        if let Some(veh) = cfg.vehicle {
            self.preferred_vehicle = self.resolve_startup_vehicle(veh)?;
        }
        if let Some(crate::weather_rig::StartupSpawnOverride::Airborne {
            spawn,
            heading_rad,
            field_elev_m,
        }) = cfg.spawn
        {
            self.respawn_free(FreeSpawn::At {
                spawn,
                heading_rad,
                field_elev_m,
            })?;
        } else if cfg.on_ground {
            let base = Geodetic::from_degrees(
                DELAWARE_RUNWAY_LAT_DEG,
                DELAWARE_RUNWAY_LON_DEG,
                DELAWARE_RUNWAY_HEIGHT_M,
            );
            let ground_m = self
                .surface
                .ellipsoidal_ground_m(&base)
                .unwrap_or(DELAWARE_RUNWAY_HEIGHT_M);
            self.respawn_free(FreeSpawn::Ground {
                spawn: Geodetic::from_degrees(
                    DELAWARE_RUNWAY_LAT_DEG,
                    DELAWARE_RUNWAY_LON_DEG,
                    ground_m,
                ),
                heading_rad: DELAWARE_RUNWAY_BEARING_RAD,
                cold: false,
            })?;
        } else {
            self.respawn_free(FreeSpawn::Delaware)?;
        }
        self.seed_startup_weather(cfg);
        Ok(())
    }

    /// Apply weather to an already selected scene without changing its location.
    pub(crate) fn seed_startup_weather(&mut self, cfg: &StartupWeatherConfig) {
        let state = self.vehicle_state();
        let pos = ecef_to_geodetic(state.position_ecef);
        let utc = self.current_utc_or_epoch();
        self.weather
            .set_windshield_equipment(self.windshield_equipment());
        self.weather.apply_startup(cfg, &pos, utc);
        if let Mode::Free { world, .. } = &self.mode
            && let Some(session) = world.session()
        {
            session.block().queue_icing_seed(cfg.icing_seed);
        }
        let eff_utc = self.weather.effective_utc(utc);
        let sample = self.sample_weather_at(&pos, eff_utc);
        let tas = airspeed_m_s(&state, &sample);
        let latched_tas = if cfg.latch_pitot_zero { 0.0 } else { tas };
        self.sensors.seed_icing_blockage(
            sample.pressure_pa,
            latched_tas,
            cfg.icing_seed.pitot_blockage,
            cfg.icing_seed.static_blockage,
        );
    }

    /// Evaluates the GPU volumetric [`WeatherRenderFrame`] for `observer_fixed_m`.
    #[must_use]
    pub fn weather_render_frame(
        &self,
        observer_fixed_m: DVec3,
        is_cockpit_view: bool,
    ) -> WeatherRenderFrame {
        self.eval_weather_frame(observer_fixed_m, None, is_cockpit_view)
    }

    /// Evaluates the GPU volumetric [`WeatherRenderFrame`] using `camera`'s exact pose and
    /// camera-space relative airflow.
    #[must_use]
    pub fn weather_render_frame_for_camera(
        &self,
        camera: &Camera,
        is_cockpit_view: bool,
    ) -> WeatherRenderFrame {
        self.eval_weather_frame(
            camera.pose.position_ecef,
            Some(camera.pose.orientation),
            is_cockpit_view,
        )
    }

    fn eval_weather_frame(
        &self,
        observer_fixed_m: DVec3,
        cam_orientation_ecef: Option<DQuat>,
        is_cockpit_view: bool,
    ) -> WeatherRenderFrame {
        if self.world().body() != BodyEllipsoid::WGS84 {
            return WeatherRenderFrame::CLEAR;
        }
        let state = self.display_vehicle_state();
        let pos = ecef_to_geodetic(observer_fixed_m);
        let utc = self.current_utc_or_epoch();
        let eff_utc = self.weather.effective_utc(utc);
        let sample = self.sample_weather_at(&pos, eff_utc);
        let wind_ecef = LocalFrame::at(&pos).ned_to_ecef()
            * (sample.wind_ned_m_s + sample.weather.gust_ned_m_s);
        let rel_air_ecef = wind_ecef - state.velocity_ecef;
        let tas = rel_air_ecef.length();
        let wind_cam = if let Some(q_cam) = cam_orientation_ecef {
            let v = q_cam.inverse() * rel_air_ecef;
            [v.x as f32, v.y as f32, v.z as f32]
        } else {
            let rel_ned = sample.wind_ned_m_s + sample.weather.gust_ned_m_s;
            [rel_ned.y as f32, -rel_ned.z as f32, tas as f32]
        };
        let glass_cutoff_m = match self.free_vehicle() {
            Some(FreeFlightVehicle::JsbsimP38g) => 0.85,
            _ => 0.92,
        };
        let eq = self.windshield_equipment();
        let articulation = is_cockpit_view.then(|| self.articulation());
        let force = if is_cockpit_view {
            self.specific_force_frd_m_s2()
        } else {
            None
        };
        let glass = compute_windshield_inputs(
            eq,
            articulation.as_ref(),
            state.attitude,
            rel_air_ecef,
            force,
            sample.density_kg_m3,
            glass_cutoff_m,
        );
        self.weather
            .build_render_frame(&pos, utc, tas, wind_cam, is_cockpit_view, glass)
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

    /// Cycles the cockpit mechanical windshield wiper (`Off -> Int -> Slow -> Fast -> Off`).
    pub fn cycle_wiper_mode(&mut self) -> WindshieldWiperMode {
        self.weather
            .set_windshield_equipment(self.windshield_equipment());
        self.weather.cycle_wiper_mode()
    }

    /// Toggles the spinning heated Clear View Screen optical disc.
    pub fn toggle_clear_view_screen(&mut self) -> bool {
        self.weather
            .set_windshield_equipment(self.windshield_equipment());
        self.weather.toggle_clear_view_screen()
    }

    /// Toggles hydrophobic pneumatic rain repellent on the cockpit windshield.
    pub fn toggle_rain_repellent(&mut self) -> bool {
        self.weather
            .set_windshield_equipment(self.windshield_equipment());
        self.weather.toggle_rain_repellent()
    }

    /// Configures windshield devices and optionally snaps the wiper arm mid-sweep for renders.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(dead_code, reason = "showcase snapshot setup")
    )]
    pub fn configure_windshield_devices(
        &mut self,
        wiper_mode: WindshieldWiperMode,
        clear_view_screen: bool,
        rain_repellent: bool,
        defrost_progress: f32,
        snap_mid_sweep: bool,
    ) {
        self.weather
            .set_windshield_equipment(self.windshield_equipment());
        self.weather.configure_windshield_devices(
            wiper_mode,
            clear_view_screen,
            rain_repellent,
            defrost_progress,
            snap_mid_sweep,
        );
    }

    pub(super) fn step_weather_after_physics(&mut self, dt_s: f64) {
        self.weather
            .set_windshield_equipment(self.windshield_equipment());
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

#[cfg(test)]
mod tests {
    use sim_atmosphere::RunwaySurfaceCondition;
    use sim_core::TickSpan;

    use super::*;
    use crate::sensor_bus::SensorErrors;
    use crate::weather_rig::IcingFailureCase;

    #[test]
    fn startup_icing_cases_activate_distinct_failures_and_cockpit_windshield() {
        let mut flight = Flight::new().expect("flight");
        flight
            .apply_startup_weather(&IcingFailureCase::PitotZeroDrop.config())
            .expect("pitot zero");
        let obs = flight.vehicle_state().position_ecef;
        assert!(flight.weather_render_frame(obs, true).is_cockpit_view);
        assert!(!flight.weather_render_frame(obs, false).is_cockpit_view);
        assert!(flight.weather_render_frame(obs, true).windshield_frost >= 0.25);

        flight
            .step_mode(
                TickSpan::from_ticks(1_000_000),
                Default::default(),
                1.0 / 60.0,
            )
            .expect("step");
        let zero_air = flight
            .sensors
            .air_data_in(
                flight.now(),
                flight.current_utc_or_epoch(),
                &flight.vehicle_state(),
                &SensorErrors::default(),
                &flight.weather.shared(),
            )
            .expect("air data");
        assert!(zero_air.value.true_airspeed_m_s < 1.0);

        flight
            .apply_startup_weather(&IcingFailureCase::SevereAirframeSld.config())
            .expect("severe sld");
        let wx = flight.weather_status();
        assert!(wx.wing_ice_mm > 25.0);
        assert!(
            flight
                .weather_render_frame(flight.vehicle_state().position_ecef, true)
                .windshield_frost
                > 0.8
        );

        flight
            .apply_startup_weather(&IcingFailureCase::CarbIcePowerLoss.config())
            .expect("carb ice");
        assert_eq!(flight.weather_status().icing_warning, "CARB ICE");
        assert_eq!(
            flight
                .weather_render_frame(flight.vehicle_state().position_ecef, true)
                .windshield_frost,
            0.0
        );

        flight
            .apply_startup_weather(&IcingFailureCase::IcyRunwayBraking.config())
            .expect("icy runway");
        assert!(flight.spawned_on_ground());
        assert_eq!(
            flight.weather_status().rcr_code,
            RunwaySurfaceCondition::Ice.rcr_code()
        );

        // C172 and P-38G never expose a windshield wiper or Clear View Screen; C172 generates
        // centerline propwash when thrusting whereas wing-propped P-38G has zero center wash.
        assert!(!flight.windshield_equipment().has_wiper);
        assert!(!flight.toggle_clear_view_screen());
        assert_eq!(flight.cycle_wiper_mode(), WindshieldWiperMode::Off);
        let c172_frame = flight.weather_render_frame(flight.vehicle_state().position_ecef, true);
        assert!(!c172_frame.windshield.equipment.has_wiper);
        let p38_cfg = StartupWeatherConfig {
            vehicle: Some(StartupVehicle::P38g),
            preset: WeatherPreset::OvercastRain,
            ..StartupWeatherConfig::default()
        };
        flight.apply_startup_weather(&p38_cfg).expect("p38 rain");
        let p38_frame = flight.weather_render_frame(flight.vehicle_state().position_ecef, true);
        assert!(!p38_frame.windshield.equipment.has_wiper);
        assert_eq!(p38_frame.windshield.propwash_m_s, 0.0);
    }
}
