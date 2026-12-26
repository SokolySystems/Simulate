//! Rotor inertia and loss of erection on the conventional installation.

use std::f64::consts::{PI, TAU};

use sim_core::{TICKS_PER_SECOND as S, analog::auxiliary::Switches};

// MM 34-20-00 p 201, operation notes and handling precautions. Measure
// speed in coast ticks, so a sequence of small steps lands exactly at rest.
const COAST: u64 = 900 * S;
const VACUUM_RUN: u64 = 180 * S;
// Supplement 7 p 14 calls for run-up before clearing the turn flag.
// Neither it nor Supplement 13 specifies motor acceleration. Assume 30 s
// to rated speed from rest on each electric drive and flag until rated.
const MOTOR_RUN: u64 = 30 * S;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Rotor {
    speed: u64,
}

impl Rotor {
    fn step(&mut self, dt: u64, drive: bool, warm: bool, run: u64) -> f32 {
        self.speed = if !drive {
            self.speed.saturating_sub(dt)
        } else if warm {
            COAST
        } else {
            (self.speed + dt.min(run) * (COAST / run)).min(COAST)
        };
        self.speed as f32 / COAST as f32
    }
}

// MM 34-20-00 p 201 gives minimum run-up and approximate rundown times,
// not a speed curve. Assume 95% response in those times. The regulator
// midpoint is 5 inHg. Assume rotor speed proportional to air jet speed,
// and hence to the square root of differential pressure.
const RATED_INHG: f64 = 5.;
const RESIDUAL: f64 = 0.05;
const ERECT: f64 = 0.5;

// Measure the exponential from the last pressure change. Equal elapsed
// ticks at constant pressure give the same answer across step lengths.
#[derive(Clone, Debug, Default, PartialEq)]
struct Horizon {
    initial: f64,
    target: f64,
    elapsed: u64,
}

impl Horizon {
    fn speed(&self) -> f64 {
        let interval = if self.target > self.initial {
            VACUUM_RUN
        } else {
            COAST
        };
        let remaining = RESIDUAL.powf(self.elapsed as f64 / interval as f64);
        self.target + (self.initial - self.target) * remaining
    }

    fn step(&mut self, dt: u64, vacuum: Option<f64>, warm: bool) -> f64 {
        let pressure = vacuum
            .filter(|v| v.is_finite() && *v > 0.)
            .unwrap_or_default();
        let target = (pressure / RATED_INHG).sqrt();
        if target != self.target {
            self.initial = if warm { target } else { self.speed() };
            self.target = target;
            self.elapsed = 0;
        }
        self.elapsed = self.elapsed.saturating_add(dt);
        self.speed()
    }
}

// Assume enough erection torque above half rated speed. Below that,
// lose authority continuously to the stopped indication at 5%.
fn erection(speed: f64) -> f32 {
    ((speed - RESIDUAL) / (ERECT - RESIDUAL)).clamp(0., 1.) as f32
}

/// Independent card position and slaving error. S13 pp 4–7 gives no
/// slaving rate. Assume a maximum 30 degrees per second after motor run-up.
#[derive(Clone, Debug, Default, PartialEq)]
struct Card {
    angle: Option<f64>,
    available: u64,
    aligned: bool,
}

impl Card {
    fn drive(&mut self, powered: bool, previous: u64, dt: u64, warm: bool) {
        if !powered {
            self.aligned = false;
            self.available = 0;
        } else {
            let wait = if warm {
                0
            } else {
                (COAST - previous).div_ceil(COAST / MOTOR_RUN)
            };
            self.available = self.available.saturating_add(dt.saturating_sub(wait));
        }
    }

    fn follow(&mut self, target: Option<f32>, ready: bool) {
        let seconds = std::mem::take(&mut self.available) as f64 / S as f64;
        let target = target.filter(|v| ready && v.is_finite()).map(f64::from);
        // A cold instrument starts at its mechanical reference. A running
        // installation's first sample is already synchronised.
        let current = *self.angle.get_or_insert(target.unwrap_or_default());
        let Some(to) = target else {
            self.aligned = false;
            return;
        };
        let error = (to - current + PI).rem_euclid(TAU) - PI;
        let limit = seconds * 30_f64.to_radians();
        // Allow for rounding either f32 input across the north seam.
        self.aligned = error.abs() <= limit + TAU * f64::from(f32::EPSILON);
        self.angle = Some(if self.aligned {
            to
        } else {
            (current + error.clamp(-limit, limit)).rem_euclid(TAU)
        });
    }
}

/// Speed and validity of the independent drives. The ball has no electrical feed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gyros {
    /// Turn rotor speed as a fraction of normal, including coast.
    pub turn_speed: f32,
    /// Powered and up to speed.
    pub turn_ready: bool,
    /// Remote electric heading reference up to speed and available.
    pub heading_ready: bool,
    /// Speed relative to the nominal 5 inHg drive.
    pub horizon_speed: f64,
    /// Mechanical heading behind HDG while invalid or still synchronising.
    pub held_heading_rad: Option<f32>,
    /// Fraction of normal horizon response, zero at the stopped indication.
    pub erection: f32,
}

/// Per-installation rotor state, included in the plant snapshot.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Rotors {
    initialized: bool,
    turn: Rotor,
    heading: Rotor,
    horizon: Horizon,
    card: Card,
}

impl Rotors {
    /// Only a first sample of an already running flight may start at rated speed.
    pub(super) fn step(
        &mut self,
        dt: u64,
        running: bool,
        powered: bool,
        switches: Switches,
        suction: Option<f64>,
    ) -> Gyros {
        let warm = !self.initialized && dt == 0 && running;
        self.initialized = true;
        let turn = powered && !switches.failed_turn_feed;
        let heading = powered && switches.avionics && !switches.failed_heading;
        let turn_speed = self.turn.step(dt, turn, warm, MOTOR_RUN);
        self.card.drive(heading, self.heading.speed, dt, warm);
        self.heading.step(dt, heading, warm, MOTOR_RUN);
        let horizon_speed = self.horizon.step(dt, suction, warm);
        Gyros {
            turn_speed,
            turn_ready: turn && self.turn.speed == COAST,
            heading_ready: heading && self.heading.speed == COAST,
            horizon_speed,
            held_heading_rad: self.held(),
            erection: erection(horizon_speed),
        }
    }

    fn held(&self) -> Option<f32> {
        self.card
            .angle
            .filter(|_| !self.card.aligned)
            .map(|v| v as f32)
    }

    /// Consume only the simulated time for which the electric rotor was ready.
    pub(super) fn follow(&mut self, target: Option<f32>, out: &mut Gyros) {
        self.card.follow(target, out.heading_ready);
        out.held_heading_rad = self.held();
    }
}

impl Gyros {
    /// Apply the drive response once to a fresh set of kinematic indications.
    /// The inclinometer and magnetic variation are independent of all three rotors.
    pub fn apply(self, panel: &mut sim_core::analog::Panel) {
        panel.turn_flag = !self.turn_ready;
        panel.coordinator_rad_s = panel.coordinator_rad_s.map(|rate| rate * self.turn_speed);
        panel.held_heading_rad = self.held_heading_rad;
        if !self.heading_ready || self.held_heading_rad.is_some() {
            panel.magnetic_rad = None;
        }
        if self.erection < 1. {
            // The manual specifies a changing then stationary indication, but
            // no direction of fall. Assume nose-down to the existing 20° display
            // stop. Quadratic sag keeps early drift small and accelerates the fall.
            let sag = (1. - self.erection).powi(2);
            panel.attitude_rad = panel.attitude_rad.map(|[roll, pitch]| {
                [
                    roll * (1. - sag),
                    pitch * (1. - sag) - 20_f32.to_radians() * sag,
                ]
            });
        }
    }
}
