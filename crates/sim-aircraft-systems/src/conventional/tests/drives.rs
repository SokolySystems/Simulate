use super::*;

#[test]
fn usable_fuel_keeps_tank_indices_and_gross_warning_delay() {
    let mut bank = Bank::default();
    let mut g = engines(2400., 65.);
    let mut sys = SystemControls::running_defaults();
    g.fuel_lb_per_gal = 6.;
    for (gross, usable) in [
        (0., 0.),
        (1.49, 0.),
        (1.5, 0.),
        (1.51, 0.01),
        (28., 26.5),
        (28.1, 26.5),
    ] {
        g.fuel_tanks_lbs = [Some(gross * 6.), Some(24.5 * 6.), None, None, None];
        let [left, right] = run(&mut bank, S, &g, &sys).usable_gal;
        assert!(left.is_some_and(|v| (v - usable).abs() < 1e-10));
        assert_eq!(right, Some(23.));
    }
    g.fuel_tanks_lbs = [Some(5.01 * 6.), Some(4.99 * 6.), None, None, None];
    let out = run(&mut bank, 61 * S, &g, &sys);
    assert!(
        out.usable_gal
            .into_iter()
            .all(|g| g.is_some_and(|v| v < 5.))
    );
    assert_eq!(out.windows.warnings.fuel, [false, true]);
    for bad in [None, Some(-1.), Some(f64::NAN), Some(f64::INFINITY)] {
        g.fuel_tanks_lbs = [bad, Some(117.), None, None, None];
        assert_eq!(run(&mut bank, S, &g, &sys).usable_gal, [None, Some(18.)]);
        g.fuel_tanks_lbs = [Some(117.), bad, None, None, None];
        assert_eq!(run(&mut bank, S, &g, &sys).usable_gal, [Some(18.), None]);
    }
    g.fuel_tanks_lbs = [Some(117.), Some(147.), None, None, None];
    for (fail, expected) in [
        ([true, false], [None, Some(23.)]),
        ([false, true], [Some(18.), None]),
    ] {
        sys.auxiliary.failed_senders = fail;
        let out = run(&mut bank, S, &g, &sys);
        assert_eq!(out.usable_gal, expected);
        assert_eq!(out.oil_psi, Some(65.));
    }
    sys.auxiliary.failed_senders = [false; 2];
    for bad in [0., -1., f64::NAN, f64::INFINITY] {
        g.fuel_lb_per_gal = bad;
        assert_eq!(run(&mut bank, S, &g, &sys).usable_gal, [None; 2]);
    }
}

#[test]
fn oil_transmitters_do_not_drive_the_pressure_switch() {
    let mut bank = Bank::default();
    let mut g = engines(2400., 70.);
    let [e, ..] = &mut g.engines;
    e.oil_temp_deg_f = 180.;
    let mut sys = SystemControls::running_defaults();
    sys.auxiliary.failed_oil_pressure = true;
    let hot = run(&mut bank, 360 * S, &g, &sys);
    assert_eq!((hot.oil_temp_f, hot.oil_psi), (Some(180.), None));
    assert_eq!(hot.windows.oil_tenths, Some(1));
    assert!(!hot.windows.warnings.oil);
    assert!(
        run(&mut bank, 12 * S, &engines(0., 0.), &sys)
            .windows
            .warnings
            .oil
    );
    sys.auxiliary.failed_oil_pressure = false;
    sys.auxiliary.failed_oil_temperature = true;
    let out = run(&mut bank, S, &g, &sys);
    assert_eq!((out.oil_temp_f, out.oil_psi), (None, Some(70.)));
    assert_eq!(out.usable_gal, hot.usable_gal);
    sys.auxiliary.failed_oil_temperature = false;
    sys.auxiliary.battery = false;
    let off = run(&mut bank, S, &g, &sys);
    assert_eq!(
        (off.oil_temp_f, off.oil_psi, off.usable_gal),
        (None, None, [None; 2])
    );
    sys.auxiliary.battery = true;
    g.fuel_tanks_lbs = [None; 5];
    let [e, ..] = &mut g.engines;
    e.sources.temperature = false;
    assert_eq!(run(&mut bank, S, &g, &sys).oil_psi, Some(70.));
    let [e, ..] = &mut g.engines;
    e.sources.temperature = true;
    e.oil_pressure_psi = f64::NAN;
    let out = run(&mut bank, S, &g, &sys);
    assert_eq!((out.oil_temp_f, out.oil_psi), (Some(180.), None));
}

#[test]
fn electric_flags_run_up_on_different_feeds_and_coast() {
    let mut bank = Bank::default();
    let g = engines(0., 0.);
    let mut s = SystemControls::cold_and_dark();
    assert_eq!(run(&mut bank, 0, &g, &s).gyros, Gyros::default());
    s.auxiliary.battery = true;
    let before = run(&mut bank, 30 * S - 1, &g, &s).gyros;
    assert!(!before.turn_ready && before.turn_speed > 0.);
    let rated = run(&mut bank, 1, &g, &s);
    assert!(rated.gyros.turn_ready && !rated.gyros.heading_ready);
    s.auxiliary.failed_turn_feed = true;
    let failed = run(&mut bank, 1, &g, &s);
    assert!(!failed.gyros.turn_ready);
    assert!(
        (failed.battery_a.zip(rated.battery_a)).is_some_and(|(a, b)| (a - b - 0.27).abs() < 1e-8)
    );
    s.auxiliary.avionics = true;
    assert!(!run(&mut bank, 30 * S - 1, &g, &s).gyros.heading_ready);
    assert!(run(&mut bank, 1, &g, &s).gyros.heading_ready);
    let half = run(&mut bank, 420 * S - 1, &g, &s).gyros;
    assert_eq!(half.turn_speed, 0.5);
    s.auxiliary.failed_turn_feed = false;
    s.auxiliary.failed_heading = true;
    let almost = run(&mut bank, 15 * S - 1, &g, &s).gyros;
    assert!(!almost.turn_ready && !almost.heading_ready);
    assert!(run(&mut bank, 1, &g, &s).gyros.turn_ready);
    s.auxiliary.battery = false;
    let coast = run(&mut bank, 900 * S - 1, &g, &s).gyros;
    assert!(!coast.turn_ready && coast.turn_speed > 0.);
    assert_eq!(run(&mut bank, 1, &g, &s).gyros.turn_speed, 0.);
}

#[test]
fn horizon_uses_common_vacuum_and_retains_partial_speed_on_restore() {
    let mut bank = Bank::default();
    let mut s = SystemControls::running_defaults();
    let g = engines(2400., 60.);
    let warm = run(&mut bank, 0, &g, &s).gyros;
    assert!(warm.heading_ready && warm.turn_ready && warm.erection == 1.);
    s.auxiliary.failed_pumps = [true, false];
    s.auxiliary.battery = false;
    let one = run(&mut bank, 900 * S, &g, &s).gyros;
    assert!(!one.heading_ready && !one.turn_ready && one.erection == 1.);
    s.auxiliary.battery = true;
    s.auxiliary.failed_pumps = [true; 2];
    let half = run(&mut bank, 450 * S, &g, &s).gyros;
    assert!(half.turn_ready && half.heading_ready && half.erection == 0.5);
    let mut restored = bank.clone();
    assert_eq!(run(&mut bank, 450 * S, &g, &s).gyros.erection, 0.);
    s.auxiliary.failed_pumps = [false; 2];
    let low = engines(1079.99, 60.);
    let adequate = engines(1080.01, 60.);
    assert_eq!(run(&mut bank, 180 * S, &low, &s).gyros.erection, 0.);
    assert!(run(&mut bank, 179 * S, &adequate, &s).gyros.erection < 1.);
    assert_eq!(
        run(&mut bank, S, &engines(1080., 60.), &s).gyros.erection,
        1.
    );
    assert_eq!(run(&mut restored, 1, &g, &s).gyros.erection, 0.5);
    assert_eq!(run(&mut restored, 180 * S, &g, &s).gyros.erection, 1.);
}

#[test]
fn falling_horizon_holds_at_rest_and_never_moves_the_ball() {
    use sim_core::analog::Panel;
    let mut raw = Panel {
        attitude_rad: Some([0.8, 0.]),
        magnetic_rad: Some(2.),
        coordinator_rad_s: Some(0.04),
        lateral_m_s2: Some(-1.),
        ..Panel::default()
    };
    let mut shown = raw;
    let mut bank = Bank::default();
    let g = engines(2200., 60.);
    let mut sys = SystemControls::running_defaults();
    run(&mut bank, 0, &g, &sys).gyros.apply(&mut shown);
    assert_eq!(shown, raw);
    sys.auxiliary.failed_pumps = [true; 2];
    sys.auxiliary.failed_turn_feed = true;
    run(&mut bank, 450 * S, &g, &sys).gyros.apply(&mut shown);
    assert_eq!(shown.coordinator_rad_s, Some(0.02));
    assert!(shown.turn_flag);
    assert_eq!(shown.lateral_m_s2, Some(-1.));
    assert_eq!(shown.magnetic_rad, Some(2.));
    assert_eq!(shown.attitude_rad, Some([0.6, (-5_f32).to_radians()]));
    sys.auxiliary.failed_heading = true;
    let stopped = run(&mut bank, 450 * S, &g, &sys).gyros;
    stopped.apply(&mut raw);
    assert_eq!(raw.attitude_rad, Some([0., (-20_f32).to_radians()]));
    assert_eq!(raw.magnetic_rad, None);
    shown.attitude_rad = Some([-1., 0.42]);
    stopped.apply(&mut shown);
    assert_eq!(shown.attitude_rad, raw.attitude_rad);
    let mut absent = Panel::default();
    stopped.apply(&mut absent);
    assert_eq!(absent.attitude_rad, None);
}

#[test]
fn rated_vacuum_band_includes_both_limits_and_rejects_missing_drive() {
    for (vacuum, fraction) in [
        (None, 0.),
        (Some(f64::NAN), 0.),
        (Some(4.499), 0.),
        (Some(4.5), 1.),
        (Some(4.501), 1.),
        (Some(5.499), 1.),
        (Some(5.5), 1.),
        (Some(5.501), 0.),
    ] {
        let mut rotors = gyros::Rotors::default();
        let out = rotors.step(180 * S, false, false, Switches::default(), vacuum);
        assert_eq!(out.erection, fraction);
    }
}

#[test]
fn drive_timing_does_not_depend_on_frame_partition_or_reads() {
    let mut whole = Bank::default();
    let mut parts = Bank::default();
    let g = engines(2400., 65.);
    let mut sys = SystemControls::running_defaults();
    for powered in [true, false, true] {
        sys.auxiliary.battery = powered;
        sys.auxiliary.failed_pumps = [!powered; 2];
        let end = run(&mut whole, 180 * S, &g, &sys).gyros;
        for _ in 0..180 {
            run(&mut parts, S, &g, &sys);
        }
        assert_eq!(parts.read(None, None).gyros, end);
        assert_eq!(parts.read(Some(12.), Some(5.)).gyros, end);
    }
}
