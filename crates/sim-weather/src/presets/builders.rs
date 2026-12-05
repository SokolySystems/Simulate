use sim_atmosphere::{
    CloudKind, CloudLayerSample, CloudSample, PrecipitationKind, RunwaySurfaceCondition,
};
use sim_geo::{Geodetic, UtcTime};

use super::CustomWeatherParams;
use crate::assimilation::wind_ned_from_dir_kt;
use crate::ingest::synthetic_mid_atlantic_gateway_bundle;
use crate::storms::{
    ConvectiveCell, DustStorm, Microburst, SquallLine, StormLifecycle, TropicalCyclone,
    WeatherPhenomenon,
};
use crate::synoptic::SynopticConfig;
use crate::thermals::ThermalConfig;
use crate::world::WeatherWorld;

pub(super) fn custom_cloud_layers(params: &CustomWeatherParams) -> Vec<CloudLayerSample> {
    if params.cloud_coverage <= 0.02 {
        return Vec::new();
    }
    let base_m = (params.cloud_base_ft * 0.3048).max(30.0);
    let top_m = base_m + (params.cloud_thickness_ft * 0.3048).max(250.0);
    let kind = if params.storm_intensity > 0.25 {
        CloudKind::Convective
    } else if params.cloud_coverage < 0.65 {
        CloudKind::Cumuliform
    } else {
        CloudKind::Stratiform
    };
    vec![CloudLayerSample {
        layer: CloudSample {
            coverage: params.cloud_coverage.clamp(0.0, 1.0),
            base_m,
            top_m,
            kind,
        },
        density_kg_m3: params.cloud_lwc_kg_m3.max(0.000_05) as f32,
        ice_fraction: if params.surface_temp_c < 0.0 {
            0.35
        } else {
            0.1
        },
        precipitation_shaft: if params.precip_rate_mm_h > 0.5 {
            0.6
        } else {
            0.0
        },
        darkness: if kind == CloudKind::Convective {
            0.75 * params.cloud_coverage
        } else {
            0.25 * params.cloud_coverage
        },
    }]
}

pub(super) fn custom_storm_cell(
    storm_intensity: f64,
    anchor: &Geodetic,
    t0: f64,
) -> WeatherPhenomenon {
    let s = storm_intensity.clamp(0.1, 1.0);
    WeatherPhenomenon::ConvectiveCell(ConvectiveCell {
        center_lat_deg: anchor.lat_rad.to_degrees() + 0.05,
        center_lon_deg: anchor.lon_rad.to_degrees() + 0.05,
        reference_utc_s: t0,
        velocity_ned_m_s: [4.0 * s, 9.0 * s, 0.0],
        core_radius_m: 6_500.0,
        base_m: 700.0,
        top_m: 6_000.0 + 7_500.0 * s,
        peak_updraft_m_s: 16.0 * s,
        peak_downdraft_m_s: 12.0 * s,
        peak_lwc_kg_m3: 0.0018 * s,
        peak_precip_mm_h: 55.0 * s,
        hail_intensity: 0.5 * s,
        lightning_flash_rate_per_min: 18.0 * s,
        lifecycle: StormLifecycle::Mature,
    })
}

pub(super) fn configure_fair_cumulus(mut world: WeatherWorld, base_utc: UtcTime) -> WeatherWorld {
    world.synoptic = SynopticConfig {
        slp_amplitude_pa: 600.0,
        jet_core_m_s: 26.0,
        base_humidity: 0.55,
        base_aerosol_od: 0.05,
        qnh_bias_pa: 525.0,
        temp_bias_k: 4.0,
        wave_drift_deg_per_h: 0.4,
        reference_utc_s: base_utc.unix_seconds(),
    };
    world.thermals = ThermalConfig::SOARING;
    world.overrides.cloud_layers = vec![CloudLayerSample::from_sample(CloudSample {
        coverage: 0.35,
        base_m: 1_350.0,
        top_m: 2_450.0,
        kind: CloudKind::Cumuliform,
    })];
    world.overrides.wind_ned_m_s = Some(wind_ned_from_dir_kt(240.0, 8.0));
    world
}

pub(super) fn configure_haze(mut world: WeatherWorld, base_utc: UtcTime) -> WeatherWorld {
    world.synoptic = SynopticConfig {
        slp_amplitude_pa: 300.0,
        jet_core_m_s: 16.0,
        base_humidity: 0.78,
        base_aerosol_od: 0.85,
        qnh_bias_pa: 1_275.0,
        temp_bias_k: 16.0,
        wave_drift_deg_per_h: 0.15,
        reference_utc_s: base_utc.unix_seconds(),
    };
    world.overrides.visibility_m = Some(6_500.0);
    world.overrides.wind_ned_m_s = Some(wind_ned_from_dir_kt(200.0, 5.0));
    world
}

pub(super) fn configure_crosswind(mut world: WeatherWorld) -> WeatherWorld {
    world.synoptic = SynopticConfig::ACTIVE_BAROCLINIC;
    world.overrides.wind_ned_m_s = Some(wind_ned_from_dir_kt(285.0, 24.0));
    world.overrides.gust_m_s = 7.5;
    world.overrides.turbulence_edr = 0.28;
    world.overrides.cloud_layers = vec![CloudLayerSample::from_sample(CloudSample {
        coverage: 0.45,
        base_m: 1_400.0,
        top_m: 2_800.0,
        kind: CloudKind::Cumuliform,
    })];
    world
}

pub(super) fn configure_overcast_rain(mut world: WeatherWorld) -> WeatherWorld {
    world.synoptic = SynopticConfig {
        qnh_bias_pa: -1_100.0,
        temp_bias_k: -2.0,
        base_humidity: 0.92,
        ..SynopticConfig::ACTIVE_BAROCLINIC
    };
    world.overrides.wind_ned_m_s = Some(wind_ned_from_dir_kt(195.0, 15.0));
    world.overrides.gust_m_s = 3.5;
    world.overrides.precip_kind = PrecipitationKind::Rain;
    world.overrides.precip_rate_mm_h = 8.5;
    world.overrides.visibility_m = Some(4_200.0);
    world.overrides.runway_condition = RunwaySurfaceCondition::Wet;
    world.overrides.cloud_layers = vec![
        CloudLayerSample {
            layer: CloudSample {
                coverage: 0.92,
                base_m: 550.0,
                top_m: 2_800.0,
                kind: CloudKind::Stratiform,
            },
            density_kg_m3: 0.000_55,
            ice_fraction: 0.1,
            precipitation_shaft: 0.55,
            darkness: 0.45,
        },
        CloudLayerSample::from_sample(CloudSample {
            coverage: 0.75,
            base_m: 4_200.0,
            top_m: 6_200.0,
            kind: CloudKind::Stratiform,
        }),
    ];
    world
}

pub(super) fn configure_low_ifr_fog(mut world: WeatherWorld) -> WeatherWorld {
    world.synoptic = SynopticConfig {
        qnh_bias_pa: 800.0,
        temp_bias_k: -6.0,
        base_humidity: 0.99,
        base_aerosol_od: 0.25,
        ..SynopticConfig::CALM_STANDARD
    };
    world.overrides.wind_ned_m_s = Some(wind_ned_from_dir_kt(120.0, 3.0));
    world.overrides.visibility_m = Some(400.0);
    world.overrides.cloud_lwc_kg_m3 = 0.000_35;
    world.overrides.cloud_layers = vec![CloudLayerSample {
        layer: CloudSample {
            coverage: 1.0,
            base_m: 35.0,
            top_m: 450.0,
            kind: CloudKind::Stratiform,
        },
        density_kg_m3: 0.000_45,
        ice_fraction: 0.0,
        precipitation_shaft: 0.0,
        darkness: 0.25,
    }];
    world
}

pub(super) fn configure_winter_icing(mut world: WeatherWorld) -> WeatherWorld {
    world.synoptic = SynopticConfig {
        qnh_bias_pa: -1_600.0,
        temp_bias_k: -19.0,
        base_humidity: 0.94,
        ..SynopticConfig::ACTIVE_BAROCLINIC
    };
    world.overrides.wind_ned_m_s = Some(wind_ned_from_dir_kt(350.0, 18.0));
    world.overrides.precip_kind = PrecipitationKind::FreezingRain;
    world.overrides.precip_rate_mm_h = 3.2;
    world.overrides.snow_depth_m = 0.14;
    world.overrides.runway_condition = RunwaySurfaceCondition::WetSnow;
    world.overrides.cloud_lwc_kg_m3 = 0.000_75;
    world.overrides.droplet_mvd_um = 48.0;
    world.overrides.visibility_m = Some(2_400.0);
    world.overrides.turbulence_edr = 0.20;
    world.overrides.cloud_layers = vec![CloudLayerSample {
        layer: CloudSample {
            coverage: 0.95,
            base_m: 380.0,
            top_m: 3_400.0,
            kind: CloudKind::Stratiform,
        },
        density_kg_m3: 0.000_75,
        ice_fraction: 0.15,
        precipitation_shaft: 0.35,
        darkness: 0.45,
    }];
    world
}

pub(super) fn configure_thunderstorm(
    mut world: WeatherWorld,
    anchor: &Geodetic,
    base_utc: UtcTime,
) -> WeatherWorld {
    let t0 = base_utc.unix_seconds();
    let lat_deg = anchor.lat_rad.to_degrees();
    let lon_deg = anchor.lon_rad.to_degrees();
    world.synoptic = SynopticConfig {
        qnh_bias_pa: -1_800.0,
        temp_bias_k: 6.0,
        base_humidity: 0.88,
        ..SynopticConfig::ACTIVE_BAROCLINIC
    };
    world.overrides.wind_ned_m_s = Some(wind_ned_from_dir_kt(240.0, 22.0));
    world.overrides.gust_m_s = 9.0;
    world.overrides.turbulence_edr = 0.32;
    world.overrides.runway_condition = RunwaySurfaceCondition::StandingWater;
    world.phenomena = vec![
        WeatherPhenomenon::ConvectiveCell(ConvectiveCell {
            center_lat_deg: lat_deg + 0.04,
            center_lon_deg: lon_deg + 0.04,
            reference_utc_s: t0,
            velocity_ned_m_s: [5.0, 12.0, 0.0],
            core_radius_m: 6_500.0,
            base_m: 750.0,
            top_m: 13_200.0,
            peak_updraft_m_s: 16.0,
            peak_downdraft_m_s: 13.0,
            peak_lwc_kg_m3: 0.001_8,
            peak_precip_mm_h: 58.0,
            hail_intensity: 0.65,
            lightning_flash_rate_per_min: 18.0,
            lifecycle: StormLifecycle::Mature,
        }),
        WeatherPhenomenon::SquallLine(SquallLine {
            start_lat_lon: [lat_deg - 0.18, lon_deg - 0.08],
            end_lat_lon: [lat_deg + 0.22, lon_deg + 0.12],
            reference_utc_s: t0,
            velocity_ned_m_s: [3.0, 14.0, 0.0],
            half_width_m: 5_500.0,
            base_m: 700.0,
            top_m: 11_800.0,
            gust_front_m_s: 16.0,
            peak_precip_mm_h: 42.0,
            lightning_flash_rate_per_min: 12.0,
        }),
        WeatherPhenomenon::Microburst(Microburst {
            center_lat_lon: [lat_deg + 0.015, lon_deg + 0.015],
            reference_utc_s: t0 - 30.0,
            duration_s: 600.0,
            radius_m: 1_800.0,
            top_m: 1_400.0,
            peak_outflow_m_s: 18.0,
            peak_downdraft_m_s: 11.0,
            rain_rate_mm_h: 35.0,
        }),
    ];
    world
}

pub(super) fn configure_hurricane(
    mut world: WeatherWorld,
    anchor: &Geodetic,
    base_utc: UtcTime,
) -> WeatherWorld {
    let t0 = base_utc.unix_seconds();
    let lat_deg = anchor.lat_rad.to_degrees();
    let lon_deg = anchor.lon_rad.to_degrees();
    world.synoptic = SynopticConfig {
        qnh_bias_pa: -800.0,
        temp_bias_k: 10.0,
        base_humidity: 0.94,
        ..SynopticConfig::CALM_STANDARD
    };
    world.overrides.runway_condition = RunwaySurfaceCondition::StandingWater;
    world.phenomena = vec![WeatherPhenomenon::TropicalCyclone(TropicalCyclone {
        eye_lat_lon: [lat_deg + 0.12, lon_deg + 0.18],
        reference_utc_s: t0,
        motion_ned_m_s: [4.5, -2.5, 0.0],
        radius_max_wind_m: 24_000.0,
        outer_radius_m: 190_000.0,
        pressure_drop_pa: 5_800.0,
        peak_wind_m_s: 52.0,
        holland_b: 1.65,
        northern_hemisphere: lat_deg >= 0.0,
    })];
    world
}

pub(super) fn configure_synthetic_feed(
    mut world: WeatherWorld,
    anchor: &Geodetic,
    base_utc: UtcTime,
) -> WeatherWorld {
    let t0 = base_utc.unix_seconds();
    world.synoptic = SynopticConfig::ACTIVE_BAROCLINIC;
    world.feed = Some(synthetic_mid_atlantic_gateway_bundle(base_utc));
    world.phenomena = vec![WeatherPhenomenon::DustStorm(DustStorm {
        center_lat_lon: [
            anchor.lat_rad.to_degrees() - 1.5,
            anchor.lon_rad.to_degrees() - 1.5,
        ],
        reference_utc_s: t0,
        velocity_ned_m_s: [2.0, 6.0, 0.0],
        radius_m: 12_000.0,
        top_m: 2_200.0,
        peak_optical_depth: 0.6,
        gust_m_s: 7.0,
    })];
    world
}
