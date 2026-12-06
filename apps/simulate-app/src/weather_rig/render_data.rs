//! Preset baselines, custom parameter steppers, and telemetry formatting helpers.

use glam::{DQuat, DVec3};
use sim_atmosphere::{
    AtmosphereSample, CloudKind, CloudLayerSample, GasComposition, IcingRegime, PrecipitationKind,
    RunwaySurfaceCondition, WeatherState,
};
use sim_core::{AirframeArticulation, IcingEffects};
use sim_render::{CloudLayerRender, WindshieldEquipment, WindshieldPropulsionLayout};
use sim_weather::{CustomWeatherParams, WeatherPreset};

use crate::esc_menu::Step;

/// Aircraft-specific propulsion, slipstream, and projected windscreen forces per frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindshieldFlightInputs {
    /// Installed cockpit glass equipment & propulsion geometry for the active airframe.
    pub equipment: WindshieldEquipment,
    /// Centerline propeller slipstream speed over windscreen (`m/s`).
    pub propwash_m_s: f32,
    /// Signed helical propeller slipstream swirl angular velocity (`rad/s`).
    pub prop_swirl_rad_s: f32,
    /// Engine-mount vibration intensity (`0..=1`) agitating pinned water beads.
    pub engine_vibration: f32,
    /// Projected apparent gravity vector on sloped windscreen tangent `(right, up)` (`m/s²`).
    pub glass_gravity_tan: [f32; 2],
    /// Projected free-stream aerodynamic flow on sloped windscreen tangent `(right, up)` (`m/s`).
    pub glass_airflow_tan: [f32; 2],
    /// Depth cutoff (metres) placing cockpit dash, yoke & A-pillars strictly in front of glass.
    pub glass_cutoff_m: f32,
}

impl Default for WindshieldFlightInputs {
    fn default() -> Self {
        Self {
            equipment: WindshieldEquipment::C172_GA,
            propwash_m_s: 0.0,
            prop_swirl_rad_s: 0.0,
            engine_vibration: 0.0,
            glass_gravity_tan: [0.0, -9.81],
            glass_airflow_tan: [0.0, 0.0],
            glass_cutoff_m: 0.92,
        }
    }
}

/// Resolves installed cockpit windshield hardware & propulsion geometry for `aircraft_id`.
#[must_use]
pub fn equipment_for_aircraft(
    aircraft_id: Option<&str>,
    is_rotorcraft: bool,
) -> WindshieldEquipment {
    if is_rotorcraft {
        return WindshieldEquipment::OPEN_UAV;
    }
    match aircraft_id {
        Some("p38g") => WindshieldEquipment::P38G_FIGHTER,
        Some("tu-95ms") => WindshieldEquipment::HEAVY_WIPER_PROP,
        Some("tu-160") => WindshieldEquipment::HEAVY_WIPER_JET,
        _ => WindshieldEquipment::C172_GA,
    }
}

/// Computes momentum-theory centerline propwash, helical swirl, vibration, and body-to-glass
/// tangent forces from live [`AirframeArticulation`], `rel_air_ecef`, `attitude_ecef`, and
/// `specific_force_frd_m_s2`.
#[must_use]
pub fn compute_windshield_inputs(
    equipment: WindshieldEquipment,
    articulation: Option<&AirframeArticulation>,
    attitude_ecef: DQuat,
    rel_air_ecef: DVec3,
    specific_force_frd_m_s2: Option<DVec3>,
    air_density_kg_m3: f64,
    glass_cutoff_m: f32,
) -> WindshieldFlightInputs {
    let v_air_frd = attitude_ecef.inverse() * rel_air_ecef;
    let g_frd = -specific_force_frd_m_s2.unwrap_or(DVec3::new(0.0, 0.0, -9.81));
    let (sin_t, cos_t) = (equipment.windshield_tilt_deg as f64)
        .to_radians()
        .sin_cos();
    // Sloped canopy tangent axes in FRD (`+X` fwd, `+Y` right, `+Z` down):
    // `e_right = +Y`, `e_up = -X * cos(tilt) - Z * sin(tilt)`.
    let project_tan = |v: DVec3| -> [f32; 2] { [v.y as f32, (-v.x * cos_t - v.z * sin_t) as f32] };
    let glass_gravity_tan = project_tan(g_frd);
    let glass_airflow_tan = project_tan(v_air_frd);

    let (propwash_m_s, prop_swirl_rad_s, engine_vibration) = match articulation {
        Some(art) => {
            let vib = (DVec3::from_array(art.engine_vibration_rad).length() / 0.012).clamp(0.0, 1.0)
                as f32;
            if equipment.propulsion_layout == WindshieldPropulsionLayout::SingleNoseTractor {
                let rho = air_density_kg_m3.max(0.25);
                let disc_area_m2 = std::f64::consts::PI * 0.95 * 0.95;
                let v_fwd = (-v_air_frd.x).max(0.0);
                let thrust = art.propeller_thrust_n.max(0.0);
                // Momentum actuator-disc far-wake induced increment: 2 * v_i.
                let dv_slip =
                    0.5 * (-v_fwd + (v_fwd * v_fwd + (2.0 * thrust) / (rho * disc_area_m2)).sqrt());
                let rpm_term = if art.propeller_rpm > 50.0 {
                    art.propeller_rpm * 0.0022
                } else {
                    0.0
                };
                let wash = (2.0 * dv_slip + rpm_term).clamp(0.0, 48.0) as f32;
                let swirl = (art.propeller_sense * (wash as f64 / 13.5).clamp(0.0, 2.8)) as f32;
                (wash, swirl, vib)
            } else {
                (0.0, 0.0, vib)
            }
        }
        None => (0.0, 0.0, 0.0),
    };

    WindshieldFlightInputs {
        equipment,
        propwash_m_s,
        prop_swirl_rad_s,
        engine_vibration,
        glass_gravity_tan,
        glass_airflow_tan,
        glass_cutoff_m,
    }
}

pub(super) const CLEAR_SAMPLE: AtmosphereSample = AtmosphereSample {
    temperature_k: 288.15,
    pressure_pa: 101_325.0,
    density_kg_m3: 1.225,
    speed_of_sound_m_s: 340.294,
    wind_ned_m_s: DVec3::ZERO,
    composition: GasComposition::earth_dry_air(),
    weather: WeatherState::CLEAR,
};

pub(super) fn to_render_cloud(src: &CloudLayerSample) -> CloudLayerRender {
    let kind = match src.layer.kind {
        CloudKind::Stratiform => 0,
        CloudKind::Cumuliform => 1,
        CloudKind::Convective => 2,
        CloudKind::Cirriform => 3,
    };
    CloudLayerRender {
        base_m: src.layer.base_m,
        top_m: src.layer.top_m,
        coverage: src.layer.coverage,
        density_kg_m3: src.density_kg_m3,
        kind,
        phase_offset_m: [0.0, 0.0],
    }
}

pub(super) const fn encode_precip_kind(kind: PrecipitationKind) -> u32 {
    match kind {
        PrecipitationKind::None | PrecipitationKind::Dust => 0,
        PrecipitationKind::Drizzle | PrecipitationKind::Rain => 1,
        PrecipitationKind::FreezingDrizzle | PrecipitationKind::FreezingRain => 2,
        PrecipitationKind::Snow | PrecipitationKind::SnowPellets => 3,
        PrecipitationKind::IcePellets | PrecipitationKind::Hail => 4,
    }
}

pub(super) const fn precip_label(kind: PrecipitationKind) -> &'static str {
    match kind {
        PrecipitationKind::None => "NONE",
        PrecipitationKind::Drizzle => "DZ",
        PrecipitationKind::Rain => "RAIN",
        PrecipitationKind::FreezingDrizzle => "FZDZ",
        PrecipitationKind::FreezingRain => "FZRA",
        PrecipitationKind::Snow => "SNOW",
        PrecipitationKind::SnowPellets => "GRPL",
        PrecipitationKind::IcePellets => "SLEET",
        PrecipitationKind::Hail => "HAIL",
        PrecipitationKind::Dust => "DUST",
    }
}

pub(super) const fn runway_label(rcr: RunwaySurfaceCondition) -> &'static str {
    match rcr {
        RunwaySurfaceCondition::Dry => "DRY",
        RunwaySurfaceCondition::Damp => "DAMP",
        RunwaySurfaceCondition::Wet => "WET",
        RunwaySurfaceCondition::StandingWater => "WATER",
        RunwaySurfaceCondition::Slush => "SLUSH",
        RunwaySurfaceCondition::DrySnow => "DRY SNOW",
        RunwaySurfaceCondition::WetSnow => "WET SNOW",
        RunwaySurfaceCondition::CompactedSnow => "CMP SNOW",
        RunwaySurfaceCondition::Ice => "ICE",
        RunwaySurfaceCondition::WetIce => "WET ICE",
    }
}

pub(super) fn icing_warning_label(w: &WeatherState, icing: &IcingEffects) -> String {
    if icing.pitot_blockage > 0.25 {
        return "PITOT BLOCKED".to_owned();
    }
    if icing.wing_ice_thickness_mm > 5.0 {
        return "SEVERE ICE".to_owned();
    }
    if icing.carb_ice_fraction > 0.2 {
        return "CARB ICE".to_owned();
    }
    match w.icing_regime {
        IcingRegime::SupercooledLargeDroplet => "SLD ICING".to_owned(),
        IcingRegime::Glaze => "GLAZE ICE".to_owned(),
        IcingRegime::Mixed => "MIXED ICE".to_owned(),
        IcingRegime::Rime => "RIME ICE".to_owned(),
        IcingRegime::None => "CLEAR".to_owned(),
    }
}

pub(super) fn step_precip_cycle(c: &mut CustomWeatherParams, step: Step) {
    const STATES: [(PrecipitationKind, f64); 6] = [
        (PrecipitationKind::None, 0.0),
        (PrecipitationKind::Rain, 4.0),
        (PrecipitationKind::Rain, 18.0),
        (PrecipitationKind::Snow, 6.0),
        (PrecipitationKind::FreezingRain, 8.0),
        (PrecipitationKind::Hail, 22.0),
    ];
    let cur = STATES
        .iter()
        .position(|&(k, _)| k == c.precip_kind)
        .unwrap_or(0);
    let next = if step == Step::Next {
        cur.wrapping_add(1) % STATES.len()
    } else {
        cur.wrapping_add(STATES.len() - 1) % STATES.len()
    };
    if let Some(&(k, r)) = STATES.get(next) {
        c.precip_kind = k;
        c.precip_rate_mm_h = r;
        if r > 0.0 {
            c.cloud_coverage = c.cloud_coverage.max(0.7);
        }
    }
}

pub(super) fn step_visibility(c: &mut CustomWeatherParams, step: Step) {
    const LADDER: [f64; 6] = [250.0, 800.0, 2_500.0, 8_000.0, 24_000.0, 80_000.0];
    let nearest = LADDER
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            (*a - c.visibility_m)
                .abs()
                .total_cmp(&(*b - c.visibility_m).abs())
        })
        .map_or(4, |(i, _)| i);
    let next = if step == Step::Next {
        (nearest.saturating_add(1)).min(LADDER.len() - 1)
    } else {
        nearest.saturating_sub(1)
    };
    if let Some(&vis) = LADDER.get(next) {
        c.visibility_m = vis;
    }
}

pub(super) fn baseline_custom_for_preset(
    preset: WeatherPreset,
    prev: CustomWeatherParams,
) -> CustomWeatherParams {
    match preset {
        WeatherPreset::ClearIsa => CustomWeatherParams {
            cloud_coverage: 0.0,
            wind_speed_kt: 0.0,
            visibility_m: 100_000.0,
            turbulence_edr: 0.0,
            ..CustomWeatherParams::default()
        },
        WeatherPreset::FairWeatherCumulus => CustomWeatherParams {
            wind_dir_deg: 240.0,
            wind_speed_kt: 9.0,
            cloud_coverage: 0.35,
            visibility_m: 35_000.0,
            ..CustomWeatherParams::default()
        },
        WeatherPreset::HighPressureHaze => CustomWeatherParams {
            qnh_hpa: 1_024.0,
            surface_temp_c: 29.0,
            visibility_m: 8_000.0,
            ..CustomWeatherParams::default()
        },
        WeatherPreset::CrosswindGusts => CustomWeatherParams {
            wind_dir_deg: 310.0,
            wind_speed_kt: 22.0,
            gust_kt: 12.0,
            turbulence_edr: 0.32,
            ..CustomWeatherParams::default()
        },
        WeatherPreset::OvercastRain => CustomWeatherParams {
            qnh_hpa: 1_001.0,
            surface_temp_c: 11.0,
            cloud_coverage: 0.95,
            precip_kind: PrecipitationKind::Rain,
            precip_rate_mm_h: 9.0,
            visibility_m: 6_000.0,
            turbulence_edr: 0.22,
            ..CustomWeatherParams::default()
        },
        _ => severe_baseline(preset, prev),
    }
}

fn severe_baseline(preset: WeatherPreset, prev: CustomWeatherParams) -> CustomWeatherParams {
    match preset {
        WeatherPreset::LowIfrFog => CustomWeatherParams {
            surface_temp_c: 8.0,
            dewpoint_spread_c: 0.3,
            cloud_coverage: 1.0,
            visibility_m: 400.0,
            ..CustomWeatherParams::default()
        },
        WeatherPreset::WinterIcing => CustomWeatherParams {
            surface_temp_c: -4.0,
            cloud_coverage: 0.95,
            precip_kind: PrecipitationKind::Snow,
            precip_rate_mm_h: 6.0,
            visibility_m: 3_000.0,
            turbulence_edr: 0.24,
            ..CustomWeatherParams::default()
        },
        WeatherPreset::ThunderstormSquall => CustomWeatherParams {
            qnh_hpa: 996.0,
            wind_dir_deg: 280.0,
            wind_speed_kt: 28.0,
            gust_kt: 18.0,
            cloud_coverage: 0.95,
            precip_kind: PrecipitationKind::Hail,
            precip_rate_mm_h: 24.0,
            visibility_m: 2_500.0,
            turbulence_edr: 0.58,
            storm_intensity: 0.9,
            ..CustomWeatherParams::default()
        },
        WeatherPreset::HurricaneEyewall => CustomWeatherParams {
            qnh_hpa: 962.0,
            wind_speed_kt: 65.0,
            gust_kt: 25.0,
            cloud_coverage: 1.0,
            precip_kind: PrecipitationKind::Rain,
            precip_rate_mm_h: 35.0,
            visibility_m: 1_200.0,
            turbulence_edr: 0.68,
            ..CustomWeatherParams::default()
        },
        _ => prev,
    }
}
