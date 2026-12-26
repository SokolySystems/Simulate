//! Exercise the same controller and measured intervals as the interactive window.

use super::*;

const SIZE: [u32; 2] = [1440, 810];
const BASE: u64 = 1440 * 810;
const MID: u64 = 1280 * 720;
const LOW: u64 = 1024 * 576;

fn feed(q: &mut Quality, frames: u32, dt: f64) {
    for i in 0..frames {
        q.presented(dt, i % 2 == 0, SIZE, true);
    }
}

fn settle(q: &mut Quality) {
    feed(q, 10, 0.05);
    assert!(q.settling_s < 1e-9);
}

fn overloaded(q: &mut Quality) {
    feed(q, 80, 0.025);
}

fn healthy(q: &mut Quality) {
    feed(q, 120, 1.0 / 60.0);
}

fn start(mode: Mode) -> Quality {
    let mut q = Quality::default();
    q.configure(mode, true);
    settle(&mut q);
    q
}

#[test]
fn admission_is_explicit_and_only_catalog_eyes_can_adapt() {
    let yes = Authorization::Interactive { adaptive: true };
    let no = Authorization::Interactive { adaptive: false };
    for ground in [Ground::Catalog, Ground::Streamed, Ground::Unavailable] {
        assert_eq!(
            Authorization::default().mode(true, true, ground, false),
            Mode::Off
        );
        assert_eq!(yes.mode(false, true, ground, false), Mode::Off);
        assert_eq!(yes.mode(true, false, ground, false), Mode::Off);
        assert_eq!(yes.mode(true, true, ground, true), Mode::Override);
    }
    assert_eq!(yes.mode(true, true, Ground::Unavailable, false), Mode::Off);
    assert_eq!(no.mode(true, true, Ground::Catalog, false), Mode::Off);
    assert_eq!(yes.mode(true, true, Ground::Catalog, false), Mode::Active);
    for auth in [yes, no] {
        assert_eq!(
            auth.mode(true, true, Ground::Streamed, false),
            Mode::Observe
        );
    }
    assert_eq!(
        PresentationSettings::default(),
        PresentationSettings {
            adaptive: false,
            overlay: false
        }
    );
}

#[test]
fn two_consecutive_overloads_and_six_seconds_are_both_required() {
    let mut q = start(Mode::Active);
    assert_eq!(q.pixels(u64::MAX, true), BASE);
    overloaded(&mut q);
    overloaded(&mut q);
    assert_eq!(q.pixels(BASE, true), BASE, "only four seconds resident");
    healthy(&mut q);
    overloaded(&mut q);
    assert_eq!(
        q.pixels(BASE, true),
        BASE,
        "an intervening good window breaks the streak"
    );
    overloaded(&mut q);
    assert!(q.hold_split());
    for _ in 0..4 {
        assert_eq!(
            q.pixels(BASE, false),
            BASE,
            "retained pixel dimensions are immutable"
        );
    }
    assert_eq!(q.pixels(BASE, true), MID);
    settle(&mut q);
    for _ in 0..2 {
        overloaded(&mut q);
        assert_eq!(q.pixels(BASE, true), MID);
    }
    overloaded(&mut q);
    assert_eq!(q.pixels(BASE, true), LOW);
    settle(&mut q);
    for _ in 0..5 {
        overloaded(&mut q);
        assert_eq!(q.pixels(BASE, true), LOW);
    }
}

#[test]
fn recovery_requires_three_healthy_windows_per_step_and_real_scenery_work() {
    let mut q = start(Mode::Active);
    for step in [MID, LOW] {
        for _ in 0..3 {
            overloaded(&mut q);
        }
        assert_eq!(q.pixels(BASE, true), step);
        settle(&mut q);
    }
    for (current, next) in [(LOW, MID), (MID, BASE)] {
        healthy(&mut q);
        healthy(&mut q);
        for _ in 0..120 {
            q.presented(1.0 / 60.0, false, SIZE, true);
        }
        assert_eq!(q.pixels(BASE, true), current);
        for _ in 0..2 {
            healthy(&mut q);
            assert_eq!(q.pixels(BASE, true), current);
        }
        healthy(&mut q);
        assert_eq!(q.pixels(BASE, false), current);
        assert_eq!(q.pixels(BASE, true), next);
        settle(&mut q);
    }
    assert!(!q.hold_split());
}

#[test]
fn streaming_recommends_without_changing_the_baseline_or_holding_cadence()
-> Result<(), &'static str> {
    for mode in [Mode::Observe, Mode::Override, Mode::Off] {
        let mut q = start(mode);
        for _ in 0..5 {
            overloaded(&mut q);
            for budget in [u64::MAX, 1_333_333, BASE, 382_901] {
                assert_eq!(q.pixels(budget, true), budget);
                assert!(!q.hold_split());
            }
        }
        let report = q.report.ok_or("no telemetry")?;
        assert_eq!(report.mode, mode);
        assert_eq!(report.size, SIZE);
        assert_eq!(
            report.rung,
            if mode == Mode::Observe {
                Rung::Medium
            } else {
                Rung::High
            }
        );
    }
    Ok(())
}

#[test]
fn warmup_loading_and_discontinuities_cannot_create_pressure() -> Result<(), &'static str> {
    let mut q = start(Mode::Active);
    assert!(q.report.is_none());
    for _ in 0..12 {
        q.presented(0.120, true, SIZE, true);
        feed(&mut q, 60, 1.0 / 60.0);
        assert_eq!(q.pixels(BASE, true), BASE);
    }
    let rates = q.report.ok_or("no report")?.rates;
    assert!((rates.display_hz - 60.0).abs() < 1e-6);
    assert!(rates.p95_ms < 17.0);
    assert_eq!(rates.missed_pct, 0.0);
    for invalid in [0.0, -1.0, 0.25, f64::NAN, f64::INFINITY] {
        overloaded(&mut q);
        q.presented(invalid, true, SIZE, true);
        settle(&mut q);
        overloaded(&mut q);
        assert_eq!(q.pixels(BASE, true), BASE);
        q.configure(Mode::Active, true);
        settle(&mut q);
    }
    Ok(())
}

#[test]
fn half_second_reports_include_actual_submissions_and_nearest_rank_p95() -> Result<(), &'static str>
{
    let mut q = start(Mode::Off);
    feed(&mut q, 30, 1.0 / 60.0);
    let first = q.report.ok_or("first half second")?;
    assert_eq!(first.rates.retained_pct, 50.0);
    assert!((first.rates.scenery_hz - 30.0).abs() < 1e-6);
    feed(&mut q, 19, 0.025);
    assert_eq!(q.report, Some(first), "do not invalidate cached chrome yet");
    q.presented(0.025, true, [1024, 576], false);
    let next = q.report.ok_or("next half second")?;
    assert!(!next.optical_idle);
    assert_eq!(next.size, [1024, 576]);
    assert!((next.rates.display_hz - 50.0).abs() < 1e-6);
    assert!((next.rates.scenery_hz - 26.0).abs() < 1e-6);
    assert_eq!(next.rates.missed_pct, 40.0);
    assert_eq!(next.rates.retained_pct, 48.0);
    assert_eq!(next.rates.p95_ms, 25.0);
    let mut window = Measurements::default();
    for i in 0..100 {
        window.push(if i < 95 { 0.016 } else { 0.030 }, true);
    }
    assert_eq!(window.rates(FrameTarget::default()).p95_ms, 16.0);
    window.push(0.030, true);
    assert_eq!(window.rates(FrameTarget::default()).p95_ms, 30.0);
    for _ in 0..100 {
        window.push(0.020, false);
    }
    assert_eq!(window.rates(FrameTarget::default()).retained_pct, 100.0);
    assert_eq!(window.rates(FrameTarget::default()).p95_ms, 20.0);
    Ok(())
}
