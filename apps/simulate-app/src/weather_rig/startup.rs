//! Curated icing-failure startup cases and direct atmosphere/ice seeding for local inspection.

use sim_atmosphere::{PrecipitationKind, RunwaySurfaceCondition};
use sim_core::{Block, IcingBlock, IcingConfig, IcingSeed};
use sim_geo::{Geodetic, UtcTime};
use sim_navigate::SkyTimeMode;
use sim_render::WindshieldWiperMode;
use sim_weather::{CustomWeatherParams, WeatherPreset, WeatherWorld};

use super::WeatherRig;
use super::render_data::baseline_custom_for_preset;

#[cfg(any(not(target_arch = "wasm32"), test))]
mod cli;
pub(super) mod showcases;

#[cfg(any(not(target_arch = "wasm32"), test))]
pub use cli::{StartupCliAction, parse_startup_args};
pub use showcases::WeatherShowcaseCase;

/// Aircraft selectable from `--vehicle <slug>` for direct weather/rain inspection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupVehicle {
    /// Built-in Cessna 172S Skyhawk SP (single nose prop, no wiper).
    C172s,
    /// Built-in Cessna 172P Skyhawk II (single nose prop, no wiper).
    C172p,
    /// Built-in Lockheed P-38G Lightning (twin wing-boom props, no wiper).
    P38g,
    /// External hangar Tupolev Tu-160 jet bomber (wipers + Clear View Screen, no propwash).
    Tu160,
    /// External hangar Tupolev Tu-95MS turboprop (wipers + Clear View Screen, wing props).
    Tu95ms,
    /// Built-in X500 quadrotor.
    X500,
}

impl StartupVehicle {
    /// Canonical slug accepted by `--vehicle <slug>`.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().replace('_', "-").as_str() {
            "c172" | "c172s" => Some(Self::C172s),
            "c172p" => Some(Self::C172p),
            "p38" | "p38g" | "p-38g" => Some(Self::P38g),
            "tu160" | "tu-160" => Some(Self::Tu160),
            "tu95" | "tu-95" | "tu95ms" | "tu-95ms" => Some(Self::Tu95ms),
            "x500" => Some(Self::X500),
            _ => None,
        }
    }
}

/// Curated immediate-failure icing cases selectable via `--icing-case <name>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IcingFailureCase {
    /// Both pitot tube and static port frozen near cruise values while frost coats windshield.
    PitotStaticBlocked,
    /// Pitot ram inlet 100% blocked (indicated airspeed drops to 0 kt) while static stays live.
    PitotZeroDrop,
    /// Severe SLD freezing rain & heavy airframe/prop ice (28 mm) + heavy windshield frost.
    SevereAirframeSld,
    /// Warm moist air (+8 C) with heavy carburetor venturi ice cutting engine power ~50%.
    CarbIcePowerLoss,
    /// Freezing rain on an icy runway (RCR 1/6) with on-ground spawn to inspect braking/skid.
    IcyRunwayBraking,
}

impl IcingFailureCase {
    /// All curated cases in CLI listing order.
    pub const ALL: [Self; 5] = [
        Self::PitotStaticBlocked,
        Self::PitotZeroDrop,
        Self::SevereAirframeSld,
        Self::CarbIcePowerLoss,
        Self::IcyRunwayBraking,
    ];

    /// Canonical CLI slug for `--icing-case <slug>`.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::PitotStaticBlocked => "pitot-static-blocked",
            Self::PitotZeroDrop => "pitot-zero-drop",
            Self::SevereAirframeSld => "severe-airframe-sld",
            Self::CarbIcePowerLoss => "carb-ice-power-loss",
            Self::IcyRunwayBraking => "icy-runway-braking",
        }
    }

    /// One-line summary of the failure signature for `--list-icing-cases`.
    #[must_use]
    pub const fn summary(self) -> &'static str {
        match self {
            Self::PitotStaticBlocked => {
                "Airborne: pitot 98% & static 96% frozen (locked IAS/ALT), 6mm wing ice, 35% frost"
            }
            Self::PitotZeroDrop => {
                "Airborne: pitot 100% iced shut (IAS->0 kt, live ALT), 4mm wing ice, 30% frost"
            }
            Self::SevereAirframeSld => {
                "Airborne: SLD freezing rain, 28mm wing ice, 85% prop ice, 88% windshield frost"
            }
            Self::CarbIcePowerLoss => {
                "Airborne (+8C moist): 88% carb ice (~52% power scale), rain on glass, 0% frost"
            }
            Self::IcyRunwayBraking => {
                "On-ground KDOV: icy runway (RCR 1/6), freezing rain, 8mm wing ice, 50% frost"
            }
        }
    }

    /// Parses full or abbreviated slug (case-insensitive, `-` or `_`).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let key = raw.trim().to_ascii_lowercase().replace('_', "-");
        match key.as_str() {
            "pitot-static-blocked" | "pitot-static" | "pitot" => Some(Self::PitotStaticBlocked),
            "pitot-zero-drop" | "pitot-zero" | "asi-zero" => Some(Self::PitotZeroDrop),
            "severe-airframe-sld" | "airframe-sld" | "sld" | "severe-ice" => {
                Some(Self::SevereAirframeSld)
            }
            "carb-ice-power-loss" | "carb-ice" | "carb" => Some(Self::CarbIcePowerLoss),
            "icy-runway-braking" | "icy-runway" | "runway-ice" | "rcr" => {
                Some(Self::IcyRunwayBraking)
            }
            _ => None,
        }
    }

    /// Returns the complete [`StartupWeatherConfig`] for this curated inspection case.
    #[must_use]
    pub fn config(self) -> StartupWeatherConfig {
        match self {
            Self::PitotStaticBlocked => StartupWeatherConfig {
                preset: WeatherPreset::WinterIcing,
                icing_seed: IcingSeed {
                    wing_ice_thickness_mm: 6.0,
                    prop_ice_norm: 0.15,
                    carb_ice_fraction: 0.0,
                    pitot_blockage: 0.98,
                    static_blockage: 0.96,
                    windshield_frost: 0.35,
                    windshield_glaze: 0.12,
                },
                windshield_wetness: 0.65,
                ..StartupWeatherConfig::default()
            },
            Self::PitotZeroDrop => StartupWeatherConfig {
                preset: WeatherPreset::WinterIcing,
                icing_seed: IcingSeed {
                    wing_ice_thickness_mm: 4.0,
                    prop_ice_norm: 0.10,
                    carb_ice_fraction: 0.0,
                    pitot_blockage: 1.0,
                    static_blockage: 0.0,
                    windshield_frost: 0.30,
                    windshield_glaze: 0.10,
                },
                windshield_wetness: 0.60,
                latch_pitot_zero: true,
                ..StartupWeatherConfig::default()
            },
            Self::SevereAirframeSld => severe_sld_config(),
            Self::CarbIcePowerLoss => carb_ice_config(),
            Self::IcyRunwayBraking => icy_runway_config(),
        }
    }
}

fn severe_sld_config() -> StartupWeatherConfig {
    StartupWeatherConfig {
        preset: WeatherPreset::Custom,
        custom: Some(CustomWeatherParams {
            qnh_hpa: 994.0,
            surface_temp_c: -6.0,
            dewpoint_spread_c: 0.5,
            wind_dir_deg: 340.0,
            wind_speed_kt: 20.0,
            gust_kt: 8.0,
            cloud_coverage: 1.0,
            cloud_base_ft: 1_100.0,
            cloud_thickness_ft: 9_000.0,
            precip_kind: PrecipitationKind::FreezingRain,
            precip_rate_mm_h: 6.5,
            visibility_m: 2_200.0,
            turbulence_edr: 0.28,
            cloud_lwc_kg_m3: 0.001_1,
            ..CustomWeatherParams::default()
        }),
        droplet_mvd_um: Some(75.0),
        icing_seed: IcingSeed {
            wing_ice_thickness_mm: 28.0,
            prop_ice_norm: 0.85,
            carb_ice_fraction: 0.0,
            pitot_blockage: 0.0,
            static_blockage: 0.0,
            windshield_frost: 0.84,
            windshield_glaze: 0.86,
        },
        windshield_wetness: 0.78,
        ..StartupWeatherConfig::default()
    }
}

fn carb_ice_config() -> StartupWeatherConfig {
    StartupWeatherConfig {
        preset: WeatherPreset::Custom,
        custom: Some(CustomWeatherParams {
            qnh_hpa: 1_004.0,
            surface_temp_c: 8.0,
            dewpoint_spread_c: 0.4,
            wind_dir_deg: 210.0,
            wind_speed_kt: 12.0,
            gust_kt: 2.0,
            cloud_coverage: 0.95,
            cloud_base_ft: 1_500.0,
            cloud_thickness_ft: 6_000.0,
            precip_kind: PrecipitationKind::Rain,
            precip_rate_mm_h: 5.0,
            visibility_m: 4_500.0,
            turbulence_edr: 0.12,
            cloud_lwc_kg_m3: 0.000_4,
            ..CustomWeatherParams::default()
        }),
        icing_seed: IcingSeed {
            carb_ice_fraction: 0.88,
            ..IcingSeed::default()
        },
        windshield_wetness: 0.75,
        ..StartupWeatherConfig::default()
    }
}

fn icy_runway_config() -> StartupWeatherConfig {
    StartupWeatherConfig {
        preset: WeatherPreset::Custom,
        custom: Some(CustomWeatherParams {
            qnh_hpa: 997.0,
            surface_temp_c: -3.0,
            dewpoint_spread_c: 0.4,
            wind_dir_deg: 285.0,
            wind_speed_kt: 18.0,
            gust_kt: 6.0,
            cloud_coverage: 0.95,
            cloud_base_ft: 600.0,
            cloud_thickness_ft: 8_000.0,
            precip_kind: PrecipitationKind::FreezingRain,
            precip_rate_mm_h: 4.5,
            visibility_m: 1_800.0,
            turbulence_edr: 0.18,
            snow_depth_m: 0.12,
            cloud_lwc_kg_m3: 0.000_8,
            ..CustomWeatherParams::default()
        }),
        runway_condition: Some(RunwaySurfaceCondition::Ice),
        droplet_mvd_um: Some(50.0),
        icing_seed: IcingSeed {
            wing_ice_thickness_mm: 8.0,
            prop_ice_norm: 0.25,
            carb_ice_fraction: 0.0,
            pitot_blockage: 0.0,
            static_blockage: 0.0,
            windshield_frost: 0.38,
            windshield_glaze: 0.35,
        },
        windshield_wetness: 0.85,
        latch_pitot_zero: false,
        on_ground: true,
        dynamic_evolution: true,
        ..StartupWeatherConfig::default()
    }
}

/// Optional airborne spawn override applied before weather initialization.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StartupSpawnOverride {
    /// Spawns in stabilized cruise flight at `(spawn, heading_rad)` over `field_elev_m`.
    Airborne {
        /// Initial aircraft position.
        spawn: Geodetic,
        /// Initial true heading, radians.
        heading_rad: f64,
        /// Reference field elevation, metres MSL.
        field_elev_m: f64,
    },
}

/// Complete atmospheric and icing start configuration applied before the first cockpit frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StartupWeatherConfig {
    /// Base preset to instantiate (`Custom` uses [`Self::custom`]).
    pub preset: WeatherPreset,
    /// Explicit custom atmospheric parameters when overriding a preset or running `Custom`.
    pub custom: Option<CustomWeatherParams>,
    /// Optional runway contamination override (e.g. `RunwaySurfaceCondition::Ice`).
    pub runway_condition: Option<RunwaySurfaceCondition>,
    /// Optional supercooled droplet median volumetric diameter override, micrometres.
    pub droplet_mvd_um: Option<f64>,
    /// Initial ice accretion and sensor-port blockage seed.
    pub icing_seed: IcingSeed,
    /// Initial windshield liquid wetness (`0..=1`).
    pub windshield_wetness: f32,
    /// When `true`, traps `0 m/s` instead of spawn TAS inside a blocked pitot probe.
    pub latch_pitot_zero: bool,
    /// When `true`, respawns parked on `KDOV` runway instead of airborne.
    pub on_ground: bool,
    /// Whether time-varying atmospheric advection is enabled at startup.
    pub dynamic_evolution: bool,
    /// Optional airborne spawn pose override for showcases.
    pub spawn: Option<StartupSpawnOverride>,
    /// Optional astronomical time-of-day override (`Noon`, `Night`, etc.).
    pub sky_mode: Option<SkyTimeMode>,
    /// Startup windshield wiper mode.
    pub wiper_mode: WindshieldWiperMode,
    /// Whether the spinning heated Clear View Screen disc starts enabled.
    pub clear_view_screen: bool,
    /// Whether hydrophobic rain repellent starts enabled.
    pub rain_repellent: bool,
    /// Optional showcase phenomenon builder.
    pub showcase: Option<WeatherShowcaseCase>,
    /// Optional startup aircraft selection (`--vehicle <slug>`).
    pub vehicle: Option<StartupVehicle>,
}

impl Default for StartupWeatherConfig {
    fn default() -> Self {
        Self {
            preset: WeatherPreset::ClearIsa,
            custom: None,
            runway_condition: None,
            droplet_mvd_um: None,
            icing_seed: IcingSeed::default(),
            windshield_wetness: 0.0,
            latch_pitot_zero: false,
            on_ground: false,
            dynamic_evolution: true,
            spawn: None,
            sky_mode: None,
            wiper_mode: WindshieldWiperMode::Off,
            clear_view_screen: false,
            rain_repellent: false,
            showcase: None,
            vehicle: None,
        }
    }
}

impl WeatherRig {
    /// Applies a [`StartupWeatherConfig`] anchored at `(anchor, utc)` for direct local launch.
    pub fn apply_startup(&mut self, cfg: &StartupWeatherConfig, anchor: &Geodetic, utc: UtcTime) {
        self.bump_reset_epoch();
        self.preset = cfg.preset;
        self.dynamic_evolution = cfg.dynamic_evolution;
        self.frozen_utc = (!cfg.dynamic_evolution).then_some(utc);
        self.custom = cfg
            .custom
            .unwrap_or_else(|| baseline_custom_for_preset(cfg.preset, self.custom));
        let mut world = if cfg.custom.is_some() || cfg.preset == WeatherPreset::Custom {
            let mut params = self.custom;
            params.dynamic_evolution = cfg.dynamic_evolution;
            WeatherWorld::from_custom(&params, anchor, utc)
        } else {
            WeatherWorld::from_preset(cfg.preset, anchor, utc)
        };
        if let Some(sc) = cfg.showcase {
            world = showcases::apply_showcase_world(sc, world, anchor, utc);
        }
        if !cfg.dynamic_evolution && world.frozen_utc.is_none() {
            world.frozen_utc = Some(utc);
        }
        if let Some(rcr) = cfg.runway_condition {
            world.overrides.runway_condition = rcr;
        }
        if let Some(mvd) = cfg.droplet_mvd_um {
            world.overrides.droplet_mvd_um = mvd.clamp(5.0, 200.0);
        }
        self.shared.replace(world);
        self.windshield_wetness = cfg.windshield_wetness.clamp(0.0, 1.0);
        self.latest_icing = IcingBlock::with_seed(IcingConfig::default(), cfg.icing_seed).output();
        self.wiper = super::WiperKinematics::default();
        self.configure_windshield_devices(
            cfg.wiper_mode,
            cfg.clear_view_screen,
            cfg.rain_repellent,
            0.0,
            cfg.wiper_mode != WindshieldWiperMode::Off,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_curated_cases_and_numeric_overrides() {
        for case in IcingFailureCase::ALL {
            assert_eq!(IcingFailureCase::parse(case.slug()), Some(case));
        }
        let action = parse_startup_args([
            "--icing-case".to_owned(),
            "severe-airframe-sld".to_owned(),
            "--oat-c".to_owned(),
            "-12.5".to_owned(),
            "--pitot-block".to_owned(),
            "0.75".to_owned(),
            "--pitot-zero".to_owned(),
        ])
        .expect("parse");
        let StartupCliAction::Run(Some(cfg)) = action else {
            panic!("expected startup weather config");
        };
        assert_eq!(cfg.icing_seed.wing_ice_thickness_mm, 28.0);
        assert_eq!(cfg.icing_seed.pitot_blockage, 0.75);
        assert!(cfg.latch_pitot_zero);
        assert_eq!(cfg.custom.expect("custom").surface_temp_c, -12.5);

        for sc in WeatherShowcaseCase::ALL {
            assert_eq!(WeatherShowcaseCase::parse(sc.slug()), Some(sc));
        }
        assert_eq!(
            WeatherShowcaseCase::IfrDaySnowApproach.config().wiper_mode,
            WindshieldWiperMode::Off
        );
        let sc_action = parse_startup_args([
            "--weather-showcase".to_owned(),
            "ifr-night-snow-approach".to_owned(),
            "--vehicle".to_owned(),
            "tu-160".to_owned(),
            "--wiper".to_owned(),
            "fast".to_owned(),
            "--clear-view".to_owned(),
        ])
        .expect("parse showcase");
        let StartupCliAction::Run(Some(sc_cfg)) = sc_action else {
            panic!("expected showcase config");
        };
        assert_eq!(sc_cfg.vehicle, Some(StartupVehicle::Tu160));
        assert_eq!(sc_cfg.wiper_mode, WindshieldWiperMode::Fast);
        assert!(sc_cfg.clear_view_screen);
        assert_eq!(sc_cfg.sky_mode, Some(SkyTimeMode::Night));
    }
}
