use super::*;
use sim_core::analog::auxiliary::Warnings;

fn angles(m: Movements) -> [f64; 5] {
    let mut n = InstrumentNeedles::default();
    m.pose(&mut n);
    [120, 121, 122, 123, 124].map(|ch| (n.angle_rad(ch).to_degrees() * 1000.).round() / 1000.)
}

#[test]
fn opposing_crescents_and_independent_peak_index() {
    for (u, deg) in [(0., 121.), (0.5, 90.), (1., 59.), (1.01, 59.)] {
        let m = Movements {
            egt_f: Some(1200. + 450. * u),
            flow_gph: Some(18. * u),
            suction_inhg: Some(3. + 4. * u),
            battery_a: Some(120. * u - 60.),
            peak_divisions: 9,
            ..Default::default()
        };
        assert_eq!(angles(m), [-deg, deg, -deg, deg, -90.]);
    }
    let m = Movements {
        egt_f: Some(1199.99),
        flow_gph: Some(-0.01),
        suction_inhg: Some(2.99),
        battery_a: Some(-88.),
        peak_divisions: 18,
        ..Default::default()
    };
    assert_eq!(angles(m), [-126., 126., -126., 121., -59.]);
    assert_eq!(
        angles(Movements::default()),
        [-126., 126., -126., 90., -121.]
    );
    let m = Movements {
        egt_f: Some(1200.01),
        flow_gph: Some(0.01),
        suction_inhg: Some(3.01),
        battery_a: Some(f64::NAN),
        peak_divisions: 0,
        ..Default::default()
    };
    assert_eq!(angles(m), [-120.999, 120.966, -120.845, 90., -121.]);
}

fn text(window: Window, w: &Windows) -> String {
    let line = window.line(Some(w));
    line.bytes
        .into_iter()
        .take(usize::from(line.columns))
        .map(char::from)
        .collect()
}

#[test]
fn warnings_are_fixed_width_and_dark_when_absent() -> Result<(), &'static str> {
    for name in [
        "environment",
        "time",
        "tach",
        "hours",
        "fuel",
        "oil",
        "vacuum",
        "volts",
    ] {
        let window = Window::from_token(name).ok_or(name)?;
        assert_eq!(window.line(None).bytes, [b' '; 16]);
        assert_eq!(window.line(Some(&Windows::default())).bytes, [b' '; 16]);
    }
    assert!(Window::from_token("gps").is_none());
    let mut w = Windows {
        warnings: Warnings {
            fuel: [true, false],
            vacuum: [false, true],
            oil: true,
            volts: true,
            dim: false,
        },
        ..Default::default()
    };
    assert_eq!(text(Window::Fuel, &w), "L LOW FUEL  ");
    assert_eq!(text(Window::Vacuum, &w), "  VAC R");
    assert_eq!(text(Window::Oil, &w), "OIL PRESS");
    assert_eq!(text(Window::Volts, &w), "VOLTS");
    let bright = Window::Fuel.line(Some(&w));
    w.warnings.dim = true;
    w.warnings.fuel = [true; 2];
    assert_eq!(text(Window::Fuel, &w), "L LOW FUEL R");
    assert_eq!(Window::Fuel.line(Some(&w)).rgb, bright.rgb.map(|v| v / 4.));
    Ok(())
}

#[test]
fn counters_and_clock_digits() {
    let mut w = Windows {
        tach_tenths: Some(100_003),
        oil_tenths: Some(12345),
        ..Default::default()
    };
    assert_eq!(text(Window::Hours, &w), "1234.5");
    assert_eq!(text(Window::Tach, &w), "0000.3");
    for (mode, seconds, result) in [
        (Timing::Elapsed, 3599, "59:59 ET"),
        (Timing::Elapsed, 3600, "01:00 ET"),
        (Timing::Elapsed, 3601, "01:00 ET"),
        (Timing::Flight, 359999, "99:59 FT"),
        (Timing::Universal, 86399, "23:59 UT"),
        (Timing::Local, 0, "00:00 LT"),
        (Timing::Test, 0, "88:88 UT LT FTET"),
    ] {
        w.lower = Some(TimeField {
            mode,
            seconds,
            hide_digit: None,
        });
        assert_eq!(text(Window::Time, &w), result);
    }
    for (value, result) in [
        (Environment::Volts(28.49), "28.5 E"),
        (Environment::Fahrenheit(-22.), " -22 F"),
        (Environment::Celsius(-30.), " -30 C"),
    ] {
        w.upper = Some(value);
        assert_eq!(text(Window::Environment, &w), result);
    }
}

#[test]
fn opposed_hands_clamp_mirror_and_park_individually() {
    let pose = |usable_gal, oil_temp_f, oil_psi| {
        let mut n = InstrumentNeedles::default();
        Movements {
            usable_gal,
            oil_temp_f,
            oil_psi,
            ..Default::default()
        }
        .pose(&mut n);
        [116, 117, 118, 119].map(|c| (n.angle_rad(c).to_degrees() * 1000.).round() / 1000.)
    };
    for (u, d) in [(0., 121.), (0.5, 90.), (1., 59.), (1.01, 59.)] {
        assert_eq!(
            pose([Some(26.5 * u); 2], Some(250. * u), Some(120. * u)),
            [-d, d, -d, d]
        );
    }
    assert_eq!(
        pose([None, Some(26.5)], Some(-1.), None),
        [-126., 59., -121., 126.]
    );
    assert_eq!(
        pose([Some(0.), None], None, Some(0.)),
        [-121., 126., -126., 121.]
    );
    assert_eq!(
        pose([Some(f64::NAN); 2], Some(f64::INFINITY), None),
        [-126., 126., -126., 126.]
    );
    assert_eq!(
        pose([Some(18.), Some(23.)], Some(180.), Some(70.)),
        [-78.887, 67.189, -76.36, 84.833]
    );
}

#[test]
fn electric_hands_travel_independently_through_loss_and_return() {
    let on = Movements {
        usable_gal: [Some(26.5); 2],
        oil_psi: Some(120.),
        oil_temp_f: Some(250.),
        egt_f: Some(1450.),
        suction_inhg: Some(5.),
        flow_gph: Some(18.),
        battery_a: Some(60.),
        peak_divisions: 9,
    };
    let off = Movements {
        suction_inhg: on.suction_inhg,
        egt_f: on.egt_f,
        peak_divisions: 9,
        ..Default::default()
    };
    let mut state = HandMotion::default();
    let read = |state: &HandMotion| {
        let mut n = InstrumentNeedles::default();
        state.pose(&mut n);
        n
    };
    let dt = TickSpan::from_ticks(sim_core::TICKS_PER_SECOND / 10);
    state.step(TickSpan::ZERO, on);
    let before = read(&state);
    state.step(
        dt,
        Movements {
            usable_gal: [None, Some(26.5)],
            ..on
        },
    );
    let one = read(&state);
    assert!((one.angle_rad(116).to_degrees() + 71.).abs() < 0.001);
    for ch in 117..=124 {
        assert_eq!(one.angle_rad(ch), before.angle_rad(ch));
    }
    state.step(dt, on);
    state.step(dt, off);
    let moving = read(&state);
    assert_eq!(moving, read(&state));
    for ch in [116, 117, 118, 119, 121, 123] {
        assert!((moving.angle_rad(ch).to_degrees().abs() - 71.).abs() < 0.001);
    }
    for ch in [120, 122, 124] {
        assert_eq!(moving.angle_rad(ch), before.angle_rad(ch));
    }
    let mut restored = state.clone();
    for _ in 0..10 {
        state.step(dt, off);
    }
    restored.step(TickSpan::SECOND, off);
    let parked = read(&state);
    assert_eq!(parked, read(&restored));
    assert!((parked.angle_rad(123).to_degrees() - 90.).abs() < 0.001);
    for ch in [116, 117, 118, 119, 121] {
        assert!((parked.angle_rad(ch).to_degrees().abs() - 126.).abs() < 0.001);
    }
    state.step(dt, on);
    let returning = read(&state);
    assert!((returning.angle_rad(119).to_degrees() - 114.).abs() < 0.001);
    state.step(TickSpan::SECOND, on);
    assert_eq!(read(&state), before);
}
