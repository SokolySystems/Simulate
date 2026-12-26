use super::*;
use sim_core::TICKS_PER_SECOND as S;
use sim_core::analog::auxiliary::{Buttons, EngineSources, Environment, Switches, Timing};

fn engines(rpm: f64, psi: f64) -> EngineGauges {
    let mut data = EngineGauges::default();
    let [e, ..] = &mut data.engines;
    e.sources = EngineSources {
        rpm: true,
        flow: true,
        egt: true,
        pressure: true,
        temperature: true,
    };
    e.rpm = rpm;
    e.oil_pressure_psi = psi;
    e.fuel_flow_gph = 8.5;
    e.egt_deg_f = 1360.;
    data.fuel_tanks_lbs = [Some(72.), Some(84.), None, None, None];
    data
}

fn run(bank: &mut Bank, dt: u64, engine: &EngineGauges, sys: &SystemControls) -> Readings {
    bank.step(TickSpan::from_ticks(dt), engine, sys, Some(86399.));
    bank.read(Some(86399.), Some(-10.))
}

#[test]
fn missing_properties_are_not_defaults_or_faults() {
    let mut bank = Bank::default();
    let mut data = EngineGauges::default();
    let sys = SystemControls::running_defaults();
    let absent = run(&mut bank, 61 * S, &data, &sys);
    assert_eq!(absent, Readings::default());
    data = engines(f64::NAN, f64::NAN);
    let [e, ..] = &mut data.engines;
    e.egt_deg_f = f64::NAN;
    e.fuel_flow_gph = f64::INFINITY;
    assert_eq!(run(&mut bank, S, &data, &sys), absent);
    data = engines(2400., 60.);
    data.fuel_lb_per_gal = 0.;
    let [e, ..] = &mut data.engines;
    e.sources.pressure = false;
    e.sources.egt = false;
    e.sources.flow = false;
    let out = run(&mut bank, 61 * S, &data, &sys);
    assert_eq!(out.windows.warnings, Warnings::default());
    assert_eq!(
        (out.egt_f, out.flow_gph, out.windows.oil_tenths),
        (None, None, None)
    );
}

#[test]
fn master_off_leaves_mechanical_and_thermocouple_sources() {
    let mut bank = Bank::default();
    let mut sys = SystemControls::cold_and_dark();
    sys.auxiliary.test = true;
    sys.auxiliary.alternator = true;
    let out = run(&mut bank, 360 * S, &engines(2400., 65.), &sys);
    assert_eq!((out.bus_v, out.battery_a, out.flow_gph), (None, None, None));
    assert_eq!((out.egt_f, out.suction_inhg), (Some(1360.), Some(5.)));
    assert_eq!(
        out.windows,
        Windows {
            tach_tenths: Some(1),
            oil_tenths: Some(0),
            ..Default::default()
        }
    );
    sys.auxiliary.battery = true;
    sys.auxiliary.test = false;
    let out = run(&mut bank, 10 * S, &engines(0., 0.), &sys);
    assert_eq!(out.suction_inhg, Some(0.));
    assert_eq!(
        out.windows.warnings,
        Warnings {
            vacuum: [true; 2],
            oil: true,
            volts: true,
            ..Default::default()
        }
    );
    assert!(out.battery_a.is_some_and(|a| a < 0.));
}

#[test]
fn pump_regulation_and_upstream_switches_are_independent() {
    let mut bank = Bank::default();
    let mut sys = SystemControls::running_defaults();
    for (rpm, low) in [
        (719.99, true),
        (720., false),
        (720.01, false),
        (1199.99, false),
        (1200.01, false),
    ] {
        let out = run(&mut bank, 11 * S, &engines(rpm, 65.), &sys);
        assert_eq!(out.windows.warnings.vacuum, [low; 2]);
        assert_eq!(out.suction_inhg, Some(5. * (rpm / 1200.).min(1.)));
    }
    for failures in [[true, false], [false, true], [true, true]] {
        sys.auxiliary.failed_pumps = failures;
        let out = run(&mut bank, 11 * S, &engines(1800., 65.), &sys);
        assert_eq!(out.windows.warnings.vacuum, failures);
        assert_eq!(
            out.suction_inhg,
            Some(if failures == [true; 2] { 0. } else { 5. })
        );
    }
}

#[test]
fn shunt_regulation_and_switched_loads() -> Result<(), &'static str> {
    let mut sys = SystemControls::cold_and_dark();
    sys.auxiliary.battery = true;
    let close = |v: f64, want: f64| assert!((v - want).abs() < 1e-9, "{v} vs {want}");
    close(supply::load(&sys, false), 0.96);
    let (v, i) = supply::electrical(&sys, None, false).ok_or("battery feed missing")?;
    close(i, -0.96);
    close(v, 24. - 0.96 * 0.03);
    sys.auxiliary.alternator = true;
    sys.landing_light = true;
    close(supply::load(&sys, false), 10.53);
    sys.pitot_heat = true;
    sys.auxiliary.test = true;
    sys.auxiliary.avionics = true;
    close(supply::load(&sys, true), 18.555);
    sys.starter = true;
    close(supply::load(&sys, true), 105.405);
    for (rpm, available) in [
        (599.99, 0.),
        (600.01, 0.01 / 15.),
        (1499.99, 899.99 / 15.),
        (1500.01, 60.),
    ] {
        let (_, amps) = supply::electrical(&sys, Some(rpm), true).ok_or("starter feed missing")?;
        close(amps, available - 105.405);
    }
    sys.starter = false;
    for amps in [-0.01, 0., 0.01, 1.99, 2., 2.01] {
        let rpm = 600. + 15. * (18.555 + amps);
        let (v, i) = supply::electrical(&sys, Some(rpm), true).ok_or("regulator feed missing")?;
        close(i, amps.min(2.));
        close(
            v,
            if amps < 0. {
                24. + 0.03 * amps
            } else {
                (24. + amps * 2.25).min(28.5)
            },
        );
    }
    assert_eq!(
        supply::electrical(&sys, Some(1800.), true),
        Some((28.5, 2.))
    );
    Ok(())
}

#[test]
fn counters_follow_different_drives_and_survive_restore() {
    let mut bank = Bank::default();
    let sys = SystemControls::running_defaults();
    for psi in [19.99, 20., 20.01] {
        let out = run(&mut bank, 360 * S, &engines(1200., psi), &sys);
        assert_eq!(out.windows.warnings.oil, psi < 20.);
        assert_eq!(out.windows.oil_tenths, Some(u32::from(psi > 20.)));
    }
    assert_eq!(bank.read(None, None).windows.tach_tenths, Some(1));
    let mut resumed = bank.clone();
    let data = engines(2400., 65.);
    let a = run(&mut bank, 360 * S - 1, &data, &sys);
    assert_eq!(a.windows.oil_tenths, Some(1));
    assert_eq!(a, run(&mut resumed, 360 * S - 1, &data, &sys));
    assert_eq!(run(&mut bank, 1, &data, &sys).windows.oil_tenths, Some(2));
    let frozen = run(
        &mut bank,
        360 * S,
        &engines(0., 0.),
        &SystemControls::cold_and_dark(),
    );
    assert_eq!(
        (frozen.windows.tach_tenths, frozen.windows.oil_tenths),
        (Some(2), Some(2))
    );
}

#[test]
fn one_empty_tank_delay_and_sender_fault() {
    let mut bank = Bank::default();
    let mut sys = SystemControls::running_defaults();
    let mut data = engines(2200., 65.);
    data.fuel_tanks_lbs = [Some(0.), Some(30.01), None, None, None];
    let mut fuel =
        |dt, d: &EngineGauges, s: &SystemControls| run(&mut bank, dt, d, s).windows.warnings.fuel;
    assert_eq!(fuel(60 * S - 1, &data, &sys), [false; 2]);
    assert_eq!(fuel(1, &data, &sys), [false; 2]);
    assert_eq!(fuel(1, &data, &sys), [true, false]);
    assert_eq!(fuel(S / 2, &data, &sys), [false; 2]);
    assert_eq!(fuel(10 * S, &data, &sys), [true, false]);
    data.fuel_tanks_lbs = [Some(30.), Some(29.99), None, None, None];
    assert_eq!(fuel(59 * S, &data, &sys), [false; 2]);
    assert_eq!(fuel(S + 1, &data, &sys), [false, true]);
    data.fuel_tanks_lbs = [None; 5];
    assert_eq!(fuel(S, &data, &sys), [false; 2]);
    sys.auxiliary.failed_senders = [true, false];
    assert_eq!(fuel(1, &data, &sys), [true, false]);
    assert_eq!(fuel(S, &data, &SystemControls::cold_and_dark()), [false; 2]);
}

#[test]
fn voltage_flash_duration_dim_and_momentary_test() {
    let mut lamps = warnings::Lamps::default();
    let mut sys = Switches::new(true);
    let mut step = |dt, sw, volts| lamps.step(dt, sw, Some(volts), None, [None; 2], [None; 2]);
    assert!(!step(1, sys, 24.501).volts);
    assert!(!step(1, sys, 24.5).volts);
    assert!(step(S / 2 - 1, sys, 24.499).volts);
    assert!(!step(1, sys, 24.499).volts);
    assert!(!step(9 * S + S / 2 - 1, sys, 24.499).volts);
    sys.dim = true;
    let steady = step(2, sys, 24.499);
    assert!(steady.volts && steady.dim);
    sys.test = true;
    assert_eq!(
        step(1, sys, 24.),
        Warnings {
            fuel: [true; 2],
            vacuum: [true; 2],
            volts: true,
            oil: true,
            dim: false
        }
    );
    assert_eq!(step(10 * S + S / 2, sys, 24.), Warnings::default());
    sys.test = false;
    assert_eq!(step(1, sys, 24.), steady);
}

#[test]
fn clock_sources_rollover_selection_and_power_cycle() {
    let mut clock = clock::Clock::default();
    let idle = Buttons::default();
    let select = Buttons {
        select: true,
        ..idle
    };
    let control = Buttons {
        control: true,
        ..idle
    };
    let press = |c: &mut clock::Clock, buttons| {
        c.step(1, buttons, true, Some(0.));
        c.step(1, idle, true, Some(0.));
    };
    assert_eq!(clock.upper(24., None), Some(Environment::Volts(24.)));
    for expected in [
        Environment::Fahrenheit(14.),
        Environment::Celsius(-10.),
        Environment::Volts(28.5),
    ] {
        press(
            &mut clock,
            Buttons {
                environment: true,
                ..idle
            },
        );
        assert_eq!(clock.upper(28.5, Some(-10.)), Some(expected));
        if !matches!(expected, Environment::Volts(_)) {
            assert_eq!(clock.upper(28.5, None), None);
        }
    }
    assert_eq!(clock.lower(None), None);
    assert_eq!(clock.lower(Some(86400.)).map(|x| x.seconds), Some(0));
    press(&mut clock, select);
    press(
        &mut clock,
        Buttons {
            control: true,
            ..select
        },
    );
    press(&mut clock, select);
    press(&mut clock, control);
    press(&mut clock, select);
    assert_eq!(
        clock.lower(Some(86399.)).map(|x| (x.mode, x.seconds)),
        Some((Timing::Local, 3599))
    );
    clock.step(S * 100, select, false, Some(0.));
    assert_eq!(
        clock.lower(Some(86399.)).map(|x| x.mode),
        Some(Timing::Universal)
    );
    clock.step(1, idle, true, Some(0.));
    assert_eq!(
        clock.lower(Some(86399.)).map(|x| x.mode),
        Some(Timing::Universal)
    );
}

#[test]
fn select_test_flight_reset_and_elapsed_run_hidden() {
    let mut clock = clock::Clock::default();
    let idle = Buttons::default();
    let select = Buttons {
        select: true,
        ..idle
    };
    let control = Buttons {
        control: true,
        ..idle
    };
    let read = |c: &clock::Clock| c.lower(Some(0.)).map(|x| (x.mode, x.seconds));
    clock.step(3 * S - 1, select, true, Some(0.));
    assert_eq!(read(&clock), Some((Timing::Universal, 0)));
    clock.step(2, select, true, Some(0.));
    assert_eq!(read(&clock), Some((Timing::Test, 0)));
    clock.step(1, idle, true, Some(0.));
    for _ in 0..2 {
        clock.step(1, select, true, Some(0.));
        clock.step(1, idle, true, Some(0.));
    }
    clock.step(3 * S - 1, control, true, Some(0.));
    assert_eq!(read(&clock), Some((Timing::Flight, 6)));
    clock.step(2, control, true, Some(0.));
    assert_eq!(read(&clock), Some((Timing::Flight, 359940)));
    clock.step(1, idle, true, Some(0.));
    assert_eq!(read(&clock), Some((Timing::Flight, 0)));
    clock.step(1, select, true, Some(0.));
    clock.step(1, idle, true, Some(0.));
    clock.step(1, control, true, Some(0.));
    for _ in 0..4 {
        clock.step(1, select, true, Some(0.));
        clock.step(S, idle, true, Some(0.));
    }
    assert_eq!(read(&clock), Some((Timing::Elapsed, 4)));
    clock.step(360000 * S, idle, true, Some(0.));
    assert_eq!(read(&clock), Some((Timing::Elapsed, 359999)));
    clock.step(1, control, true, Some(0.));
    assert_eq!(read(&clock), Some((Timing::Elapsed, 0)));
}

#[test]
fn regulator_and_master_gate_receivers_and_each_counter_hits_its_tick() {
    let mut bank = Bank::default();
    let mut sys = SystemControls::running_defaults();
    let data = engines(2400., 60.);
    for _ in 0..3599 {
        let sample = run(&mut bank, S / 10, &data, &sys);
        assert!(sample.windows.avionics_powered);
    }
    sys.auxiliary.avionics = false;
    let before = run(&mut bank, S / 10 - 1, &data, &sys).windows;
    assert!(!before.avionics_powered);
    assert_eq!((before.tach_tenths, before.oil_tenths), (Some(0), Some(0)));
    let after = run(&mut bank, 1, &data, &sys).windows;
    assert_eq!((after.tach_tenths, after.oil_tenths), (Some(1), Some(1)));
    sys.auxiliary.avionics = true;
    sys.auxiliary.battery = false;
    assert!(!run(&mut bank, 1, &data, &sys).windows.avionics_powered);
}

#[test]
fn local_tens_and_units_wrap_without_changing_utc_or_minutes() {
    let mut clock = clock::Clock::default();
    let idle = Buttons::default();
    let select = Buttons {
        select: true,
        ..idle
    };
    let control = Buttons {
        control: true,
        ..idle
    };
    let utc = Some(19. * 3600. + 59. * 60.);
    let press = |c: &mut clock::Clock, b| {
        c.step(1, b, true, utc);
        c.step(1, idle, true, utc);
    };
    press(&mut clock, select);
    clock.step(S, select, true, utc);
    press(
        &mut clock,
        Buttons {
            control: true,
            ..select
        },
    );
    let read = |c: &clock::Clock| {
        c.lower(utc)
            .map(|t| (t.seconds / 3600, t.seconds % 3600 / 60, t.hide_digit))
    };
    clock.step(S / 2 - 2, idle, true, utc);
    assert_eq!(read(&clock), Some((19, 59, None)));
    clock.step(1, idle, true, utc);
    assert_eq!(read(&clock), Some((19, 59, Some(0))));
    press(&mut clock, control);
    assert_eq!(read(&clock), Some((20, 59, Some(0))));
    press(&mut clock, select);
    for hour in [21, 22, 23, 20] {
        press(&mut clock, control);
        assert_eq!(read(&clock), Some((hour, 59, Some(1))));
    }
    press(&mut clock, select);
    assert_eq!(read(&clock), Some((20, 59, None)));
    for _ in 0..3 {
        press(&mut clock, select);
    }
    assert_eq!(read(&clock), Some((19, 59, None)));
}

mod drives;
mod instruments;
