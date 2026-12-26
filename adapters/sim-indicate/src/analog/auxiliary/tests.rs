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
        };
        assert_eq!(angles(m), [-deg, deg, -deg, deg, -90.]);
    }
    let m = Movements {
        egt_f: Some(1199.99),
        flow_gph: Some(-0.01),
        suction_inhg: Some(2.99),
        battery_a: Some(-88.),
        peak_divisions: 18,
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
