use super::*;
use sim_core::analog::Panel;

fn speed_after(pressure: Option<f64>, seconds: u64) -> Gyros {
    gyros::Rotors::default().step(seconds * S, false, false, Switches::default(), pressure)
}

#[test]
fn horizon_pressure_response_and_erection_limits() {
    for p in [0., 1.25, 2.9, 4.499, 4.5, 4.501, 5., 5.499, 5.5, 5.501, 6.] {
        let rotor = speed_after(Some(p), 180);
        assert!((rotor.horizon_speed - 0.95 * (p / 5.).sqrt()).abs() < 1e-12);
    }
    for p in [None, Some(-1.), Some(f64::NAN), Some(f64::INFINITY)] {
        assert_eq!(speed_after(p, 180).horizon_speed, 0.);
    }
    let at = |ratio: f64| speed_after(Some(5. * (ratio / 0.95).powi(2)), 180).erection;
    assert_eq!(at(0.501), 1.);
    assert_eq!(at(0.5), 1.);
    assert!(at(0.499) < 1.);
    assert!((at(0.275) - 0.5).abs() < 1e-6);
    assert!(at(0.051) > 0.);
    assert_eq!(at(0.049), 0.);
}

#[test]
fn twenty_minutes_of_taxi_preserve_the_horizon_and_pump_warnings() {
    let sys = SystemControls::running_defaults();
    for rpm in [700., 1000.] {
        let mut bank = Bank::default();
        let cruise = engines(2300., 65.);
        let taxi = engines(rpm, 45.);
        run(&mut bank, 0, &cruise, &sys);
        for _ in 0..1200 {
            let out = run(&mut bank, S, &taxi, &sys);
            let mut panel = Panel {
                attitude_rad: Some([0.23, 0.04]),
                ..Default::default()
            };
            out.gyros.apply(&mut panel);
            assert!(panel.attitude_rad.is_some_and(|[r, p]| {
                (r - 0.23).to_degrees().abs() < 0.5 && (p - 0.04).to_degrees().abs() < 0.5
            }));
            assert_eq!(out.suction_inhg, Some(5. * (rpm / 1200.)));
            assert_eq!(out.windows.warnings.vacuum, [rpm == 700.; 2]);
        }
        let mut cold = Bank::default();
        let out = run(&mut cold, 1200 * S, &taxi, &sys);
        assert_eq!(out.gyros.erection, 1.);
        assert!((out.gyros.horizon_speed - (rpm / 1200.).sqrt()).abs() < 1e-7);
    }
}

#[test]
fn one_pump_is_enough_then_coast_and_restore_follow_simulated_time() {
    let mut bank = Bank::default();
    let mut sys = SystemControls::running_defaults();
    let cruise = engines(2400., 65.);
    let warm = run(&mut bank, 0, &cruise, &sys).gyros;
    assert!(warm.turn_ready && warm.heading_ready);
    for failed in [[true, false], [false, true]] {
        sys.auxiliary.failed_pumps = failed;
        assert_eq!(run(&mut bank, 1200 * S, &cruise, &sys).gyros, warm);
    }
    sys.auxiliary.failed_pumps = [true; 2];
    let partial = run(&mut bank, 60 * S, &cruise, &sys).gyros;
    assert_eq!(partial.erection, 1.);
    assert!(partial.horizon_speed < 1.);
    let mut restored = bank.clone();
    sys.auxiliary.failed_pumps = [false; 2];
    let recovered = run(&mut bank, 180 * S, &cruise, &sys).gyros;
    assert_eq!(recovered.erection, 1.);
    assert!((recovered.horizon_speed - (1. - 0.05 * (1. - partial.horizon_speed))).abs() < 1e-12);
    sys.auxiliary.failed_pumps = [true; 2];
    let middle = run(&mut restored, 390 * S, &cruise, &sys).gyros;
    assert!(middle.turn_ready && middle.heading_ready);
    assert!((middle.horizon_speed - 0.05_f64.sqrt()).abs() < 1e-12);
    assert!((0.0..1.0).contains(&middle.erection));
    let mut split = restored.clone();
    let end = run(&mut restored, 450 * S, &cruise, &sys).gyros;
    assert_eq!(end.erection, 0.);
    for _ in 0..4500 {
        run(&mut split, S / 10, &cruise, &sys);
    }
    assert_eq!(split, restored);
    sys.auxiliary.failed_pumps = [false; 2];
    assert_eq!(
        run(&mut restored, 180 * S, &cruise, &sys).gyros.erection,
        1.
    );
}

fn card(bank: &mut Bank, sys: &SystemControls, ticks: u64, degrees: Option<f32>) -> Panel {
    run(bank, ticks, &engines(2400., 65.), sys);
    let magnetic_rad = degrees.map(f32::to_radians);
    bank.follow_heading(magnetic_rad);
    let mut panel = Panel {
        magnetic_rad,
        ..Default::default()
    };
    bank.read(None, None).gyros.apply(&mut panel);
    panel
}

fn flagged_at(panel: Panel, degrees: f32) {
    assert_eq!(panel.magnetic_rad, None);
    assert!(
        panel
            .held_heading_rad
            .is_some_and(|v| (v.to_degrees() - degrees).abs() < 0.001)
    );
}

#[test]
fn card_holds_through_outage_and_slews_the_short_way_after_run_up() {
    let mut bank = Bank::default();
    let mut sys = SystemControls::running_defaults();
    assert!(card(&mut bank, &sys, 0, Some(350.)).magnetic_rad.is_some());
    sys.auxiliary.avionics = false;
    flagged_at(card(&mut bank, &sys, 1, Some(80.)), 350.);
    flagged_at(card(&mut bank, &sys, 900 * S, Some(170.)), 350.);
    sys.auxiliary.avionics = true;
    let mut split = bank.clone();
    flagged_at(card(&mut bank, &sys, 30 * S, Some(20.)), 350.);
    flagged_at(card(&mut bank, &sys, S / 2, Some(20.)), 5.);
    flagged_at(card(&mut split, &sys, 30 * S + S / 2, Some(20.)), 5.);
    flagged_at(card(&mut bank, &sys, 0, Some(20.)), 5.);
    let end = card(&mut bank, &sys, S / 2, Some(20.));
    assert_eq!(end.held_heading_rad, None);
    assert_eq!(end.magnetic_rad, Some(20_f32.to_radians()));
    assert_eq!(card(&mut split, &sys, S / 2, Some(20.)), end);
}

#[test]
fn invalid_heading_or_battery_loss_never_recentres_the_card() {
    let mut bank = Bank::default();
    let mut sys = SystemControls::running_defaults();
    card(&mut bank, &sys, 0, Some(45.));
    flagged_at(card(&mut bank, &sys, S, None), 45.);
    flagged_at(card(&mut bank, &sys, S, Some(f32::NAN)), 45.);
    flagged_at(card(&mut bank, &sys, S, Some(340.)), 15.);
    sys.auxiliary.battery = false;
    flagged_at(card(&mut bank, &sys, 3 * S, Some(341.)), 15.);
    sys.auxiliary.battery = true;
    flagged_at(card(&mut bank, &sys, S / 10, Some(342.)), 15.);
    flagged_at(card(&mut bank, &sys, S, Some(342.)), 345.);
    sys.auxiliary.failed_heading = true;
    flagged_at(card(&mut bank, &sys, S, Some(123.)), 345.);
}

#[test]
fn vacuum_transients_are_invariant_under_step_partition_and_snapshot_restore() {
    let mut whole = gyros::Rotors::default();
    let mut split = whole.clone();
    for (seconds, p) in [
        (65, 5.),
        (180, 2.9),
        (420, 0.),
        (12, 4.2),
        (15, 6.),
        (900, 0.),
        (180, 5.),
    ] {
        let update = |rotors: &mut gyros::Rotors, ticks| {
            rotors.step(ticks, true, true, Switches::new(true), Some(p))
        };
        let expected = update(&mut whole, seconds * S);
        let dt = S / 8;
        for _ in 1..8 * seconds {
            update(&mut split, dt);
        }
        let snapshot = split.clone();
        assert_eq!(update(&mut split, dt), expected);
        assert_eq!(whole, split);
        let mut restored = snapshot;
        assert_eq!(update(&mut restored, dt), expected);
        assert_eq!(restored, whole);
    }
}

#[test]
fn heading_input_after_an_unpowered_cold_start_waits_for_the_motor() {
    let mut bank = Bank::default();
    let mut sys = SystemControls::running_defaults();
    sys.auxiliary.avionics = false;
    flagged_at(card(&mut bank, &sys, 0, Some(75.)), 0.);
    sys.auxiliary.avionics = true;
    flagged_at(card(&mut bank, &sys, 30 * S - 1, Some(75.)), 0.);
    flagged_at(card(&mut bank, &sys, 2, Some(75.)), 0.);
    flagged_at(card(&mut bank, &sys, S, Some(75.)), 30.);
    let locked = card(&mut bank, &sys, 3 * S / 2, Some(75.));
    assert_eq!(locked.magnetic_rad, Some(75_f32.to_radians()));
    assert_eq!(locked.held_heading_rad, None);
}

#[test]
fn horizon_uses_common_vacuum_and_retains_partial_speed_on_restore() {
    let mut bank = Bank::default();
    let mut sys = SystemControls::running_defaults();
    let cruise = engines(2400., 60.);
    run(&mut bank, 0, &cruise, &sys);
    sys.auxiliary.failed_pumps = [true, false];
    sys.auxiliary.battery = false;
    let one = run(&mut bank, 900 * S, &cruise, &sys).gyros;
    assert!(!one.heading_ready && !one.turn_ready);
    assert_eq!(one.horizon_speed, 1.);
    sys.auxiliary.failed_pumps = [true; 2];
    let onset = 900. * 0.5_f64.ln() / 0.05_f64.ln();
    let before = run(
        &mut bank,
        (onset * 1000.).floor() as u64 * (S / 1000),
        &cruise,
        &sys,
    )
    .gyros;
    assert!(before.horizon_speed > 0.5);
    assert_eq!(before.erection, 1.);
    let mut saved = bank.clone();
    let after = run(&mut bank, S / 1000, &cruise, &sys).gyros;
    assert!(after.horizon_speed < 0.5 && after.erection < 1.);
    assert_eq!(run(&mut saved, S / 1000, &cruise, &sys).gyros, after);
    sys.auxiliary.failed_pumps = [false, true];
    assert_eq!(run(&mut saved, S, &cruise, &sys).gyros.erection, 1.);
}
