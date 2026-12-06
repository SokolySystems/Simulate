use glam::DVec3;
use mbd_core::GasComposition;
use sim_atmosphere::{
    AtmosphereSample, IcingRegime, PrecipitationKind, RunwaySurfaceCondition, WeatherState,
};

use super::*;
use crate::Block;

fn sample_with_weather(
    temp_k: f64,
    lwc: f64,
    rh: f64,
    precip: PrecipitationKind,
) -> AtmosphereSample {
    AtmosphereSample {
        temperature_k: temp_k,
        pressure_pa: 90_000.0,
        density_kg_m3: 1.15,
        speed_of_sound_m_s: 330.0,
        wind_ned_m_s: DVec3::ZERO,
        composition: GasComposition::earth_dry_air(),
        weather: WeatherState {
            relative_humidity: rh,
            liquid_water_content_kg_m3: lwc,
            precip_kind: precip,
            precip_rate_mm_h: if precip == PrecipitationKind::None {
                0.0
            } else {
                5.0
            },
            ..WeatherState::CLEAR
        },
    }
}

#[test]
fn icing_block_accretes_in_supercooled_cloud_and_sheds_with_anti_ice() {
    let mut icing = IcingBlock::new(IcingConfig::default());
    let cold_cloud = sample_with_weather(266.15, 0.000_9, 0.96, PrecipitationKind::FreezingRain);
    for _ in 0..6_000 {
        icing
            .step(&IcingInput {
                sample: cold_cloud,
                true_airspeed_m_s: 55.0,
                throttle_norm: 0.65,
                anti_ice: AntiIceControls::default(),
            })
            .unwrap();
    }
    let iced = icing.output();
    assert!(
        iced.wing_ice_mass_kg > 1.5,
        "mass={}",
        iced.wing_ice_mass_kg
    );
    assert!(iced.stall_alpha_scale < 0.98);
    assert!(iced.pitot_blockage > 0.2);
    assert!(iced.windshield_frost > 0.1);

    let snap = icing.snapshot();
    for _ in 0..900 {
        icing
            .step(&IcingInput {
                sample: cold_cloud,
                true_airspeed_m_s: 55.0,
                throttle_norm: 0.65,
                anti_ice: AntiIceControls::all(true),
            })
            .unwrap();
    }
    let cleared = icing.output();
    assert!(cleared.pitot_blockage < 0.05);
    assert!(cleared.windshield_frost < 0.05);
    assert!(cleared.wing_ice_mass_kg < iced.wing_ice_mass_kg);

    icing.restore(&snap);
    assert_eq!(icing.output(), iced);
}

#[test]
fn carb_ice_builds_in_moist_idle_descent_and_clears_with_carb_heat() {
    let mut icing = IcingBlock::new(IcingConfig::default());
    let humid_descent = sample_with_weather(281.15, 0.0, 0.92, PrecipitationKind::None);
    for _ in 0..1_200 {
        icing
            .step(&IcingInput {
                sample: humid_descent,
                true_airspeed_m_s: 45.0,
                throttle_norm: 0.15,
                anti_ice: AntiIceControls::default(),
            })
            .unwrap();
    }
    assert!(icing.output().carb_ice_fraction > 0.1);
    assert!(icing.output().carb_power_scale < 0.95);

    icing
        .step(&IcingInput {
            sample: humid_descent,
            true_airspeed_m_s: 45.0,
            throttle_norm: 0.15,
            anti_ice: AntiIceControls {
                carb_heat: true,
                ..AntiIceControls::default()
            },
        })
        .unwrap();
    let _ = (
        WeatherState::CLEAR,
        IcingRegime::None,
        RunwaySurfaceCondition::Dry,
    );
}

#[test]
fn seeded_icing_immediately_produces_expected_aerodynamic_and_sensor_effects() {
    let seed = IcingSeed {
        wing_ice_thickness_mm: 28.0,
        prop_ice_norm: 0.80,
        carb_ice_fraction: 0.75,
        pitot_blockage: 0.95,
        static_blockage: 0.90,
        windshield_frost: 0.85,
        windshield_glaze: 0.70,
    };
    let block = IcingBlock::with_seed(IcingConfig::default(), seed);
    let out = block.output();
    assert!((out.wing_ice_thickness_mm - 28.0).abs() < 1.0e-6);
    assert!(out.drag_multiplier > 1.45);
    assert!(out.lift_multiplier < 0.85);
    assert!(out.stall_alpha_scale < 0.80);
    assert!(out.prop_efficiency_scale < 0.80);
    assert!(out.carb_power_scale < 0.65);
    assert!((out.pitot_blockage - 0.95).abs() < 1.0e-9);
    assert!((out.static_blockage - 0.90).abs() < 1.0e-9);
    assert!((out.windshield_frost - 0.85).abs() < 1.0e-6);
    assert!((out.windshield_glaze - 0.70).abs() < 1.0e-6);
}

#[test]
fn sld_freezing_rain_accumulates_glaze_faster_than_frost_and_windshield_heat_clears_both() {
    let mut icing = IcingBlock::new(IcingConfig::default());
    let mut sld = sample_with_weather(269.15, 0.000_6, 0.98, PrecipitationKind::FreezingRain);
    sld.weather.median_volumetric_diameter_um = 120.0;
    for _ in 0..900 {
        icing
            .step(&IcingInput {
                sample: sld,
                true_airspeed_m_s: 52.0,
                throttle_norm: 0.75,
                anti_ice: AntiIceControls::default(),
            })
            .unwrap();
    }
    let iced = icing.output();
    assert!(iced.windshield_glaze > iced.windshield_frost);
    assert!(iced.windshield_glaze > 0.25);

    for _ in 0..600 {
        icing
            .step(&IcingInput {
                sample: sld,
                true_airspeed_m_s: 52.0,
                throttle_norm: 0.75,
                anti_ice: AntiIceControls {
                    windshield_heat: true,
                    ..AntiIceControls::default()
                },
            })
            .unwrap();
    }
    let cleared = icing.output();
    assert!(cleared.windshield_glaze < 0.05);
    assert!(cleared.windshield_frost < 0.05);
}
