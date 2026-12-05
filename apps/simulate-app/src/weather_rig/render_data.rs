//! Preset baselines, custom parameter steppers, and telemetry formatting helpers.

use glam::DVec3;
use sim_atmosphere::{
    AtmosphereSample, CloudKind, CloudLayerSample, GasComposition, IcingRegime, PrecipitationKind,
    RunwaySurfaceCondition, WeatherState,
};
use sim_core::IcingEffects;
use sim_render::CloudLayerRender;
use sim_weather::{CustomWeatherParams, WeatherPreset};

use crate::esc_menu::Step;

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
