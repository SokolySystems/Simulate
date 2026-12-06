//! Interactive weather controller, atmosphere provider, phenomena extractor, and
//! windshield hardware optics state for `simulate-app`.

use sim_atmosphere::{
    AtmosphereField, AtmosphereSample, CloudField, GeoidStandardAtmosphere, WeatherState,
};
use sim_core::{AntiIceControls, IcingEffects};
use sim_geo::{Geodetic, UtcTime};
use sim_render::{
    MAX_RENDER_CLOUD_LAYERS, WeatherRenderFrame, WindshieldEquipment, WindshieldOpticsFrame,
    WindshieldWiperMode,
};
use sim_weather::{
    CustomWeatherParams, WeatherPreset, WeatherWorld, solve_wind_triangle, synthesize_metar,
};

use crate::esc_menu::Step;
use crate::esc_menu::view::{WeatherParamId, WeatherStatus};
use phenomena::{WiperKinematics, extract_visual_phenomena};
use render_data::{
    CLEAR_SAMPLE, baseline_custom_for_preset, encode_precip_kind, icing_warning_label,
    precip_label, runway_label, step_precip_cycle, step_visibility, to_render_cloud,
};
pub use render_data::{WindshieldFlightInputs, compute_windshield_inputs, equipment_for_aircraft};

mod phenomena;
mod render_data;
mod shared;
#[cfg_attr(
    target_arch = "wasm32",
    allow(dead_code, reason = "native CLI startup presets")
)]
mod startup;
#[cfg(test)]
mod tests;

pub use shared::SharedWeatherField;
#[cfg(any(not(target_arch = "wasm32"), test))]
pub use startup::IcingFailureCase;
#[cfg(not(target_arch = "wasm32"))]
pub use startup::showcases::WeatherShowcaseCase;
#[cfg(not(target_arch = "wasm32"))]
pub use startup::{StartupCliAction, parse_startup_args};
#[cfg_attr(
    target_arch = "wasm32",
    allow(dead_code, reason = "native CLI startup presets")
)]
pub use startup::{StartupSpawnOverride, StartupVehicle, StartupWeatherConfig};

const KNOTS_PER_M_S: f64 = 1.943_844_492_440_6;
const METRES_PER_FOOT: f64 = 0.3048;

/// Interactive owner of the simulator's live weather, presets, anti-ice, and windshield effects.
#[derive(Debug)]
pub struct WeatherRig {
    shared: SharedWeatherField,
    preset: WeatherPreset,
    custom: CustomWeatherParams,
    dynamic_evolution: bool,
    frozen_utc: Option<UtcTime>,
    anti_ice: AntiIceControls,
    pub(super) windshield_wetness: f32,
    pub(super) latest_icing: IcingEffects,
    pub(super) wiper: WiperKinematics,
    pub(super) clear_view_screen: bool,
    pub(super) rain_repellent: bool,
    pub(super) defrost_progress: f32,
    pub(super) equipment: WindshieldEquipment,
    pub(super) reset_epoch: u32,
    sim_time_s: f32,
}

impl Default for WeatherRig {
    fn default() -> Self {
        Self::new()
    }
}

impl WeatherRig {
    /// Starts in calm [`WeatherPreset::ClearIsa`] parity mode.
    #[must_use]
    pub fn new() -> Self {
        Self {
            shared: SharedWeatherField::default(),
            preset: WeatherPreset::ClearIsa,
            custom: CustomWeatherParams::default(),
            dynamic_evolution: true,
            frozen_utc: None,
            anti_ice: AntiIceControls::default(),
            windshield_wetness: 0.0,
            latest_icing: IcingEffects::NONE,
            wiper: WiperKinematics::default(),
            clear_view_screen: false,
            rain_repellent: false,
            defrost_progress: 0.0,
            equipment: WindshieldEquipment::C172_GA,
            reset_epoch: 0,
            sim_time_s: 0.0,
        }
    }

    /// Handle passed into `PlantBlock` and vehicles.
    #[must_use]
    pub fn shared(&self) -> SharedWeatherField {
        self.shared.clone()
    }

    /// Active weather preset.
    #[cfg(test)]
    #[must_use]
    pub const fn preset(&self) -> WeatherPreset {
        self.preset
    }

    /// Applies `preset` anchored at `(anchor, utc)`.
    pub fn select_preset(&mut self, preset: WeatherPreset, anchor: &Geodetic, utc: UtcTime) {
        self.preset = preset;
        let world = if preset == WeatherPreset::Custom {
            WeatherWorld::from_custom(&self.custom, anchor, utc)
        } else {
            self.custom = baseline_custom_for_preset(preset, self.custom);
            let mut built = WeatherWorld::from_preset(preset, anchor, utc);
            if !self.dynamic_evolution && preset != WeatherPreset::ClearIsa {
                built.frozen_utc = Some(self.frozen_utc.unwrap_or(utc));
            }
            built
        };
        self.shared.replace(world);
    }

    /// Cycles to the next or previous preset and returns it.
    pub fn cycle_preset(&mut self, step: Step, anchor: &Geodetic, utc: UtcTime) -> WeatherPreset {
        let next = match step {
            Step::Next => self.preset.next(),
            Step::Prev => self.preset.prev(),
        };
        self.select_preset(next, anchor, utc);
        next
    }

    /// Adjusts a live custom parameter and switches to [`WeatherPreset::Custom`].
    pub fn step_custom_param(
        &mut self,
        param: WeatherParamId,
        step: Step,
        anchor: &Geodetic,
        utc: UtcTime,
    ) {
        let dir = if step == Step::Next { 1.0 } else { -1.0 };
        match param {
            WeatherParamId::Qnh => {
                self.custom.qnh_hpa = (self.custom.qnh_hpa + 2.0 * dir).clamp(960.0, 1_045.0);
            }
            WeatherParamId::Temp => {
                self.custom.surface_temp_c =
                    (self.custom.surface_temp_c + 2.0 * dir).clamp(-35.0, 45.0);
            }
            WeatherParamId::WindDir => {
                self.custom.wind_dir_deg =
                    (self.custom.wind_dir_deg + 15.0 * dir).rem_euclid(360.0);
            }
            WeatherParamId::WindSpd => {
                self.custom.wind_speed_kt =
                    (self.custom.wind_speed_kt + 5.0 * dir).clamp(0.0, 80.0);
            }
            WeatherParamId::CloudCov => {
                self.custom.cloud_coverage =
                    (self.custom.cloud_coverage + 0.15 * dir as f32).clamp(0.0, 1.0);
            }
            WeatherParamId::Precip => step_precip_cycle(&mut self.custom, step),
            WeatherParamId::Visibility => step_visibility(&mut self.custom, step),
            WeatherParamId::Turbulence => {
                self.custom.turbulence_edr =
                    (self.custom.turbulence_edr + 0.08 * dir).clamp(0.0, 0.72);
            }
        }
        self.custom.dynamic_evolution = self.dynamic_evolution;
        self.preset = WeatherPreset::Custom;
        let world = WeatherWorld::from_custom(&self.custom, anchor, utc);
        self.shared.replace(world);
    }

    /// Toggles dynamic UTC-driven synoptic/convective evolution vs frozen weather.
    pub fn toggle_dynamic(&mut self, current_utc: UtcTime) -> bool {
        self.dynamic_evolution = !self.dynamic_evolution;
        self.frozen_utc = (!self.dynamic_evolution).then_some(current_utc);
        self.custom.dynamic_evolution = self.dynamic_evolution;
        let mut world = (*self.shared.world()).clone();
        world.frozen_utc = self.frozen_utc;
        self.shared.replace(world);
        self.dynamic_evolution
    }

    /// Returns `frozen_utc` when dynamic evolution is paused, otherwise `utc`.
    #[must_use]
    pub const fn effective_utc(&self, utc: UtcTime) -> UtcTime {
        match self.frozen_utc {
            Some(frozen) if !self.dynamic_evolution => frozen,
            _ => utc,
        }
    }

    /// Toggles electric pitot probe heating.
    pub fn toggle_pitot_heat(&mut self) -> bool {
        self.anti_ice.pitot_heat = !self.anti_ice.pitot_heat;
        self.shared.set_anti_ice(self.anti_ice);
        self.anti_ice.pitot_heat
    }

    /// Toggles carburetor / alternate induction air heat.
    pub fn toggle_carb_heat(&mut self) -> bool {
        self.anti_ice.carb_heat = !self.anti_ice.carb_heat;
        self.shared.set_anti_ice(self.anti_ice);
        self.anti_ice.carb_heat
    }

    /// Toggles structural, prop, and windshield de-ice systems together.
    pub fn toggle_deice(&mut self) -> bool {
        let next = !self.anti_ice.airframe_deice;
        self.anti_ice.airframe_deice = next;
        self.anti_ice.prop_deice = next;
        self.anti_ice.windshield_heat = next;
        self.shared.set_anti_ice(self.anti_ice);
        next
    }

    /// Toggles all aircraft anti-ice systems together (`pitot`, `carb`, `de-ice`).
    pub fn toggle_all_anti_ice(&mut self) -> AntiIceControls {
        let next = !self.anti_ice.any_primary_on();
        self.anti_ice = AntiIceControls::all(next);
        self.shared.set_anti_ice(self.anti_ice);
        self.anti_ice
    }

    /// Records the latest accumulated icing telemetry from `PlantBlock`.
    pub const fn set_latest_icing(&mut self, icing: IcingEffects) {
        self.latest_icing = icing;
    }

    /// Advances visual precipitation wetness, wiper kinematics, defroster, and phase over `dt_s`.
    pub fn step_visuals(&mut self, dt_s: f64, sample: &AtmosphereSample, tas_m_s: f64) {
        if !dt_s.is_finite() || dt_s <= 0.0 {
            return;
        }
        let dt = dt_s as f32;
        self.sim_time_s = (self.sim_time_s + dt).rem_euclid(3_600.0);
        let wetting = if sample.weather.precip_kind.wets_windshield() {
            ((sample.weather.precip_rate_mm_h / 18.0) as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let dry_rate = 0.08 + (tas_m_s.clamp(0.0, 90.0) / 140.0) as f32;
        if wetting > 0.01 {
            let rate = wetting * 0.45 * dt;
            self.windshield_wetness =
                (self.windshield_wetness + rate).clamp(0.0, wetting.max(0.25));
        } else {
            self.windshield_wetness = (self.windshield_wetness - dry_rate * dt).max(0.0);
        }
        self.wiper.step(dt, wetting);
        if self.anti_ice.windshield_heat {
            self.defrost_progress = (self.defrost_progress + 0.14 * dt).clamp(0.0, 1.0);
        } else {
            self.defrost_progress = (self.defrost_progress - 0.08 * dt).max(0.0);
        }
    }

    fn windshield_optics_frame(&self, glass: WindshieldFlightInputs) -> WindshieldOpticsFrame {
        let eq = glass.equipment;
        let has_glass = eq != WindshieldEquipment::OPEN_UAV;
        let wiper_mode = if has_glass && eq.has_wiper {
            self.wiper.mode
        } else {
            WindshieldWiperMode::Off
        };
        WindshieldOpticsFrame {
            equipment: eq,
            wetness: if has_glass {
                self.windshield_wetness
            } else {
                0.0
            },
            rime_frost: if has_glass {
                self.latest_icing.windshield_frost
            } else {
                0.0
            },
            glaze_ice: if has_glass {
                self.latest_icing.windshield_glaze
            } else {
                0.0
            },
            defrost_progress: if eq.has_defroster {
                self.defrost_progress
            } else {
                0.0
            },
            propwash_m_s: glass.propwash_m_s,
            prop_swirl_rad_s: glass.prop_swirl_rad_s,
            engine_vibration: glass.engine_vibration,
            glass_gravity_tan: glass.glass_gravity_tan,
            glass_airflow_tan: glass.glass_airflow_tan,
            wiper_mode,
            wiper_angle_rad: if eq.has_wiper {
                self.wiper.angle_rad
            } else {
                0.0
            },
            wiper_sweep_norm: if eq.has_wiper {
                self.wiper.sweep_norm
            } else {
                0.0
            },
            wiper_sweep_dir: if eq.has_wiper {
                self.wiper.sweep_dir
            } else {
                0.0
            },
            wiper_wake_strength: if eq.has_wiper {
                self.wiper.wake_strength
            } else {
                0.0
            },
            clear_view_screen: eq.has_clear_view_screen && self.clear_view_screen,
            rain_repellent: eq.supports_rain_repellent && self.rain_repellent,
            reset_epoch: self.reset_epoch,
            glass_cutoff_m: glass.glass_cutoff_m,
        }
    }

    /// Builds the GPU [`WeatherRenderFrame`] matching what physics and displays sample.
    #[must_use]
    pub fn build_render_frame(
        &self,
        pos: &Geodetic,
        utc: UtcTime,
        tas_m_s: f64,
        wind_rel_cam: [f32; 3],
        is_cockpit_view: bool,
        glass: WindshieldFlightInputs,
    ) -> WeatherRenderFrame {
        let world = self.shared.world();
        let optics = self.windshield_optics_frame(glass);
        if self.preset == WeatherPreset::ClearIsa
            && world.phenomena.is_empty()
            && self.latest_icing.is_none()
            && optics.is_clear()
        {
            return WeatherRenderFrame::CLEAR;
        }
        let eff_utc = self.effective_utc(utc);
        let air = world.sample_air(pos, eff_utc).ok();
        let layers = world.sample_layers(pos, eff_utc);
        let mut clouds = [WeatherRenderFrame::CLEAR.clouds[0]; MAX_RENDER_CLOUD_LAYERS];
        let mut count = 0_u32;
        let mut max_cov = 0.0_f32;
        let mut in_cloud = 0.0_f32;
        let alt_m = pos.height_m as f32;
        for (dst, src) in clouds.iter_mut().zip(layers.iter()) {
            *dst = to_render_cloud(src);
            max_cov = max_cov.max(src.layer.coverage);
            if alt_m >= src.layer.base_m && alt_m <= src.layer.top_m && src.layer.coverage >= 0.45 {
                in_cloud = in_cloud.max(src.layer.coverage);
            }
            count = count.wrapping_add(1);
        }
        let w = air.as_ref().map_or(WeatherState::CLEAR, |a| a.weather);
        let flash = if w.lightning_flash_rate_per_min > 0.5 {
            let phase = ((self.sim_time_s * 1.7).sin() * (self.sim_time_s * 4.3).cos()).max(0.0);
            phase.powi(6) * ((w.lightning_flash_rate_per_min / 20.0) as f32).clamp(0.15, 1.0)
        } else {
            0.0
        };
        let (storms, storm_count, hurricane) =
            extract_visual_phenomena(&world, pos, eff_utc, self.sim_time_s);
        let overcast = (max_cov * 0.75 + in_cloud * 0.25).clamp(0.0, 1.0);
        WeatherRenderFrame {
            clouds,
            cloud_count: count,
            visibility_m: w.visibility_m.clamp(50.0, 100_000.0) as f32,
            fog_color_linear: [
                0.56 - 0.16 * overcast,
                0.62 - 0.14 * overcast,
                0.70 - 0.12 * overcast,
            ],
            aerosol_optical_depth: w.aerosol_optical_depth as f32,
            precip_kind: encode_precip_kind(w.precip_kind),
            precip_rate_mm_h: w.precip_rate_mm_h as f32,
            wind_relative_camera_m_s: wind_rel_cam,
            airspeed_m_s: tas_m_s as f32,
            windshield_wetness: if optics.equipment == WindshieldEquipment::OPEN_UAV {
                0.0
            } else {
                self.windshield_wetness
            },
            windshield_frost: if optics.equipment == WindshieldEquipment::OPEN_UAV {
                0.0
            } else {
                self.latest_icing.windshield_frost
            },
            windshield: optics,
            storms,
            storm_count,
            hurricane,
            runway_lights: WeatherRenderFrame::CLEAR.runway_lights,
            in_cloud_fraction: in_cloud,
            lightning_flash: flash,
            overcast_ambient_dim: overcast,
            sim_time_s: self.sim_time_s,
            is_cockpit_view,
        }
    }

    /// Assembles the [`WeatherStatus`] snapshot displayed on `HubTab::Weather`.
    #[must_use]
    pub fn telemetry_status(
        &self,
        station: &str,
        pos: &Geodetic,
        utc: UtcTime,
        true_hdg_deg: f64,
        tas_m_s: f64,
        altimeter_hpa: f64,
    ) -> WeatherStatus {
        let eff_utc = self.effective_utc(utc);
        let world = self.shared.world();
        let air = world.sample_air(pos, eff_utc).unwrap_or_else(|_| {
            GeoidStandardAtmosphere::new()
                .sample(pos, eff_utc)
                .unwrap_or(CLEAR_SAMPLE)
        });
        let metar = synthesize_metar(&world, station, pos, eff_utc)
            .unwrap_or_else(|_| "METAR UNAVAILABLE".to_owned());
        let wind_kt = air.wind_ned_m_s.x.hypot(air.wind_ned_m_s.y) * KNOTS_PER_M_S;
        let wind_dir_deg = if wind_kt > 0.5 {
            (-air.wind_ned_m_s.y)
                .atan2(-air.wind_ned_m_s.x)
                .to_degrees()
                .rem_euclid(360.0)
        } else {
            0.0
        };
        let tas_kt = (tas_m_s * KNOTS_PER_M_S).max(95.0);
        let tri = solve_wind_triangle(true_hdg_deg, tas_kt, air.wind_ned_m_s);
        let layers = world.sample_layers(pos, eff_utc);
        let cloud_cov = layers
            .iter()
            .map(|l| l.layer.coverage)
            .fold(0.0_f32, f32::max);
        WeatherStatus {
            preset: self.preset,
            dynamic_evolution: self.dynamic_evolution,
            metar,
            oat_c: air.temperature_k - 273.15,
            dewpoint_c: air.weather.dewpoint_k - 273.15,
            qnh_hpa: air.weather.sea_level_pressure_pa / 100.0,
            altimeter_hpa,
            density_alt_ft: air.density_altitude_m() / METRES_PER_FOOT,
            wind_dir_deg,
            wind_speed_kt: wind_kt,
            wca_deg: tri.wind_correction_deg,
            groundspeed_kt: tri.groundspeed_kt,
            visibility_km: air.weather.visibility_m / 1_000.0,
            precip_label: precip_label(air.weather.precip_kind).to_owned(),
            runway_condition: runway_label(air.weather.runway_condition).to_owned(),
            rcr_code: air.weather.runway_condition.rcr_code(),
            wing_ice_mm: self.latest_icing.wing_ice_thickness_mm,
            icing_warning: icing_warning_label(&air.weather, &self.latest_icing),
            pitot_heat: self.anti_ice.pitot_heat,
            carb_heat: self.anti_ice.carb_heat,
            airframe_deice: self.anti_ice.airframe_deice,
            has_wiper: self.equipment.has_wiper,
            has_clear_view_screen: self.equipment.has_clear_view_screen,
            wiper_mode: if self.equipment.has_wiper {
                self.wiper.mode
            } else {
                WindshieldWiperMode::Off
            },
            clear_view_screen: self.equipment.has_clear_view_screen && self.clear_view_screen,
            rain_repellent: self.equipment.supports_rain_repellent && self.rain_repellent,
            cloud_coverage_pct: (cloud_cov * 100.0).round() as u8,
            precip_rate_mm_h: air.weather.precip_rate_mm_h,
            turbulence_edr: air.weather.turbulence_edr,
        }
    }
}
