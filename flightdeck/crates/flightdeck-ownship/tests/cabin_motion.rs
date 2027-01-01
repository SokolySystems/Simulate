//! Counterfactual flights. A second sensor exposed to outside air shares the
//! selected setting and atmosphere, but neither the GPS error nor the seal.
use flightdeck_ownship::{
    altimetry::{
        Altimeter, Class, Dial, HPA_PER_INCH, Inputs, Notice, Source, pressure_altitude_ft,
    },
    flight_phase::FlightPhase,
};

fn baro() -> Altimeter {
    let mut tape = Altimeter::default();
    assert!(tape.dial(Dial::InHg(2992)));
    tape
}

// The same lapse rate with a different sea-level temperature scales the
// equivalent standard-atmosphere thickness of the column.
fn outside(height: f64, isa: f64) -> f64 {
    height * 288.15 / (288.15 + isa)
}

fn wander(seconds: f64, amplitude: f64) -> f64 {
    amplitude * (std::f64::consts::TAU * seconds / 360.).sin()
}

#[derive(Clone, Copy, Debug, Default)]
struct Air {
    isa: f64,
    suction: f64,
    gps: f64,
    weather: f64,
}

fn ordinary(air: Air, rate: u64, level: u64) -> Option<String> {
    let mut dial = baro();
    let up = 600_000 / rate;
    let end = 2 * up + level;
    let drift = pressure_altitude_ft(1013.25 - air.weather * HPA_PER_INCH);
    for n in 0..=end {
        let now = n * 1000;
        let height = n.min(up).min(end - n) as f64 * rate as f64 / 60.;
        let device = outside(height, air.isa)
            + air.suction * n.min(30) as f64 / 30.
            + drift * n.saturating_sub(up).min(level) as f64 / 7200.;
        let gps = height + wander(n as f64, air.gps);
        let tape = dial.frame(&Inputs {
            now,
            phase: if n == 0 {
                FlightPhase::OnGround
            } else {
                FlightPhase::Airborne
            },
            device: Some((now, device)),
            gps: Some((now, gps)),
            ..Inputs::default()
        });
        if tape.blocked
            || tape.source != Source::Device
            || tape.class != Class::Baro
            || !matches!(tape.notice, None | Some(Notice::Check))
        {
            return Some(format!(
                "{air:?} {rate} fpm at {n} s, height {height:.1}, device {device:.1}, GPS {gps:.1}, {:?}",
                tape.notice
            ));
        }
    }
    None
}

#[test]
fn warm_and_cold_round_trips_keep_device_baro() {
    let mut failures = Vec::new();
    for isa in [-20., 20.] {
        for rate in [500, 1500] {
            failures.extend(ordinary(
                Air {
                    isa,
                    ..Air::default()
                },
                rate,
                0,
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn suction_and_wandering_gps_singly_and_together() {
    let mut failures = Vec::new();
    for (suction, gps) in [(130., 0.), (0., 40.), (130., 40.), (130., -40.)] {
        for rate in [500, 1500] {
            failures.extend(ordinary(
                Air {
                    suction,
                    gps,
                    ..Air::default()
                },
                rate,
                0,
            ));
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn two_hours_of_changing_pressure_do_not_seal_the_cabin() {
    let mut failures = Vec::new();
    for weather in [-0.5, 0.5] {
        failures.extend(ordinary(
            Air {
                weather,
                ..Air::default()
            },
            500,
            7200,
        ));
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn combined_climb_cruise_and_descent_keep_device_baro() {
    let mut failures = Vec::new();
    for isa in [-20., 20.] {
        for rate in [500, 1500] {
            for weather in [-0.5, 0.5] {
                for gps in [-40., 40.] {
                    let air = Air {
                        isa,
                        suction: 130.,
                        gps,
                        weather,
                    };
                    failures.extend(ordinary(air, rate, 7200));
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[derive(Debug)]
struct Seal {
    isa: f64,
    fpm: f64,
    delay: u64,
    stagger: bool,
    gps: f64,
}

impl Seal {
    fn height(&self, ms: u64) -> f64 {
        let start = if self.fpm > 0. { 100. } else { 15_000. };
        start + self.fpm * ms as f64 / 60_000.
    }

    fn run(&self) -> Result<(), String> {
        let mut dial = baro();
        let mut sensor = 0_f64;
        let mut held = 0_f64;
        let mut blocked = false;
        let correction = pressure_altitude_ft(29.92 * HPA_PER_INCH);
        let period = if self.stagger { 2000 } else { 1000 };
        let offset = if self.stagger { 750 } else { 0 };
        let seal = self.delay * 1000;
        for now in (0_u64..=seal + 60_000).step_by(250) {
            let g = now / period * period;
            let t = now.saturating_sub(offset) / period * period + offset;
            let cabin = outside(self.height(t.min(seal)), self.isa);
            let gps = self.height(g) + wander(g as f64 / 1000., self.gps);
            let tape = dial.frame(&Inputs {
                now,
                phase: FlightPhase::Airborne,
                gps: Some((g, gps)),
                device: (now >= offset).then_some((t, cabin)),
                ..Inputs::default()
            });
            if now < offset {
                continue;
            }
            if tape.source == Source::Device && !blocked {
                let shown = tape.feet.ok_or("blank device")?;
                let error = |ms| (outside(self.height(ms), self.isa) - correction - shown).abs();
                // Identical sampling time isolates the seal. Separately bound
                // the held number just before the following 250 ms frame.
                sensor = sensor.max(error(t));
                held = held.max(error(now + 250));
            } else if now < seal || tape.source != Source::Gps || tape.notice != Some(Notice::Cabin)
            {
                return Err(format!(
                    "{self:?} wrong source or note at {now} ms, {:?}",
                    tape.notice
                ));
            } else {
                blocked = true;
            }
        }
        if !blocked || sensor >= 300. || held >= 300. {
            return Err(format!(
                "{self:?} blocked {blocked}, seal {sensor:.2}, held {held:.2} ft"
            ));
        }
        Ok(())
    }
}

fn sealed_flights(direction: f64, stagger: bool) {
    let mut failures = Vec::new();
    for isa in [0., -20., 20.] {
        for gps in [0., -40., 40.] {
            for rate in [500., 1500., 3000.] {
                for delay in [0, 240] {
                    let test = Seal {
                        isa,
                        fpm: direction * rate,
                        delay,
                        stagger,
                        gps,
                    };
                    if let Err(error) = test.run() {
                        failures.push(error);
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn sealed_climbs_against_outside_air() {
    sealed_flights(1., false);
}

#[test]
fn sealed_descents_against_outside_air() {
    sealed_flights(-1., false);
}

#[test]
fn staggered_sensors_against_outside_air() {
    sealed_flights(1., true);
    sealed_flights(-1., true);
}

#[test]
fn recovery_requires_a_new_following_climb_in_the_current_air_mass() {
    for isa in [20., -20.] {
        let mut dial = baro();
        for n in 0..=450 {
            let now = n * 1000;
            let g = 8000. + n as f64 * 10.;
            let d = if n < 250 {
                outside(8000., isa)
            } else {
                outside(g, isa)
            };
            let tape = dial.frame(&Inputs {
                now,
                phase: FlightPhase::Airborne,
                device: Some((now, d)),
                gps: Some((now, g)),
                ..Inputs::default()
            });
            if (30..400).contains(&n) {
                assert!(tape.blocked, "ISA {isa} prematurely restored at {n} s");
            }
            if n == 400 {
                assert_eq!(tape.source, Source::Device, "ISA {isa} still blocked");
            }
        }
    }
}

#[test]
fn descending_in_warm_or_cold_air_keeps_device_baro() {
    let mut failures = Vec::new();
    for isa in [-20., 20.] {
        for rate in [500, 1500] {
            for gps in [0., -40., 40.] {
                let mut dial = baro();
                for n in 0..=600_000 / rate {
                    let now = n * 1000;
                    let height = 10_000. - (n * rate) as f64 / 60.;
                    let tape = dial.frame(&Inputs {
                        now,
                        phase: FlightPhase::Airborne,
                        device: Some((now, outside(height, isa) + 130.)),
                        gps: Some((now, height + wander(n as f64, gps))),
                        ..Inputs::default()
                    });
                    if tape.source != Source::Device || tape.blocked {
                        failures.push(format!(
                            "ISA {isa}, {rate} fpm, GPS {gps}, at {height:.1} ft"
                        ));
                        break;
                    }
                }
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn each_cabin_note_yields_to_weather_until_a_new_seal() {
    use flightdeck_ownship::altimetry::Station;
    let mut dial = baro();
    let mut i = Inputs {
        phase: FlightPhase::Airborne,
        station: Some(Station {
            id: "AAA".into(),
            elevation_ft: None,
            in_hg: 30.12,
            observed: 10,
            distance_nm: 5.,
        }),
        ..Inputs::default()
    };
    for n in 0..=70 {
        i.now = n * 1000;
        let g = n as f64 * 50.;
        i.gps = (n != 12 && n != 13 && n != 17 && n != 70).then_some((i.now, g));
        i.device = Some((i.now, if n < 20 { 0. } else { g.min(3000.) }));
        let t = dial.frame(&i);
        let expected = match n {
            10 | 69 => Some(Notice::Cabin),
            12 | 70 => Some(Notice::CabinNoGps),
            11 | 13..=49 => None,
            _ => continue,
        };
        assert_eq!(t.source, Source::Gps);
        assert_eq!(t.feet.is_some(), i.gps.is_some());
        assert!(t.blocked);
        assert_eq!(t.notice, expected, "{n}");
        assert_eq!(dial.dock_offer(&t), expected.is_none(), "{n}");
        if let Some(note) = expected {
            assert!(dial.acknowledge(note), "{note:?} at {n}");
        }
    }
}

#[test]
fn an_unseen_cabin_note_cannot_be_silenced() {
    let mut dial = baro();
    let mut i = Inputs {
        phase: FlightPhase::Airborne,
        pressurized: true,
        gps: Some((0, 100.)),
        ..Inputs::default()
    };
    assert_eq!(dial.frame(&i).notice, Some(Notice::Cabin));
    assert!(!dial.acknowledge(Notice::CabinNoGps));
    i.gps = None;
    assert_eq!(dial.frame(&i).notice, Some(Notice::CabinNoGps));
    assert!(!dial.acknowledge(Notice::Cabin));
    assert!(dial.acknowledge(Notice::CabinNoGps));
    i.gps = Some((0, 100.));
    assert_eq!(dial.frame(&i).notice, Some(Notice::Cabin));
}

#[test]
fn weather_allowance_never_erases_slow_real_motion() {
    for direction in [-1., 1.] {
        let mut dial = baro();
        for n in 0..=1200 {
            let now = n * 1000;
            let travel = n as f64 * 15. / 60.;
            let t = dial.frame(&Inputs {
                now,
                phase: FlightPhase::Airborne,
                device: Some((now, 1000.)),
                gps: Some((now, 1000. + direction * travel)),
                ..Inputs::default()
            });
            if travel >= 299. {
                assert!(
                    t.blocked,
                    "sealed at 15 ft/min still selected after {travel} ft"
                );
            }
        }
    }
}
