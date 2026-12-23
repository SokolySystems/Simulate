//! The servos at the controls of a simple aircraft.

use sim3x_avionics::sensed::{Servos as Report, Yoke};
use sim3x_avionics::suite::afcs::{Commands, ServoCommands};

use super::Tree;
use crate::{Controls, Sensing, Servos, yoke};

const DT_S: f64 = 0.02;

/// An aircraft whose controls work with the square of its speed, as FlightGear flies it.
struct Aircraft {
    tree: Tree,
    servos: Servos,
    sensing: Sensing,
    /// Bank and pitch, degrees, and their rates.
    is: [f64; 2],
    rates: [f64; 2],
    controls: Controls,
    ias_kt: f64,
    asked: ServoCommands,
}

impl Aircraft {
    fn at(ias_kt: f64) -> Self {
        // The pilot holds the nose with the elevator, out of trim.
        let controls = Controls {
            aileron: 0.05,
            elevator: -0.2,
            trim: 0.0,
        };
        Self {
            tree: Tree::flying(),
            servos: Servos::default(),
            sensing: Sensing::default(),
            is: [0.0, 2.0],
            rates: [0.0, 0.0],
            controls,
            ias_kt,
            asked: ServoCommands::default(),
        }
    }

    fn follow(&mut self, roll_deg: f64, pitch_deg: f64) {
        self.asked.follow = Some(Commands {
            roll_deg,
            pitch_deg,
        });
    }

    fn fly(&mut self, seconds: f64) {
        for _ in 0..(seconds / DT_S) as usize {
            let Controls {
                aileron,
                elevator,
                trim,
            } = self.controls;
            for (path, value) in [
                ("/orientation/roll-deg", self.is[0]),
                ("/orientation/pitch-deg", self.is[1]),
                (
                    "/instrumentation/airspeed-indicator/indicated-speed-kt",
                    self.ias_kt,
                ),
                ("/controls/flight/aileron", aileron),
                ("/controls/flight/elevator", elevator),
                ("/controls/flight/elevator-trim", trim),
            ] {
                self.tree.set(path, value);
            }
            let record = self.tree.record();
            let held = yoke(&record);
            let report = self.servos.report(held);
            let sensed = self.sensing.sense(&record, report, 1.0, DT_S);
            let at = (&sensed, Controls::of(&record));
            if let Some(moved) = self.servos.drive(&self.asked, held, at, DT_S) {
                self.controls = read_back(&moved.line());
            }
            self.respond();
        }
    }

    /// A Cessna turns some 60 degrees a second with full aileron at 100 knots. It flies
    /// straight with a little of it held against the propeller, and level at 2 degrees with
    /// a fifth of the elevator or as much trim.
    fn respond(&mut self) {
        let pressure = (self.ias_kt / 100.0).powi(2);
        let roll = 60.0 * (self.controls.aileron - 0.05) * pressure;
        let nose_up = -(self.controls.elevator + 1.5 * self.controls.trim) - 0.2;
        let pitch = 30.0 * nose_up * pressure - 0.4 * (self.is[1] - 2.0);
        for ((is, rate), (to, lag_s)) in self
            .is
            .iter_mut()
            .zip(&mut self.rates)
            .zip([(roll, 0.15), (pitch, 0.3)])
        {
            *rate += (to - *rate) * DT_S / lag_s;
            *is += *rate * DT_S;
        }
    }
}

/// The controls as FlightGear takes them from the line.
fn read_back(line: &str) -> Controls {
    let words: Vec<f64> = line
        .trim_end()
        .split('\t')
        .map(|w| w.parse().unwrap())
        .collect();
    Controls {
        aileron: words[0],
        elevator: words[1],
        trim: words[2],
    }
}

#[test]
fn the_servos_fly_the_attitude_at_every_speed_and_trim_the_elevator_free() {
    for ias_kt in [60.0, 100.0, 150.0] {
        let mut aircraft = Aircraft::at(ias_kt);
        aircraft.follow(20.0, 5.0);
        let mut most = 0.0_f64;
        for _ in 0..80 {
            aircraft.fly(0.5);
            most = most.max(aircraft.is[0]);
        }
        let [roll, pitch] = aircraft.is;
        assert!((roll - 20.0).abs() < 0.3, "{ias_kt} kt: bank {roll}");
        assert!((pitch - 5.0).abs() < 0.3, "{ias_kt} kt: pitch {pitch}");
        assert!(most < 22.0, "{ias_kt} kt: went to {most}");
        let elevator = aircraft.controls.elevator;
        assert!(elevator.abs() < 0.07, "{ias_kt} kt: still holds {elevator}");
        assert!(aircraft.controls.trim < -0.05, "nose up");
    }
}

#[test]
fn engaging_takes_the_controls_over_where_they_are() {
    let mut aircraft = Aircraft::at(100.0);
    let pilot = aircraft.controls;
    aircraft.fly(1.0);
    assert_eq!(
        aircraft.controls, pilot,
        "nothing is sent while nobody asks"
    );
    let [roll, pitch] = aircraft.is;
    aircraft.follow(roll, pitch);
    aircraft.fly(DT_S);
    let moved = (aircraft.controls.elevator - pilot.elevator).abs();
    assert!(moved < 0.02, "the elevator jumped by {moved}");
}

#[test]
fn the_trim_switch_works_with_the_autopilot_off() {
    let mut aircraft = Aircraft::at(100.0);
    aircraft.tree.set("/sim3x/yoke/trim", 1);
    aircraft.fly(1.0);
    let Controls { elevator, trim, .. } = aircraft.controls;
    assert!(
        (trim + 0.06).abs() < 0.002,
        "nose up at the switch's speed: {trim}"
    );
    assert_eq!(elevator, -0.2);
    let held = yoke(&aircraft.tree.record());
    assert_eq!(
        held,
        Yoke {
            disconnect: false,
            trim: 1
        }
    );
    let report: Report = aircraft.servos.report(held);
    assert!(report.trim_switch && report.available);
}
