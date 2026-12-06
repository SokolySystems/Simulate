//! Shot definitions for `--render-weather-showcase`.

use sim_atmosphere::PrecipitationKind;
use sim_core::ControlInputs;
use sim_geo::Geodetic;
use sim_navigate::SkyTimeMode;
use sim_render::WindshieldWiperMode;
use sim_weather::{CustomWeatherParams, WeatherPreset};

use crate::supervisor_rig::{
    DELAWARE_RUNWAY_BEARING_RAD, DELAWARE_RUNWAY_HEIGHT_M, DELAWARE_RUNWAY_LAT_DEG,
    DELAWARE_RUNWAY_LON_DEG,
};
use crate::weather_rig::{
    IcingFailureCase, StartupSpawnOverride, StartupVehicle, StartupWeatherConfig,
    WeatherShowcaseCase,
};

pub(super) struct ShotSpec {
    pub(super) filename: &'static str,
    pub(super) cfg: StartupWeatherConfig,
    pub(super) viewport: sim_scenario::OperatorViewportMode,
    pub(super) instruments: bool,
    pub(super) hud: bool,
    pub(super) step_s: f64,
    pub(super) controls: ControlInputs,
    pub(super) wheel_brake: bool,
    pub(super) wiper: Option<(WindshieldWiperMode, bool)>,
    pub(super) clear_view: Option<bool>,
    pub(super) defrost: f32,
}

pub(super) fn build_shot_specs(has_tu160: bool) -> Vec<ShotSpec> {
    let mut specs = vec![
        icing_shot(
            "icing_pitot_static.png",
            IcingFailureCase::PitotStaticBlocked,
            true,
        ),
        icing_shot(
            "icing_pitot_zero.png",
            IcingFailureCase::PitotZeroDrop,
            true,
        ),
        icing_shot(
            "icing_severe_sld.png",
            IcingFailureCase::SevereAirframeSld,
            true,
        ),
        icing_shot(
            "icing_carb_ice.png",
            IcingFailureCase::CarbIcePowerLoss,
            false,
        ),
        icing_shot(
            "icing_icy_runway.png",
            IcingFailureCase::IcyRunwayBraking,
            false,
        ),
    ];
    specs.extend(build_rain_shots(has_tu160));
    specs.extend(build_showcase_shots());
    specs
}

fn build_rain_shots(has_tu160: bool) -> Vec<ShotSpec> {
    let mut specs = vec![
        ramp_rain_shot(
            "rain_c172_idle_ramp.png",
            StartupVehicle::C172s,
            0.0,
            None,
            None,
        ),
        ramp_rain_shot(
            "rain_c172_mid_throttle_breakaway.png",
            StartupVehicle::C172s,
            0.50,
            None,
            None,
        ),
        ramp_rain_shot(
            "rain_c172_full_throttle_propwash.png",
            StartupVehicle::C172s,
            1.0,
            None,
            None,
        ),
        airborne_rain_shot("rain_takeoff_roll_65kt.png", -30.0, 0.25, 42.0),
        airborne_rain_shot("rain_climb_125kt_heavy.png", 32.0, 1.0, 160.0),
        ramp_rain_shot(
            "rain_p38g_wingprops_ramp.png",
            StartupVehicle::P38g,
            0.75,
            None,
            None,
        ),
    ];
    if has_tu160 {
        specs.extend([
            ramp_rain_shot(
                "rain_heavy_jet_wiper_off.png",
                StartupVehicle::Tu160,
                0.0,
                Some((WindshieldWiperMode::Off, false)),
                Some(false),
            ),
            ramp_rain_shot(
                "rain_heavy_jet_wiper_active.png",
                StartupVehicle::Tu160,
                0.0,
                Some((WindshieldWiperMode::Slow, true)),
                Some(false),
            ),
            ramp_rain_shot(
                "windshield_heavy_clear_view.png",
                StartupVehicle::Tu160,
                0.0,
                Some((WindshieldWiperMode::Off, false)),
                Some(true),
            ),
        ]);
    }
    specs
}

fn build_showcase_shots() -> [ShotSpec; 9] {
    use sim_scenario::OperatorViewportMode::{Chase, Cockpit};
    [
        showcase_shot(
            "showcase_fair_cumulus_cockpit.png",
            WeatherShowcaseCase::FairCumulus,
            Cockpit,
            false,
        ),
        showcase_shot(
            "showcase_distant_thunderstorm_cockpit.png",
            WeatherShowcaseCase::DistantThunderstorm,
            Cockpit,
            false,
        ),
        showcase_shot(
            "showcase_distant_thunderstorm_external.png",
            WeatherShowcaseCase::DistantThunderstorm,
            Chase,
            false,
        ),
        showcase_shot(
            "showcase_hurricane_eye_cockpit.png",
            WeatherShowcaseCase::HurricaneEye,
            Cockpit,
            false,
        ),
        showcase_shot(
            "showcase_hurricane_eye_external.png",
            WeatherShowcaseCase::HurricaneEye,
            Chase,
            false,
        ),
        showcase_shot(
            "showcase_ifr_day_snow_approach.png",
            WeatherShowcaseCase::IfrDaySnowApproach,
            Cockpit,
            true,
        ),
        showcase_shot(
            "showcase_ifr_day_snow_breakout.png",
            WeatherShowcaseCase::IfrDaySnowBreakout,
            Cockpit,
            true,
        ),
        showcase_shot(
            "showcase_ifr_night_snow_approach.png",
            WeatherShowcaseCase::IfrNightSnowApproach,
            Cockpit,
            true,
        ),
        showcase_shot(
            "showcase_ifr_night_breakout.png",
            WeatherShowcaseCase::IfrNightBreakout,
            Cockpit,
            true,
        ),
    ]
}

fn ramp_rain_shot(
    filename: &'static str,
    vehicle: StartupVehicle,
    throttle: f64,
    wiper: Option<(WindshieldWiperMode, bool)>,
    clear_view: Option<bool>,
) -> ShotSpec {
    let cfg = StartupWeatherConfig {
        vehicle: Some(vehicle),
        preset: WeatherPreset::Custom,
        custom: Some(CustomWeatherParams {
            wind_speed_kt: 3.0,
            gust_kt: 0.0,
            cloud_coverage: 0.96,
            precip_kind: PrecipitationKind::Rain,
            precip_rate_mm_h: 24.0,
            visibility_m: 4_500.0,
            ..CustomWeatherParams::default()
        }),
        windshield_wetness: 0.94,
        on_ground: true,
        sky_mode: Some(SkyTimeMode::Noon),
        dynamic_evolution: false,
        ..StartupWeatherConfig::default()
    };
    ShotSpec {
        filename,
        cfg,
        viewport: sim_scenario::OperatorViewportMode::Cockpit,
        instruments: true,
        hud: false,
        step_s: 3.0,
        controls: ControlInputs {
            throttle,
            ..ControlInputs::default()
        },
        wheel_brake: true,
        wiper,
        clear_view,
        defrost: 0.0,
    }
}

fn airborne_rain_shot(
    filename: &'static str,
    headwind_kt: f64,
    throttle: f64,
    agl_m: f64,
) -> ShotSpec {
    let wind_dir_deg = if headwind_kt >= 0.0 {
        DELAWARE_RUNWAY_BEARING_RAD.to_degrees()
    } else {
        (DELAWARE_RUNWAY_BEARING_RAD.to_degrees() + 180.0).rem_euclid(360.0)
    };
    let (sin_b, cos_b) = DELAWARE_RUNWAY_BEARING_RAD.sin_cos();
    let lat = DELAWARE_RUNWAY_LAT_DEG - (cos_b * 1_150.0) / 111_320.0;
    let lon = DELAWARE_RUNWAY_LON_DEG
        - (sin_b * 1_150.0) / (111_320.0 * DELAWARE_RUNWAY_LAT_DEG.to_radians().cos());
    let cfg = StartupWeatherConfig {
        vehicle: Some(StartupVehicle::C172s),
        preset: WeatherPreset::Custom,
        custom: Some(CustomWeatherParams {
            wind_dir_deg,
            wind_speed_kt: headwind_kt.abs(),
            gust_kt: 0.0,
            cloud_coverage: 0.96,
            precip_kind: PrecipitationKind::Rain,
            precip_rate_mm_h: 32.0,
            visibility_m: 3_500.0,
            ..CustomWeatherParams::default()
        }),
        windshield_wetness: 0.96,
        spawn: Some(StartupSpawnOverride::Airborne {
            spawn: Geodetic::from_degrees(lat, lon, DELAWARE_RUNWAY_HEIGHT_M + agl_m),
            heading_rad: DELAWARE_RUNWAY_BEARING_RAD,
            field_elev_m: DELAWARE_RUNWAY_HEIGHT_M,
        }),
        sky_mode: Some(SkyTimeMode::Noon),
        dynamic_evolution: false,
        ..StartupWeatherConfig::default()
    };
    ShotSpec {
        filename,
        cfg,
        viewport: sim_scenario::OperatorViewportMode::Cockpit,
        instruments: true,
        hud: false,
        step_s: 3.0,
        controls: ControlInputs {
            throttle,
            ..ControlInputs::default()
        },
        wheel_brake: false,
        wiper: None,
        clear_view: None,
        defrost: 0.0,
    }
}

fn icing_shot(filename: &'static str, case: IcingFailureCase, hud: bool) -> ShotSpec {
    let mut cfg = case.config();
    cfg.vehicle = Some(StartupVehicle::C172s);
    cfg.sky_mode = Some(SkyTimeMode::Noon);
    ShotSpec {
        filename,
        cfg,
        viewport: sim_scenario::OperatorViewportMode::Cockpit,
        instruments: true,
        hud,
        step_s: 0.35,
        controls: ControlInputs::default(),
        wheel_brake: cfg.on_ground,
        wiper: None,
        clear_view: None,
        defrost: 0.0,
    }
}

fn showcase_shot(
    filename: &'static str,
    case: WeatherShowcaseCase,
    viewport: sim_scenario::OperatorViewportMode,
    hud: bool,
) -> ShotSpec {
    let mut cfg = case.config();
    cfg.vehicle = Some(StartupVehicle::C172s);
    ShotSpec {
        filename,
        cfg,
        viewport,
        instruments: viewport == sim_scenario::OperatorViewportMode::Cockpit,
        hud,
        step_s: 0.35,
        controls: ControlInputs::default(),
        wheel_brake: false,
        wiper: None,
        clear_view: None,
        defrost: 0.0,
    }
}
