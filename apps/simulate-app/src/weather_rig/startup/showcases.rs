//! Curated weather visualization showcase presets for distant thunderstorm towers,
//! hurricane eye interiors, and Day/Night IFR snow approaches and breakouts.

use sim_atmosphere::{
    CloudKind, CloudLayerSample, CloudSample, PrecipitationKind, RunwaySurfaceCondition,
};
use sim_geo::{Geodetic, UtcTime};
use sim_navigate::SkyTimeMode;
use sim_render::WindshieldWiperMode;
use sim_weather::{
    ConvectiveCell, StormLifecycle, SynopticConfig, TropicalCyclone, WeatherPhenomenon,
    WeatherPreset, WeatherWorld,
};

use super::{StartupSpawnOverride, StartupWeatherConfig};
use crate::supervisor_rig::{
    DELAWARE_RUNWAY_BEARING_RAD, DELAWARE_RUNWAY_HEIGHT_M, DELAWARE_RUNWAY_LAT_DEG,
    DELAWARE_RUNWAY_LON_DEG,
};

const METRES_PER_DEG_LAT: f64 = 111_320.0;
const NAUTICAL_MILE_M: f64 = 1_852.0;

/// Curated visual showcase scenes selectable via `--weather-showcase <slug>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherShowcaseCase {
    /// Sunlit clear air looking straight at a 13.5 km cumulonimbus anvil + rain shaft + lightning.
    DistantThunderstorm,
    /// Midday flight inside a Cat-4 hurricane eye surrounded by the 360° stadium eyewall.
    HurricaneEye,
    /// Daytime KDOV Rwy 09 3° final approach inside snow IMC with wipers sweeping.
    IfrDaySnowApproach,
    /// Daytime KDOV Rwy 09 breakout just below snow ceiling onto approach lights & PAPI.
    IfrDaySnowBreakout,
    /// Night KDOV Rwy 09 3° final approach in heavy snow IMC with blooming approach/rabbit lights.
    IfrNightSnowApproach,
    /// Night KDOV Rwy 09 breakout below overcast deck onto fully lit runway & 2W/2R PAPI.
    IfrNightBreakout,
}

impl WeatherShowcaseCase {
    /// All curated weather showcases in listing order.
    pub const ALL: [Self; 6] = [
        Self::DistantThunderstorm,
        Self::HurricaneEye,
        Self::IfrDaySnowApproach,
        Self::IfrDaySnowBreakout,
        Self::IfrNightSnowApproach,
        Self::IfrNightBreakout,
    ];

    /// Canonical CLI slug for `--weather-showcase <slug>`.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::DistantThunderstorm => "distant-thunderstorm",
            Self::HurricaneEye => "hurricane-eye",
            Self::IfrDaySnowApproach => "ifr-day-snow-approach",
            Self::IfrDaySnowBreakout => "ifr-day-snow-breakout",
            Self::IfrNightSnowApproach => "ifr-night-snow-approach",
            Self::IfrNightBreakout => "ifr-night-breakout",
        }
    }

    /// One-line summary for `--list-weather-showcases`.
    #[must_use]
    pub const fn summary(self) -> &'static str {
        match self {
            Self::DistantThunderstorm => {
                "Clear sunlit air 18 km from towering 13.5 km cumulonimbus anvil, rain shaft & lightning"
            }
            Self::HurricaneEye => {
                "Inside calm Cat-4 hurricane eye (2,400 m) with 360 deg stadium eyewall & blue zenith"
            }
            Self::IfrDaySnowApproach => {
                "Daytime KDOV Rwy 09 3-deg glideslope in snow IMC (590 ft AGL), slow wipers, frost edges"
            }
            Self::IfrDaySnowBreakout => {
                "Daytime KDOV Rwy 09 breakout below 420 ft snow ceiling onto runway & 2W/2R PAPI"
            }
            Self::IfrNightSnowApproach => {
                "Night KDOV Rwy 09 3-deg glideslope in heavy snow IMC, approach/rabbit glow, fast wipers"
            }
            Self::IfrNightBreakout => {
                "Night KDOV Rwy 09 breakout below 400 ft overcast onto full runway lighting & PAPI"
            }
        }
    }

    /// Parses full or abbreviated CLI showcase slug.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let key = raw.trim().to_ascii_lowercase().replace('_', "-");
        match key.as_str() {
            "distant-thunderstorm" | "thunderstorm" | "cb" => Some(Self::DistantThunderstorm),
            "hurricane-eye" | "hurricane" | "eye" => Some(Self::HurricaneEye),
            "ifr-day-snow-approach" | "day-snow-approach" => Some(Self::IfrDaySnowApproach),
            "ifr-day-snow-breakout" | "day-snow-breakout" => Some(Self::IfrDaySnowBreakout),
            "ifr-night-snow-approach" | "night-snow-approach" => Some(Self::IfrNightSnowApproach),
            "ifr-night-breakout" | "night-breakout" | "ifr-night-snow-breakout" => {
                Some(Self::IfrNightBreakout)
            }
            _ => None,
        }
    }

    /// Complete startup configuration (spawn, sky time, wipers, and storm/snow parameters).
    #[must_use]
    pub fn config(self) -> StartupWeatherConfig {
        match self {
            Self::DistantThunderstorm => StartupWeatherConfig {
                preset: WeatherPreset::ClearIsa,
                spawn: Some(StartupSpawnOverride::Airborne {
                    spawn: Geodetic::from_degrees(
                        DELAWARE_RUNWAY_LAT_DEG,
                        DELAWARE_RUNWAY_LON_DEG,
                        1_600.0,
                    ),
                    heading_rad: 0.0,
                    field_elev_m: DELAWARE_RUNWAY_HEIGHT_M,
                }),
                sky_mode: Some(SkyTimeMode::Noon),
                showcase: Some(self),
                dynamic_evolution: false,
                ..StartupWeatherConfig::default()
            },
            Self::HurricaneEye => StartupWeatherConfig {
                preset: WeatherPreset::ClearIsa,
                spawn: Some(StartupSpawnOverride::Airborne {
                    spawn: Geodetic::from_degrees(38.92, -75.20, 2_600.0),
                    heading_rad: 0.35,
                    field_elev_m: 0.0,
                }),
                sky_mode: Some(SkyTimeMode::Noon),
                showcase: Some(self),
                dynamic_evolution: false,
                ..StartupWeatherConfig::default()
            },
            Self::IfrDaySnowApproach => snow_approach_cfg(self, 1.15, SkyTimeMode::Noon, true),
            Self::IfrDaySnowBreakout => snow_approach_cfg(self, 0.62, SkyTimeMode::Noon, false),
            Self::IfrNightSnowApproach => snow_approach_cfg(self, 1.05, SkyTimeMode::Night, true),
            Self::IfrNightBreakout => snow_approach_cfg(self, 0.58, SkyTimeMode::Night, false),
        }
    }
}

fn kdov_active_runway() -> (f64, f64, f64, f64) {
    let db = sim_scenery::AirportDatabase::builtin();
    if let Some((_, record)) = db.by_code("KDOV") {
        let first_designator = record
            .runways
            .first()
            .and_then(|r| r.ends.first())
            .map(|e| e.designator.as_str())
            .unwrap_or("01");
        if let Some(rwy) = record.landing_runway(
            first_designator,
            sim_scenery::CatalogVerticalDatum::EllipsoidWgs84,
        ) {
            return (
                rwy.threshold.lat_rad.to_degrees(),
                rwy.threshold.lon_rad.to_degrees(),
                rwy.threshold_elevation_msl_m,
                rwy.true_bearing_rad,
            );
        }
    }
    (
        DELAWARE_RUNWAY_LAT_DEG,
        DELAWARE_RUNWAY_LON_DEG,
        DELAWARE_RUNWAY_HEIGHT_M,
        DELAWARE_RUNWAY_BEARING_RAD,
    )
}

fn snow_approach_cfg(
    showcase: WeatherShowcaseCase,
    dist_nm: f64,
    sky_mode: SkyTimeMode,
    in_cloud: bool,
) -> StartupWeatherConfig {
    let (rwy_lat_deg, rwy_lon_deg, rwy_elev_m, rwy_bearing_rad) = kdov_active_runway();
    let dist_m = dist_nm * NAUTICAL_MILE_M;
    let cos_lat = rwy_lat_deg.to_radians().cos().max(0.1);
    let (sin_b, cos_b) = rwy_bearing_rad.sin_cos();
    let lat = rwy_lat_deg - (cos_b * dist_m) / METRES_PER_DEG_LAT;
    let lon = rwy_lon_deg - (sin_b * dist_m) / (METRES_PER_DEG_LAT * cos_lat);
    let gs_rad = 3.0_f64.to_radians();
    // Aim directly at PAPI / touchdown point 300 m past threshold.
    let height_m = rwy_elev_m + (dist_m + 300.0) * gs_rad.tan();
    StartupWeatherConfig {
        preset: WeatherPreset::Custom,
        custom: Some(sim_weather::CustomWeatherParams {
            qnh_hpa: 1_002.0,
            surface_temp_c: -3.0,
            dewpoint_spread_c: 0.5,
            wind_dir_deg: rwy_bearing_rad.to_degrees(),
            wind_speed_kt: 12.0,
            gust_kt: 3.0,
            cloud_coverage: 1.0,
            cloud_base_ft: if in_cloud { 315.0 } else { 355.0 },
            cloud_thickness_ft: 6_500.0,
            precip_kind: PrecipitationKind::Snow,
            precip_rate_mm_h: if in_cloud {
                10.5
            } else if sky_mode == SkyTimeMode::Night {
                3.5
            } else {
                3.8
            },
            visibility_m: if in_cloud {
                if sky_mode == SkyTimeMode::Night {
                    1_050.0
                } else {
                    920.0
                }
            } else if sky_mode == SkyTimeMode::Night {
                5_200.0
            } else {
                5_000.0
            },
            turbulence_edr: 0.14,
            snow_depth_m: 0.08,
            cloud_lwc_kg_m3: 0.000_5,
            ..sim_weather::CustomWeatherParams::default()
        }),
        runway_condition: Some(RunwaySurfaceCondition::WetSnow),
        icing_seed: sim_core::IcingSeed {
            wing_ice_thickness_mm: 3.0,
            windshield_frost: 0.32,
            ..sim_core::IcingSeed::default()
        },
        windshield_wetness: if in_cloud { 0.42 } else { 0.28 },
        wiper_mode: if in_cloud && sky_mode == SkyTimeMode::Night {
            WindshieldWiperMode::Fast
        } else if in_cloud || sky_mode == SkyTimeMode::Night {
            WindshieldWiperMode::Slow
        } else {
            WindshieldWiperMode::Intermittent
        },
        spawn: Some(StartupSpawnOverride::Airborne {
            spawn: Geodetic::from_degrees(lat, lon, height_m),
            heading_rad: rwy_bearing_rad,
            field_elev_m: rwy_elev_m,
        }),
        sky_mode: Some(sky_mode),
        showcase: Some(showcase),
        dynamic_evolution: false,
        ..StartupWeatherConfig::default()
    }
}

/// Builds custom phenomena and clear viewing corridors for `DistantThunderstorm` or `HurricaneEye`.
#[must_use]
pub(super) fn apply_showcase_world(
    showcase: WeatherShowcaseCase,
    mut world: WeatherWorld,
    anchor: &Geodetic,
    utc: UtcTime,
) -> WeatherWorld {
    let t0 = utc.unix_seconds();
    let cos_lat = anchor.lat_rad.cos().abs().max(0.1);
    let lat_deg = anchor.lat_rad.to_degrees();
    let lon_deg = anchor.lon_rad.to_degrees();
    match showcase {
        WeatherShowcaseCase::DistantThunderstorm => {
            world.is_clear_isa = false;
            world.synoptic = SynopticConfig {
                qnh_bias_pa: -400.0,
                temp_bias_k: 8.0,
                base_humidity: 0.62,
                base_aerosol_od: 0.06,
                ..SynopticConfig::CALM_STANDARD
            };
            world.overrides.visibility_m = Some(65_000.0);
            world.overrides.cloud_layers = vec![CloudLayerSample::from_sample(CloudSample {
                coverage: 0.16,
                base_m: 850.0,
                top_m: 1_150.0,
                kind: CloudKind::Cumuliform,
            })];
            // Place towering mature supercell 42 km ahead so full base -> anvil fits cleanly under blue sky.
            world.phenomena = vec![WeatherPhenomenon::ConvectiveCell(ConvectiveCell {
                center_lat_deg: lat_deg + 42_000.0 / METRES_PER_DEG_LAT,
                center_lon_deg: lon_deg + 2_400.0 / (METRES_PER_DEG_LAT * cos_lat),
                reference_utc_s: t0,
                velocity_ned_m_s: [2.2, 12.5, 0.0],
                core_radius_m: 3_600.0,
                base_m: 2_400.0,
                top_m: 9_600.0,
                peak_updraft_m_s: 22.0,
                peak_downdraft_m_s: 16.0,
                peak_lwc_kg_m3: 0.002_2,
                peak_precip_mm_h: 65.0,
                hail_intensity: 0.65,
                lightning_flash_rate_per_min: 28.0,
                lifecycle: StormLifecycle::Mature,
            })];
            world
        }
        WeatherShowcaseCase::HurricaneEye => {
            world.is_clear_isa = false;
            world.synoptic = SynopticConfig {
                qnh_bias_pa: -1_200.0,
                temp_bias_k: 12.0,
                base_humidity: 0.55,
                base_aerosol_od: 0.04,
                ..SynopticConfig::CALM_STANDARD
            };
            world.overrides.visibility_m = Some(55_000.0);
            world.overrides.cloud_layers = Vec::new();
            world.phenomena = vec![WeatherPhenomenon::TropicalCyclone(TropicalCyclone {
                eye_lat_lon: [lat_deg + 0.008, lon_deg + 0.005],
                reference_utc_s: t0,
                motion_ned_m_s: [3.0, -1.5, 0.0],
                radius_max_wind_m: 23_500.0,
                outer_radius_m: 140_000.0,
                pressure_drop_pa: 6_200.0,
                peak_wind_m_s: 56.0,
                holland_b: 1.75,
                northern_hemisphere: true,
            })];
            world
        }
        WeatherShowcaseCase::IfrDaySnowApproach
        | WeatherShowcaseCase::IfrDaySnowBreakout
        | WeatherShowcaseCase::IfrNightSnowApproach
        | WeatherShowcaseCase::IfrNightBreakout => world,
    }
}
