//! How the pilot's hands and the autopilot's servos share the controls.

use sim_core::ControlInputs;

/// The servos' share of each control, from zero, released, to one, clutched in. Between
/// the two a servo pushes against the pilot's hand, and the control goes to where the two
/// efforts balance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ServoShares {
    /// Share of the throttle.
    pub throttle: f64,
    /// Share of the ailerons.
    pub aileron: f64,
    /// Share of the elevator.
    pub elevator: f64,
    /// Share of the rudder.
    pub rudder: f64,
}

impl ServoShares {
    /// Every servo released: the pilot flies.
    pub const RELEASED: Self = Self {
        throttle: 0.0,
        aileron: 0.0,
        elevator: 0.0,
        rudder: 0.0,
    };
    /// Every servo clutched in: the flight controller flies.
    pub const FULL: Self = Self {
        throttle: 1.0,
        aileron: 1.0,
        elevator: 1.0,
        rudder: 1.0,
    };
    /// A two-axis autopilot: the pilot keeps the throttle and the rudder.
    pub const TWO_AXIS: Self = Self {
        aileron: 1.0,
        elevator: 1.0,
        ..Self::RELEASED
    };

    /// Whether a servo moves any control.
    #[must_use]
    pub fn connected(&self) -> bool {
        [self.throttle, self.aileron, self.elevator, self.rudder]
            .iter()
            .any(|share| *share > 0.0)
    }

    /// The controls the surfaces follow when the pilot holds `pilot` and the flight
    /// controller drives the servos to `servo`.
    #[must_use]
    pub fn combine(&self, pilot: ControlInputs, servo: ControlInputs) -> ControlInputs {
        ControlInputs {
            throttle: shared(self.throttle, pilot.throttle, servo.throttle),
            roll: shared(self.aileron, pilot.roll, servo.roll),
            pitch: shared(self.elevator, pilot.pitch, servo.pitch),
            yaw: shared(self.rudder, pilot.yaw, servo.yaw),
        }
    }
}

/// A released or a clutched servo gives exactly the pilot's or its own value.
fn shared(share: f64, pilot: f64, servo: f64) -> f64 {
    if share <= 0.0 {
        pilot
    } else if share >= 1.0 {
        servo
    } else {
        pilot + share * (servo - pilot)
    }
}
