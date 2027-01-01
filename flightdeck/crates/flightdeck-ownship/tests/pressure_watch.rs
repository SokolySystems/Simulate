//! Split deliveries of one observation must not interrupt the pressure watch.
use flightdeck_ownship::{
    altimetry::{Altimeter, Inputs, Notice},
    flight_phase::FlightPhase,
};

#[test]
fn gps_arriving_last_still_supports_a_complete_shift() {
    let mut dial = Altimeter::default();
    for n in 0..=80 {
        let now = n * 1000;
        let mut i = Inputs {
            now,
            panel: Some((now, if n >= 50 { 401. } else { 100. })),
            device: Some((now, 100.)),
            phase: if n < 40 {
                FlightPhase::OnGround
            } else {
                FlightPhase::Airborne
            },
            parked: n < 40,
            ..Default::default()
        };
        dial.frame(&i);
        i.now = now + 100;
        i.gps = Some((i.now, 100.));
        let tape = dial.frame(&i);
        assert_eq!(tape.notice, (n == 80).then_some(Notice::Difference));
    }
}

#[test]
fn unsteady_or_taxiing_does_not_teach_an_offset_and_gps_support_is_logged() {
    for (parked, steady) in [(true, false), (false, true), (true, true)] {
        let mut dial = Altimeter::default();
        for n in 0..=80 {
            let now = n * 1000;
            let air = n >= 40;
            let p = if !air && !steady && n % 2 == 0 {
                150.
            } else {
                100.
            };
            let i = Inputs {
                now,
                panel: Some((now, p)),
                device: Some((now, if air { 420. } else { 100. })),
                gps: Some((now, p)),
                phase: if air {
                    FlightPhase::Airborne
                } else {
                    FlightPhase::OnGround
                },
                parked,
                ..Default::default()
            };
            let tape = dial.frame(&i);
            assert_eq!(tape.notice, None);
            if n == 80 {
                assert_eq!(tape.panel_supported, parked && steady);
            }
        }
    }
}

#[test]
fn gps_margin_requires_one_hundred_feet_even_when_both_are_plausible() {
    for (gps, eligible) in [(202., false), (201., true)] {
        let mut dial = Altimeter::default();
        for n in 0..=80 {
            let now = n * 1000;
            let air = n >= 40;
            let i = Inputs {
                now,
                panel: Some((now, if air { 402. } else { 0. })),
                device: Some((now, if air { 100. } else { 0. })),
                gps: Some((now, if air { gps } else { 0. })),
                phase: if air {
                    FlightPhase::Airborne
                } else {
                    FlightPhase::OnGround
                },
                parked: !air,
                ..Default::default()
            };
            let tape = dial.frame(&i);
            if n == 80 {
                assert_eq!(tape.notice.is_some(), eligible);
            }
        }
    }
}

#[test]
fn offset_is_learned_over_the_window_not_just_the_last_reading() {
    let mut dial = Altimeter::default();
    for n in 0..=61 {
        let now = n * 1000;
        let air = n > 30;
        let i = Inputs {
            now,
            panel: Some((
                now,
                if air {
                    312.
                } else if n == 30 {
                    25.
                } else {
                    0.
                },
            )),
            device: Some((now, 0.)),
            gps: Some((now, 0.)),
            parked: !air,
            phase: if air {
                FlightPhase::Airborne
            } else {
                FlightPhase::OnGround
            },
            ..Default::default()
        };
        let tape = dial.frame(&i);
        if n == 61 {
            assert_eq!(tape.notice, Some(Notice::Difference));
            assert_eq!(tape.difference_ft, Some(311.));
        }
    }
}

#[test]
fn interleaved_slow_sensors_cannot_hide_a_sealed_cabin() -> Result<(), &'static str> {
    use flightdeck_ownship::altimetry::{Dial, Source};
    let mut dial = Altimeter::default();
    dial.dial(Dial::Std);
    for n in 0_u64..=30 {
        let now = n * 250;
        let gps = now / 2000 * 2000;
        let device = now.saturating_sub(750) / 2000 * 2000 + 750;
        let i = Inputs {
            now,
            device: Some((device, 100.)),
            gps: Some((gps, 100. + gps as f64 * 0.05)),
            phase: FlightPhase::Airborne,
            ..Default::default()
        };
        let tape = dial.frame(&i);
        let error = 100. + now as f64 * 0.05 - tape.feet.ok_or("height")?;
        assert!(error < 300., "{error} ft at {now} ms");
        if n == 30 {
            assert_eq!(tape.source, Source::Gps);
        }
    }
    Ok(())
}

#[test]
fn a_stale_gps_poll_must_withdraw_the_airborne_comparison() {
    let mut dial = Altimeter::default();
    dial.dial(flightdeck_ownship::altimetry::Dial::Std);
    for n in 0..=61 {
        let now = n * 1000 + 300;
        let air = n > 30;
        let tape = dial.frame(&Inputs {
            now,
            panel: Some((now, if air { 350. } else { 0. })),
            device: Some((now, 0.)),
            gps: Some((now - 300, 0.)),
            phase: if air {
                FlightPhase::Airborne
            } else {
                FlightPhase::OnGround
            },
            parked: !air,
            ..Default::default()
        });
        if n == 61 {
            assert_eq!(tape.notice, Some(Notice::Difference));
            assert_eq!(tape.status_at(now + 2250).notice, None);
        }
    }
}

#[test]
fn active_note_does_not_blink_between_fresh_bursts() {
    let mut dial = Altimeter::default();
    for n in 0..=61 {
        let now = n * 1000;
        let air = n > 30;
        let mut i = Inputs {
            now,
            panel: Some((now, if air { 350. } else { 0. })),
            device: Some((now, 0.)),
            gps: Some((now, 0.)),
            phase: if air {
                FlightPhase::Airborne
            } else {
                FlightPhase::OnGround
            },
            parked: !air,
            ..Default::default()
        };
        let tape = dial.frame(&i);
        if n == 61 {
            assert_eq!(tape.notice, Some(Notice::Difference));
            i.now += 1000;
            i.panel = Some((i.now, 350.));
            assert_eq!(dial.frame(&i).notice, Some(Notice::Difference));
            i.device = Some((i.now, 0.));
            assert_eq!(dial.frame(&i).notice, Some(Notice::Difference));
            i.gps = None;
            assert_eq!(dial.frame(&i).notice, None);
        }
    }
}

#[test]
fn blocked_on_an_uncertain_launch_can_resolve_on_confirmed_ground() {
    use flightdeck_ownship::altimetry::{Dial, Source};
    let mut dial = Altimeter::default();
    dial.dial(Dial::InHg(2992));
    for n in 0..=12 {
        let now = n * 1000;
        let tape = dial.frame(&Inputs {
            now,
            device: Some((now, 0.)),
            gps: Some((now, if n == 0 { 400. } else { 0. })),
            phase: if n < 6 {
                FlightPhase::Unknown
            } else {
                FlightPhase::OnGround
            },
            parked: n >= 6,
            ..Default::default()
        });
        if n == 12 {
            assert_eq!(tape.source, Source::Device);
            assert_eq!(tape.notice, None);
        }
    }
}

#[test]
fn an_indoor_phone_keeps_its_pressure_when_the_first_gps_heights_settle() {
    use flightdeck_ownship::altimetry::{Dial, Source};
    let mut dial = Altimeter::default();
    dial.dial(Dial::InHg(2992));
    for n in 0..=20 {
        let now = n * 1000;
        let tape = dial.frame(&Inputs {
            now,
            device: Some((now, 0.)),
            gps: Some((now, if n < 5 { 400. } else { 0. })),
            ..Default::default()
        });
        assert!(!tape.blocked, "{n}");
        assert_eq!(tape.source, Source::Device, "{n}");
    }
}

#[test]
fn a_fast_launch_is_watched_before_flight_is_confirmed() {
    use flightdeck_ownship::altimetry::{Dial, Source};
    let mut dial = Altimeter::default();
    dial.dial(Dial::InHg(2992));
    for n in 0..=10 {
        let now = n * 1000;
        let tape = dial.frame(&Inputs {
            now,
            device: Some((now, 0.)),
            gps: Some((now, n as f64 * 50.)),
            moving: true,
            ..Default::default()
        });
        assert_eq!(tape.source == Source::Gps, n >= 3, "{n}");
    }
}
