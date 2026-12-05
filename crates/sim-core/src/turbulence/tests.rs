use glam::DVec3;
use sim_atmosphere::WeatherState;

use super::{TurbulenceBlock, TurbulenceConfig, TurbulenceInput};
use crate::Block;

fn input_with_edr(edr: f64) -> TurbulenceInput {
    TurbulenceInput {
        airspeed_m_s: 55.0,
        altitude_agl_m: 150.0,
        weather: WeatherState {
            turbulence_edr: edr,
            ..WeatherState::CLEAR
        },
    }
}

#[test]
fn calm_air_produces_exact_zero_turbulence() {
    let mut block = TurbulenceBlock::new(TurbulenceConfig::default()).unwrap();
    let calm = input_with_edr(0.0);
    for _ in 0..20 {
        block.step(&calm).unwrap();
        let out = block.output();
        assert_eq!(out.gust_body_m_s, DVec3::ZERO);
        assert_eq!(out.angular_rate_rad_s, DVec3::ZERO);
    }
}

#[test]
fn nonzero_edr_scales_rms_and_preserves_snapshot_replay_and_seed_uniqueness() {
    let mut light = TurbulenceBlock::new(TurbulenceConfig::default()).unwrap();
    let mut mod_turb = TurbulenceBlock::new(TurbulenceConfig::default()).unwrap();
    let mut alt_seed = TurbulenceBlock::new(TurbulenceConfig {
        seed: 42,
        ..TurbulenceConfig::default()
    })
    .unwrap();

    let mut snap = None;
    let mut light_energy = 0.0;
    let mut mod_energy = 0.0;
    for step in 0..100 {
        if step == 40 {
            snap = Some(light.snapshot());
        }
        light.step(&input_with_edr(0.1)).unwrap();
        mod_turb.step(&input_with_edr(0.4)).unwrap();
        alt_seed.step(&input_with_edr(0.1)).unwrap();
        light_energy += light.output().gust_body_m_s.length_squared();
        mod_energy += mod_turb.output().gust_body_m_s.length_squared();
    }
    assert!(light_energy > 0.0);
    assert!(mod_energy > light_energy * 4.0);
    assert_ne!(light.output(), alt_seed.output());

    let expected_end = light.output();
    light.restore(snap.as_ref().unwrap());
    for _ in 40..100 {
        light.step(&input_with_edr(0.1)).unwrap();
    }
    assert_eq!(light.output(), expected_end);
}
