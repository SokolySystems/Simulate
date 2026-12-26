use glam::DVec3;
use mbd_core::GasComposition;
use sim_atmosphere::{
    AtmosphereSample, IcingRegime, PrecipitationKind, RunwaySurfaceCondition, WeatherState,
};
use sim_geo::LocalFrame;

use super::*;
use crate::IcingEffects;

fn isa_sample() -> AtmosphereSample {
    AtmosphereSample {
        temperature_k: 288.15,
        pressure_pa: 101_325.0,
        density_kg_m3: 1.225,
        speed_of_sound_m_s: 340.29,
        wind_ned_m_s: DVec3::ZERO,
        composition: GasComposition::earth_dry_air(),
        weather: WeatherState::CLEAR,
    }
}

#[test]
fn clear_isa_weather_keeps_trim_and_trajectory_bit_exact() {
    let [mut bare, mut clear] = [c172(0.0), c172(0.0)];
    let s = isa_sample();
    clear
        .apply_weather(&s, DVec3::ZERO, &IcingEffects::NONE)
        .unwrap();
    run(&mut bare, 120, cruise());
    run(&mut clear, 120, cruise());
    assert_eq!(bits(&bare.output()), bits(&clear.output()));
}

#[test]
fn hot_high_density_altitude_and_icing_degrade_climb_and_stall_margin() {
    let [mut isa, mut hot_iced] = [c172(0.0), c172(0.0)];
    let mut hot_sample = isa_sample();
    hot_sample.temperature_k = 313.15; // +40 C
    hot_sample.pressure_pa = 88_000.0;
    hot_sample.density_kg_m3 = 0.98;
    hot_sample.weather = WeatherState {
        relative_humidity: 0.90,
        sea_level_pressure_pa: 99_200.0,
        icing_severity: 0.8,
        icing_regime: IcingRegime::Glaze,
        ..WeatherState::CLEAR
    };
    let iced = IcingEffects {
        wing_ice_mass_kg: 35.0,
        wing_ice_thickness_mm: 28.0,
        drag_multiplier: 1.35,
        lift_multiplier: 0.85,
        stall_alpha_scale: 0.72,
        prop_efficiency_scale: 0.82,
        carb_ice_fraction: 0.3,
        carb_power_scale: 0.88,
        pitot_blockage: 0.0,
        static_blockage: 0.0,
        windshield_frost: 0.4,
        ..IcingEffects::NONE
    };

    let full_climb = ControlInputs {
        pitch: 0.12,
        throttle: 1.0,
        ..ControlInputs::default()
    };
    hot_iced
        .apply_weather(&hot_sample, DVec3::ZERO, &iced)
        .unwrap();
    run(&mut isa, 240, full_climb);
    run(&mut hot_iced, 240, full_climb);

    let up = LocalFrame::at(&start()).up();
    let climb_isa = isa.output().velocity_ecef.dot(up);
    let climb_hot = hot_iced.output().velocity_ecef.dot(up);
    assert!(
        climb_hot < climb_isa - 1.5,
        "hot_iced={climb_hot} vs isa={climb_isa}"
    );
}

#[test]
fn steady_crosswind_drifts_aircraft_and_icy_runway_reduces_braking() {
    let [mut calm, mut windy] = [c172(0.0), c172(0.0)];
    let trim_ctrl = calm.trim_level_flight().unwrap();
    let _ = windy.trim_level_flight().unwrap();
    let mut w_sample = isa_sample();
    w_sample.wind_ned_m_s = DVec3::new(0.0, 15.0, 0.0); // 15 m/s east wind
    w_sample.weather.gust_ned_m_s = DVec3::new(2.0, 0.0, 0.0);
    windy
        .apply_weather(&w_sample, DVec3::new(0.0, 1.0, 0.0), &IcingEffects::NONE)
        .unwrap();
    run(&mut calm, 600, trim_ctrl);
    run(&mut windy, 600, trim_ctrl);

    let east = LocalFrame::at(&start()).east();
    let drift_east = (windy.output().position_ecef - calm.output().position_ecef).dot(east);
    assert!(
        drift_east > 3.0,
        "expected eastward wind drift, got {drift_east} m"
    );

    // On-ground runway braking friction test: icy runway decelerates much less than dry runway.
    let files = c172_resolver();
    let make_grounded = |cond| {
        let mut blk = JsbsimFdmBlock::new_on_terrain(
            &JsbsimFdmConfig {
                resolver: &files,
                aircraft_path: JSBSIM_AIRCRAFT_PATH,
                model: JSBSIM_C172_MODEL,
                period: JSBSIM_DEFAULT_PERIOD,
                initial: Geodetic::from_degrees(39.1, -75.6, C172_TEST_AGL),
                heading_rad: 0.0,
                speed_m_s: 25.0,
                alpha_rad: 0.051740575,
                engine_start: EngineStartMode::Running,
            },
            0.0,
        )
        .unwrap();
        blk.set_system_controls(SystemControls {
            wheel_brake_norm: 1.0,
            ..SystemControls::running_defaults()
        });
        let mut s = isa_sample();
        s.weather.runway_condition = cond;
        s.weather.precip_kind = if cond == RunwaySurfaceCondition::Ice {
            PrecipitationKind::FreezingRain
        } else {
            PrecipitationKind::None
        };
        blk.apply_weather(&s, DVec3::ZERO, &IcingEffects::NONE)
            .unwrap();
        blk
    };
    const C172_TEST_AGL: f64 = 1.20556; // 172S, 75/55 mm loaded contact deflection
    let mut dry = make_grounded(RunwaySurfaceCondition::Dry);
    let mut icy = make_grounded(RunwaySurfaceCondition::Ice);
    let idle = ControlInputs {
        throttle: 0.0,
        ..ControlInputs::default()
    };
    run(&mut dry, 240, idle);
    run(&mut icy, 240, idle);
    assert!(
        icy.output().velocity_ecef.length() > dry.output().velocity_ecef.length() + 1.0,
        "icy speed {} should exceed dry braking speed {}",
        icy.output().velocity_ecef.length(),
        dry.output().velocity_ecef.length()
    );
}

#[test]
fn rising_turbulent_air_lifts_the_aircraft() {
    let [mut calm, mut lifted] = [c172(0.0), c172(0.0)];
    let trim_ctrl = calm.trim_level_flight().unwrap();
    let _ = lifted.trim_level_flight().unwrap();
    let up = LocalFrame::at(&start()).up();
    let rising = DVec3::new(0.0, 0.0, -4.0);
    lifted
        .apply_weather(&isa_sample(), rising, &IcingEffects::NONE)
        .unwrap();
    run(&mut calm, 60, trim_ctrl);
    run(&mut lifted, 60, trim_ctrl);
    let climb = |block: &JsbsimFdmBlock| block.output().velocity_ecef.dot(up);
    let gained = climb(&lifted) - climb(&calm);
    assert!(
        gained > 0.8,
        "4 m/s of rising turbulence changed the climb by {gained} m/s"
    );
}
