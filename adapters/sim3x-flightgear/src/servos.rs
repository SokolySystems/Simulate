//! The autopilot's servos: the attitude the flight director asks for, flown with
//! FlightGear's ailerons, elevator and elevator trim.

use sim3x_avionics::sensed::{Sensed, Servos as Report, Yoke};
use sim3x_avionics::suite::afcs::{Commands, ServoCommands};

use crate::protocol::{Record, line};

/// The airspeed the gains are for: the controls work with the square of the speed.
const GAINS_AT_KT: f64 = 100.0;
/// Turning toward the attitude: rate per degree off it, and the fastest, degrees per
/// second.
const ROLL_PER_S: f64 = 1.2;
const ROLL_FASTEST: f64 = 12.0;
const PITCH_PER_S: f64 = 0.8;
const PITCH_FASTEST: f64 = 4.0;
/// Share of the control's travel for each degree per second off that rate, and for each
/// degree that adds up to.
const AILERON: [f64; 2] = [0.02, 0.012];
const ELEVATOR: [f64; 2] = [0.03, 0.04];
/// The most the servos hold of either control.
const MOST: f64 = 0.6;
/// The trim motor: what the elevator holds on average over this long, seconds, starts it
/// above the first share and stops it below the second. Full travels per second.
const EFFORT_OVER_S: f64 = 1.5;
const TRIM_FROM: f64 = 0.06;
const TRIM_UNTIL: f64 = 0.015;
const TRIM_PER_S: f64 = 0.03;
const SWITCH_PER_S: f64 = 0.06;

/// Where FlightGear's controls are to stand: 1 is the right aileron up, the elevator down
/// and the trim nose down.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Controls {
    /// The ailerons.
    pub aileron: f64,
    /// The elevator.
    pub elevator: f64,
    /// The elevator trim.
    pub trim: f64,
}

impl Controls {
    /// The controls as `record` has them.
    #[must_use]
    pub fn of(record: &Record) -> Self {
        let at = |name: &str| {
            let path = format!("/controls/flight/{name}");
            record.number(&path).unwrap_or_default()
        };
        Self {
            aileron: at("aileron"),
            elevator: at("elevator"),
            trim: at("elevator-trim"),
        }
    }

    /// The line that puts them there.
    #[must_use]
    pub fn line(self) -> String {
        line(&[self.aileron, self.elevator, self.trim])
    }
}

/// The pitch and roll servos and the pitch trim motor.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Servos {
    /// What the servos hold of the ailerons and the elevator, while they are engaged.
    held: Option<[f64; 2]>,
    before: Commands,
    effort: f64,
    trimming: bool,
}

impl Servos {
    /// Moves the `controls` for `dt_s` as the avionics that read `sensed` ask, or as the
    /// yoke's trim switch does. While neither moves any there is nothing to send, and the
    /// pilot has them.
    pub fn drive(
        &mut self,
        asked: &ServoCommands,
        yoke: Yoke,
        (sensed, controls): (&Sensed, Controls),
        dt_s: f64,
    ) -> Option<Controls> {
        let mut moved = controls;
        let switched = f64::from(yoke.trim.signum()) * SWITCH_PER_S * dt_s;
        moved.trim = (moved.trim - switched).clamp(-1.0, 1.0);
        let attitude = sensed.attitude.zip(asked.follow).filter(|_| dt_s > 0.0);
        let Some((attitude, follow)) = attitude else {
            *self = Self::default();
            return (yoke.trim != 0).then_some(moved);
        };
        let is = Commands {
            roll_deg: attitude.roll_deg,
            pitch_deg: attitude.pitch_deg,
        };
        // They take the controls over where the pilot has them.
        let begins = self.held.is_none();
        let before = if begins { is } else { self.before };
        let mut held = self.held.unwrap_or([controls.aileron, controls.elevator]);
        self.before = is;
        let ias_kt = sensed.air.map_or(GAINS_AT_KT, |air| air.ias_kt);
        let share = (GAINS_AT_KT / ias_kt.max(1.0)).powi(2).clamp(0.4, 2.5);
        let rate = |now: f64, was: f64| (now - was) / dt_s;
        let toward = |off: f64, per_s: f64, fastest: f64| (off * per_s).clamp(-fastest, fastest);
        let roll = toward(follow.roll_deg - is.roll_deg, ROLL_PER_S, ROLL_FASTEST)
            - rate(is.roll_deg, before.roll_deg);
        let pitch = toward(follow.pitch_deg - is.pitch_deg, PITCH_PER_S, PITCH_FASTEST)
            - rate(is.pitch_deg, before.pitch_deg);
        let works = [(roll, AILERON), (-pitch, ELEVATOR)];
        let mut put = [0.0; 2];
        for ((held, put), (off, [at_once, with_time])) in held.iter_mut().zip(&mut put).zip(works) {
            *held = (*held + share * with_time * off * dt_s).clamp(-MOST, MOST);
            *put = (*held + share * at_once * off).clamp(-MOST, MOST);
        }
        self.held = Some(held);
        [moved.aileron, moved.elevator] = put;
        moved.trim = self.trim(moved, dt_s);
        Some(moved)
    }

    /// Runs the trim motor until the elevator servo holds nothing.
    fn trim(&mut self, moved: Controls, dt_s: f64) -> f64 {
        self.effort += (moved.elevator - self.effort) * (dt_s / EFFORT_OVER_S).min(1.0);
        self.trimming = self.effort.abs() > if self.trimming { TRIM_UNTIL } else { TRIM_FROM };
        let run = if self.trimming {
            self.effort.signum() * TRIM_PER_S * dt_s
        } else {
            0.0
        };
        (moved.trim + run).clamp(-1.0, 1.0)
    }

    /// What the servos tell the avionics.
    #[must_use]
    pub fn report(&self, yoke: Yoke) -> Report {
        Report {
            available: true,
            disconnect_held: yoke.disconnect,
            pitch_effort: -self.effort / MOST,
            trim_switch: yoke.trim != 0,
            trim_failed: false,
        }
    }
}
