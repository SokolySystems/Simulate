use super::*;

#[test]
fn cutting_the_fuel_stops_the_piston_engine() {
    let mut plain = c172(0.0);
    let mut cut = c172(0.0);
    cut.set_system_controls(SystemControls {
        mixture_norm: 0.0,
        fuel_cutoff: true,
        ..SystemControls::running_defaults()
    });
    run(&mut plain, 120, cruise());
    run(&mut cut, 120, cruise());
    assert!(plain.engine_status().running);
    assert!(!cut.engine_status().running);
    assert_ne!(bits(&plain.output()), bits(&cut.output()));
}

#[test]
fn the_c172_trims_to_level_flight() {
    let mut block = c172(0.0);
    let trimmed = block.trim_level_flight().unwrap();
    assert!((0.0..=1.0).contains(&trimmed.throttle), "{trimmed:?}");
    assert!(trimmed.pitch.abs() <= 1.0, "{trimmed:?}");
    run(&mut block, 120, trimmed);
    let rate = block.output().angular_rate_body;
    assert!(rate.length() < 0.05, "{rate}");
}

#[test]
fn an_untrimmable_condition_is_reported_and_leaves_a_finite_state() {
    let files = c172_resolver();
    let mut block = JsbsimFdmBlock::new(&JsbsimFdmConfig {
        resolver: &files,
        aircraft_path: JSBSIM_AIRCRAFT_PATH,
        model: JSBSIM_C172_MODEL,
        period: JSBSIM_DEFAULT_PERIOD,
        initial: start(),
        heading_rad: 0.0,
        speed_m_s: 12.0,
        alpha_rad: CRUISE_ALPHA_RAD,
        engine_start: EngineStartMode::Running,
    })
    .unwrap();
    assert!(matches!(
        block.trim_level_flight(),
        Err(BlockError::Fdm { .. })
    ));
    assert!(block.output().position_ecef.is_finite());
}

#[test]
fn the_rendered_ignition_follows_the_combined_command() {
    let mut block = c172(0.0);
    for magnetos in [
        MagnetoSwitch::Left,
        MagnetoSwitch::Right,
        MagnetoSwitch::Both,
        MagnetoSwitch::Off,
        MagnetoSwitch::Start,
    ] {
        block.set_system_controls(SystemControls {
            magnetos,
            ..SystemControls::running_defaults()
        });
        run(&mut block, 2, cruise());
        let ignition = block.articulation().cockpit.ignition;
        assert_eq!(ignition.magnetos, magnetos);
        assert_eq!(ignition.master_on, magnetos != MagnetoSwitch::Off);
    }
}

#[test]
fn four_engine_shafts_and_cockpit_accessors_report_all_engines() {
    use crate::{AirframeArticulation, CockpitControls, PropellerShaft};

    let art = AirframeArticulation {
        propeller_rpm: 1_020.0,
        propeller_phase_rad: 0.1,
        propeller_right: PropellerShaft {
            rpm: 1_010.0,
            phase_rad: 0.2,
            ..PropellerShaft::default()
        },
        propeller_extra: [
            PropellerShaft {
                rpm: 1_000.0,
                phase_rad: 0.3,
                blade_angle_deg: 35.0,
                sense: 1.0,
            },
            PropellerShaft {
                rpm: 0.0,
                phase_rad: 0.4,
                blade_angle_deg: 88.0,
                sense: 1.0,
            },
        ],
        propeller_feathered_extra: [false, true],
        cockpit: CockpitControls {
            throttle_norm: [0.60, 0.65],
            throttle_extra: [0.70, 0.0],
            prop_norm: [0.90, 0.91],
            prop_extra: [0.92, 0.0],
            mixture_norm: [1.0, 1.0],
            mixture_extra: [0.85, 0.0],
            ..CockpitControls::default()
        },
        ..AirframeArticulation::default()
    };

    assert_eq!(art.propeller_shaft(2).rpm, 1_000.0);
    assert_eq!(art.propeller_shaft(3).blade_angle_deg, 88.0);
    assert!(!art.propeller_is_feathered(2));
    assert!(art.propeller_is_feathered(3));
    let v2 = art.propeller_visual_for_engine(2, 1.0 / 60.0);
    let v3 = art.propeller_visual_for_engine(3, 1.0 / 60.0);
    assert!(v2.disc_opacity > 0.2 && v2.blade_opacity < 0.05);
    assert_eq!(v3.disc_opacity, 0.0);
    assert_eq!(v3.blade_opacity, 1.0);
    assert_eq!(art.cockpit.throttle_for(2), 0.70);
    assert_eq!(art.cockpit.prop_for(2), 0.92);
    assert_eq!(art.cockpit.mixture_for(2), 0.85);
    assert_eq!(art.cockpit.throttle_for(4), 0.0);
}

/// Between stopped and cruise RPM a turning propeller is never drawn as nothing, nor its
/// blades as glass: it is either solid blades or their blur (a P-38G idles near 860
/// propeller RPM, a WP-3D near 730).
#[test]
fn a_turning_propeller_is_always_drawn_as_blades_or_a_disc() {
    for rpm in [0.0, 200.0, 400.0, 600.0, 863.0, 1_200.0, 2_600.0] {
        let art = AirframeArticulation {
            propeller_rpm: rpm,
            ..AirframeArticulation::default()
        };
        let vis = art.propeller_visual(1.0 / 60.0);
        let drawn = (vis.blade_opacity, vis.disc_opacity);
        assert!([(1.0, 0.0), (0.0, 0.34)].contains(&drawn), "{rpm}: {vis:?}");
    }
}

#[test]
fn lid_follows_limited_command_and_sources_exclude_the_repeater() {
    let mut block = c172(0.);
    for (command, shown) in [(1.1, 1.), (0.35, 0.35), (-0.1, 0.), (f64::NAN, 0.)] {
        block.set_system_controls(SystemControls {
            glove_box_norm: command,
            ..SystemControls::running_defaults()
        });
        run(&mut block, 2, cruise());
        let art = block.articulation();
        assert_eq!(art.cockpit.glove_box_norm, shown);
        let [engine, mirror, ..] = art.gauges.engines;
        assert!(engine.sources.rpm && engine.sources.egt && engine.sources.flow);
        assert!(engine.sources.pressure && engine.sources.temperature);
        assert_eq!(mirror.sources, Default::default());
    }
    assert!(!SystemControls::cold_and_dark().auxiliary.battery);
    assert_eq!(crate::EngineReadout::default().sources, Default::default());
}

#[test]
fn the_c172_starter_is_a_command_and_the_beacon_is_on_the_master_bus() {
    let mut plane = c172(0.);
    let mut system = SystemControls {
        starter: true,
        landing_light: true,
        ..SystemControls::cold_and_dark()
    };
    plane.set_system_controls(system);
    run(&mut plane, 2, cruise());
    let off = plane.articulation();
    assert!(!off.starter_engaged);
    assert_eq!(off.lights.beacon_flash_norm, 0.);
    assert_eq!(off.lights.landing_light_norm, 0.);
    system.auxiliary.throw_master(true, false);
    plane.set_system_controls(system);
    run(&mut plane, 2, cruise());
    assert!(plane.articulation().starter_engaged);
    system.starter = false;
    plane.set_system_controls(system);
    run(&mut plane, 2, cruise());
    let on = plane.articulation();
    assert!(!on.starter_engaged);
    assert!(on.lights.beacon_flash_norm > 0.);
    assert!(on.lights.landing_light_norm > 0.);
}

#[test]
fn an_unpowered_c172_flap_handle_moves_without_backdriving_the_jack() {
    let mut plane = c172(0.);
    let mut system = SystemControls {
        flaps_norm: 1.,
        ..SystemControls::running_defaults()
    };
    plane.set_system_controls(system);
    run(&mut plane, 120, cruise());
    let stopped = plane.articulation().flap_deg;
    assert!((stopped - 5.).abs() < 1e-6, "{stopped}");
    system.auxiliary.throw_master(false, false);
    system.flaps_norm = 0.;
    plane.set_system_controls(system);
    run(&mut plane, 72, cruise());
    let held = plane.articulation();
    assert_eq!(held.cockpit.flap_handle_norm, 0.);
    assert_eq!(held.flap_deg, stopped);
    let save = plane.snapshot();
    system.auxiliary.throw_master(true, false);
    plane.set_system_controls(system);
    run(&mut plane, 6, cruise());
    assert!((plane.articulation().flap_deg - (stopped - 0.25)).abs() < 1e-6);
    plane.restore(&save);
    run(&mut plane, 12, cruise());
    assert_eq!(plane.articulation().flap_deg, stopped);
}
