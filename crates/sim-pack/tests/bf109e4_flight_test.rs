//! Verification of the Messerschmitt Bf 109 E-4 package (`vehicles/bf109e4`): its test
//! card against the validation record, and a take-off with the moving parts.
//! The package is read from its folder; the application does not embed it.

use jsbsim::Fdm;
use sim_pack::{CalibrationReport, DirectoryPackageSource, LoadedSyspack, evaluate_package};

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

const PACKAGE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../vehicles/bf109e4");
const RECORD: &str = include_str!("../../../vehicles/bf109e4/performance/validation.json");
const PROVENANCE: &str = include_str!("../../../instruments/luftwaffe-1940-fighter/PROVENANCE.md");
/// Frames of the flight model in one second.
const RATE_HZ: u32 = 120;

fn package() -> TestResult<LoadedSyspack> {
    Ok(LoadedSyspack::load(&DirectoryPackageSource::new(PACKAGE))?)
}

/// Every card row as `(name, residual, passed)`, named as in the record.
fn card_rows(report: &CalibrationReport) -> Vec<(String, f64, bool)> {
    let stalls = report
        .stalls
        .iter()
        .map(|r| (r.label.clone(), r.residual_kcas, r.passed));
    let climbs = report.climbs.iter().map(|r| {
        let name = format!("climb {:.0} ft", r.pressure_alt_ft);
        (name, r.residual_fpm, r.passed)
    });
    let cruises = report.cruises.iter().map(|r| {
        let name = format!(
            "cruise {:.0} ft {:.0} rpm",
            r.pressure_alt_ft, r.commanded_rpm
        );
        (name, r.residual_ktas, r.passed)
    });
    let times = report
        .climb_times
        .iter()
        .map(|r| (r.label.clone(), r.residual_pct, r.passed));
    stalls.chain(climbs).chain(times).chain(cruises).collect()
}

/// Every instrument builds its mechanism, sits on the panel and has a row in the source notes.
#[test]
fn bf109e4_instruments_are_complete_and_sourced() -> TestResult {
    let loaded = package()?;
    let pack = loaded.instrument_pack().ok_or("no instrument pack")?;
    for item in &pack.instruments {
        item.mechanism()?;
        assert!(
            PROVENANCE.contains(&format!("| `{}` |", item.id)),
            "{} has no source row",
            item.id
        );
        assert!(pack.layout.iter().any(|slot| slot.instrument == item.id));
    }
    Ok(())
}

#[test]
fn bf109e4_card_matches_the_validation_record() -> TestResult {
    let report = evaluate_package(&package()?)?;
    let md = report.to_markdown();
    let record: serde_json::Value = serde_json::from_str(RECORD)?;
    let rows = card_rows(&report);
    for (key, passed) in [("passing", true), ("failing", false)] {
        let mut flown: Vec<&str> = rows
            .iter()
            .filter(|r| r.2 == passed)
            .map(|r| r.0.as_str())
            .collect();
        let mut listed: Vec<&str> = record[key]
            .as_array()
            .ok_or("missing row list")?
            .iter()
            .filter_map(serde_json::Value::as_str)
            .collect();
        flown.sort_unstable();
        listed.sort_unstable();
        assert_eq!(flown, listed, "{key} rows:\n{md}");
    }
    for (name, residual, _) in &rows {
        let recorded = record["row_residuals"][name.as_str()]
            .as_f64()
            .ok_or_else(|| format!("no recorded residual for {name}"))?;
        // Percent for climb times, feet per minute for climb rates, knots for the rest.
        let rate = name.starts_with("climb") && !name.starts_with("climb time");
        let slack = if rate { 10.0 } else { 0.5 };
        assert!(
            (residual - recorded).abs() <= slack,
            "{name}: residual {residual:.1}, recorded {recorded:.1}\n{md}"
        );
    }
    Ok(())
}

/// A model loaded from the package, with the engine running at `throttle`.
fn model(settings: &[(&str, f64)]) -> TestResult<Fdm> {
    let package = package()?;
    let files = package.build_jsbsim_resolver()?;
    let (path, model) = package.jsbsim_model()?;
    let mut fdm = Fdm::new()?;
    fdm.load_model(&files, path, model)?;
    for (property, value) in [
        ("fcs/mixture-cmd-norm", 1.0),
        ("fcs/advance-cmd-norm", 1.0),
        ("propulsion/magneto_cmd", 3.0),
        ("propulsion/set-running", -1.0),
    ] {
        fdm.set_property(property, value)?;
    }
    for (property, value) in settings {
        fdm.set_property(property, *value)?;
    }
    fdm.run_ic()?;
    Ok(fdm)
}

/// The aircraft standing on its wheels with the engine idling.
fn parked() -> TestResult<Fdm> {
    let mut fdm = model(&[
        ("ic/terrain-elevation-ft", 0.0),
        ("ic/h-sl-ft", 6.2),
        ("ic/vt-fps", 0.0),
        ("ic/theta-deg", 14.0),
        ("gear/gear-cmd-norm", 1.0),
        ("gear/gear-pos-norm", 1.0),
        ("fcs/left-brake-cmd-norm", 1.0),
        ("fcs/right-brake-cmd-norm", 1.0),
    ])?;
    run(&mut fdm, 15)?;
    Ok(fdm)
}

fn run(fdm: &mut Fdm, seconds: u32) -> TestResult {
    for _ in 0..seconds * RATE_HZ {
        fdm.run()?;
    }
    Ok(())
}

/// Degrees the nose has turned from `from_rad`, in `-180..180`.
fn turned_deg(fdm: &mut Fdm, from_rad: f64) -> TestResult<f64> {
    let turned = (fdm.get_property("attitude/psi-rad")? - from_rad).to_degrees();
    Ok((turned + 180.0).rem_euclid(360.0) - 180.0)
}

/// One frame of a plain pilot: tail up at 45 kt, then the climb attitude.
fn hold(fdm: &mut Fdm, psi0: f64) -> TestResult {
    let kcas = fdm.get_property("velocities/vc-kts")?;
    let want = if kcas < 45.0 {
        14.0
    } else if kcas < 76.0 {
        5.0
    } else {
        11.0
    };
    let pitch_error = fdm.get_property("attitude/theta-deg")? - want;
    let q = fdm.get_property("velocities/q-rad_sec")?;
    let elevator = if kcas < 45.0 {
        -0.4
    } else {
        (pitch_error * 0.06 + q * 0.6).clamp(-1.0, 1.0)
    };
    fdm.set_property("fcs/elevator-cmd-norm", elevator)?;
    let yaw = turned_deg(fdm, psi0)?.to_radians();
    let r = fdm.get_property("velocities/r-rad_sec")?;
    fdm.set_property(
        "fcs/rudder-cmd-norm",
        (yaw * 6.0 + r * 3.0).clamp(-1.0, 1.0),
    )?;
    let phi = fdm.get_property("attitude/phi-rad")?;
    let p = fdm.get_property("velocities/p-rad_sec")?;
    fdm.set_property("fcs/aileron-cmd-norm", (-phi * 3.0 - p).clamp(-1.0, 1.0))?;
    fdm.run()?;
    Ok(())
}

fn expect(fdm: &mut Fdm, property: &str, want: f64, slack: f64) -> TestResult {
    let at = fdm.get_property(property)?;
    assert!(
        (at - want).abs() <= slack,
        "{property} at {at:.3}, not {want}"
    );
    Ok(())
}

#[test]
fn bf109e4_takes_off_straight_and_retracts_its_gear() -> TestResult {
    let mut fdm = parked()?;
    // The manual's ground attitude of 17 degrees at the wing root, less 1.7 of incidence.
    expect(&mut fdm, "attitude/theta-deg", 15.3, 0.7)?;
    expect(&mut fdm, "velocities/vg-fps", 0.0, 0.05)?;
    expect(&mut fdm, "systems/door[0]/pos-norm", 0.0, 0.01)?;
    expect(&mut fdm, "systems/door[2]/pos-norm", 1.0, 0.01)?;

    fdm.set_property("fcs/flap-cmd-norm", 20.0 / 42.0)?;
    run(&mut fdm, 5)?;
    for brake in ["fcs/left-brake-cmd-norm", "fcs/right-brake-cmd-norm"] {
        fdm.set_property(brake, 0.0)?;
    }
    fdm.set_property("fcs/throttle-cmd-norm", 1.0)?;
    let psi0 = fdm.get_property("attitude/psi-rad")?;
    let start = fdm.get_property("position/distance-from-start-mag-mt")?;
    let ground = fdm.get_property("position/h-agl-ft")?;
    let mut worst_deg: f64 = 0.0;
    let mut distance_m = f64::NAN;
    for _ in 0..40 * RATE_HZ {
        hold(&mut fdm, psi0)?;
        worst_deg = worst_deg.max(turned_deg(&mut fdm, psi0)?.abs());
        if fdm.get_property("position/h-agl-ft")? - ground > 65.6 {
            distance_m = fdm.get_property("position/distance-from-start-mag-mt")? - start;
            break;
        }
    }
    // RAE R and M 2361: no tendency to swing. E-3 specification: 420 m to a height of 20 m.
    assert!(worst_deg < 10.0, "swung {worst_deg:.0} deg on the run");
    assert!(
        (300.0..500.0).contains(&distance_m),
        "20 m high after {distance_m:.0} m, specified 420 m"
    );

    fdm.set_property("gear/gear-cmd-norm", 0.0)?;
    fdm.set_property("fcs/flap-cmd-norm", 0.0)?;
    for _ in 0..15 * RATE_HZ {
        hold(&mut fdm, psi0)?;
    }
    for property in [
        "gear/gear-pos-norm",
        "gear/unit[1]/pos-norm",
        "gear/unit[2]/pos-norm",
        "fcs/flap-pos-deg",
    ] {
        expect(&mut fdm, property, 0.0, 0.01)?;
    }
    // The manual's climb: radiator flaps half closed.
    expect(&mut fdm, "systems/door[2]/pos-norm", 0.5, 0.05)?;
    // The tailwheel is fixed, and the simulator draws it only while its leg is down.
    expect(&mut fdm, "gear/unit[0]/pos-norm", 1.0, 1e-6)?;
    Ok(())
}

/// One integral or command kept inside `-limit..limit`.
fn within(value: f64, limit: f64) -> f64 {
    value.clamp(-limit, limit)
}

/// The aircraft in balanced flight with level wings at `mph` calibrated, near 10,000 ft.
/// Returns the model and the share of the aileron that holds the wings level.
fn balanced(mph: f64) -> TestResult<(Fdm, f64)> {
    let mut fdm = model(&[
        ("ic/h-sl-ft", 10_000.0),
        ("ic/vc-kts", mph / 1.150_779),
        ("ic/theta-deg", -5.0),
        ("ic/alpha-deg", -1.0),
        ("fcs/throttle-cmd-norm", 0.9),
        ("gear/gear-cmd-norm", 0.0),
        ("gear/gear-pos-norm", 0.0),
    ])?;
    let (mut roll_sum, mut yaw_sum, mut pitch_sum) = (0.0_f64, 0.0_f64, 0.0_f64);
    for _ in 0..15 * RATE_HZ {
        let phi = fdm.get_property("attitude/phi-rad")?;
        let p = fdm.get_property("velocities/p-rad_sec")?;
        roll_sum = within(roll_sum + phi * 0.005, 1.0);
        let aileron = within(-phi * 3.0 - p - roll_sum, 1.0);
        fdm.set_property("fcs/aileron-cmd-norm", aileron)?;
        let beta = fdm.get_property("aero/beta-rad")?;
        let r = fdm.get_property("velocities/r-rad_sec")?;
        yaw_sum = within(yaw_sum - beta * 0.005, 0.5);
        fdm.set_property("fcs/rudder-cmd-norm", within(yaw_sum - beta + r, 1.0))?;
        let fast = fdm.get_property("velocities/vc-kts")? * 1.150_779 - mph;
        pitch_sum = (pitch_sum + fast * 0.002).clamp(-30.0, 10.0);
        let want = (-5.0 + fast + pitch_sum).clamp(-40.0, 10.0);
        let error = fdm.get_property("attitude/theta-deg")? - want;
        let q = fdm.get_property("velocities/q-rad_sec")?;
        fdm.set_property("fcs/elevator-cmd-norm", within(error * 0.03 + q * 0.5, 1.0))?;
        fdm.run()?;
    }
    expect(&mut fdm, "attitude/phi-deg", 0.0, 0.5)?;
    expect(&mut fdm, "aero/beta-deg", 0.0, 0.5)?;
    expect(&mut fdm, "velocities/vc-kts", mph / 1.150_779, 2.0)?;
    let trim = fdm.get_property("fcs/aileron-force-limited")?;
    Ok((fdm, trim))
}

/// Seconds to 45 degrees of bank to one side, `1.0` right or `-1.0` left. The pilot
/// brings on `share` of the aileron evenly over `applied_s` and holds it.
fn seconds_to_bank(mph: f64, share: f64, applied_s: f64, side: f64) -> TestResult<f64> {
    let (mut fdm, trim) = balanced(mph)?;
    let mut seconds = 0.0;
    while side * fdm.get_property("attitude/phi-deg")? < 45.0 && seconds < 12.0 {
        // The model cuts the command to the pilot's strength; ask for the share after that.
        let command = fdm.get_property("fcs/aileron-cmd-norm")?;
        let kept = fdm.get_property("fcs/aileron-force-limited")? / command;
        let want = trim + side * share * f64::min(1.0, seconds / applied_s);
        let gain = if kept.is_finite() && kept > 0.05 {
            1.0 / kept
        } else {
            1.0
        };
        fdm.set_property("fcs/aileron-cmd-norm", within(want * gain, 1.0))?;
        fdm.run()?;
        seconds += 1.0 / f64::from(RATE_HZ);
    }
    Ok(seconds)
}

/// RAE R and M 2361, Fig. 15: time to 45 degrees of bank at five speeds. Every row of the
/// record is flown, the ones that miss the measured time too, and must match what it says.
#[test]
fn bf109e4_rolls_as_the_record_says() -> TestResult {
    let record: serde_json::Value = serde_json::from_str(RECORD)?;
    let rolls = &record["time_to_bank_45_deg"];
    let tolerance = rolls["tolerance_s"].as_f64().ok_or("no tolerance")?;
    let rows = rolls["rows"].as_array().ok_or("no roll rows")?;
    assert_eq!(rows.len(), 5, "Fig. 15 has five points");
    for row in rows {
        let read = |key: &str| row[key].as_f64().ok_or_else(|| format!("no {key}"));
        let (mph, share, applied) = (read("mph")?, read("aileron_share")?, read("applied_s")?);
        let right = seconds_to_bank(mph, share, applied, 1.0)?;
        let left = seconds_to_bank(mph, share, applied, -1.0)?;
        let mean = f64::midpoint(right, left);
        let recorded = read("model_s")?;
        assert!(
            (mean - recorded).abs() <= 0.1,
            "{mph} mph: {mean:.2} s ({right:.2} right, {left:.2} left), recorded {recorded:.2} s"
        );
        let passed = (mean - read("measured_s")?).abs() <= tolerance;
        assert_eq!(
            Some(passed),
            row["passed"].as_bool(),
            "{mph} mph: {mean:.2} s"
        );
    }
    Ok(())
}
