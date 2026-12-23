//! The autopilot's servos: the attitude the flight director asks for, flown by the
//! aircraft's flight controller through the ailerons and the elevator.

use aviate_core::control::{Command, CommandSource, ControlMode, Setpoint};
use aviate_core::math::Quaternion;
use aviate_core::types::NormalizedThrust;
use aviate_hal_io::SystemCommand;
use glam::{DQuat, EulerRot};
use sim_flight_chain::{C172Board, ServoShares};
use sim3x_avionics::sensed::{Servos, Yoke};
use sim3x_avionics::suite::afcs::{Push, ServoCommands};

/// Largest share of a control that envelope protection takes: enough to feel and to fly
/// back with, and less than a pilot's arm.
const PUSH_SHARE: f64 = 0.45;
/// The effort the pitch servo is reported at is its mean over this long, seconds.
const EFFORT_OVER_S: f64 = 1.5;
/// Above this effort the trim motor runs, until it is below the lower one.
const TRIM_FROM: f64 = 0.06;
const TRIM_UNTIL: f64 = 0.015;
/// Speed of the trim motor for the servo and for the pilot's switch, full travels per
/// second.
const TRIM_PER_S: f64 = 0.03;
const SWITCH_PER_S: f64 = 0.06;

/// The pitch and roll servos and the pitch trim motor.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AttitudeServos {
    sequence: u32,
    effort: f64,
    trimming: bool,
}

impl AttitudeServos {
    /// Does what the avionics and the `yoke`'s trim switch ask of the servos for the next
    /// `dt_s`. The flight controller flies an attitude only while it goes on being told, so
    /// this belongs in every step.
    pub fn drive(&mut self, board: &mut C172Board, asked: &ServoCommands, yoke: Yoke, dt_s: f64) {
        if yoke.trim != 0 {
            run_trim(board, f64::from(yoke.trim.signum()) * SWITCH_PER_S * dt_s);
        }
        let shares = shares(asked);
        board.airframe_mut().set_servos(shares);
        if !shares.connected() {
            self.effort = 0.0;
            self.trimming = false;
            return;
        }
        if !board.controller().is_armed() {
            board.send_command(SystemCommand::Arm);
        }
        let follow = asked.follow.unwrap_or_default();
        let toward = |push: Option<Push>, held| push.map_or(held, |push| push.toward_deg);
        let roll_deg = toward(asked.push.roll, follow.roll_deg);
        let pitch_deg = toward(asked.push.pitch, follow.pitch_deg);
        let throttle = board.airframe().pilot_controls().throttle;
        self.sequence = self.sequence.wrapping_add(1);
        board.send_command(attitude(self.sequence, roll_deg, pitch_deg, throttle));
        if asked.follow.is_some() {
            self.trim(board, dt_s);
        }
    }

    /// Runs the trim motor until the elevator servo holds nothing.
    fn trim(&mut self, board: &mut C172Board, dt_s: f64) {
        let held = sim_flight_chain::servo_controls(board.last_command()).pitch;
        self.effort += (held - self.effort) * (dt_s / EFFORT_OVER_S).min(1.0);
        self.trimming = self.effort.abs() > if self.trimming { TRIM_UNTIL } else { TRIM_FROM };
        if self.trimming {
            run_trim(board, self.effort.signum() * TRIM_PER_S * dt_s);
        }
    }

    /// What the servos tell the avionics.
    #[must_use]
    pub fn report(&self, board: &C172Board, yoke: Yoke) -> Servos {
        let controller = board.controller();
        Servos {
            available: controller.is_ready() || controller.is_armed(),
            disconnect_held: yoke.disconnect,
            pitch_effort: self.effort,
            trim_switch: yoke.trim != 0,
            // Nothing in the simulated motor breaks.
            trim_failed: false,
        }
    }
}

/// Runs the elevator trim by `nose_up` of its full travel.
fn run_trim(board: &mut C172Board, nose_up: f64) {
    let airframe = board.airframe_mut();
    let mut controls = airframe.fdm().system_controls();
    let [_, elevator, _] = &mut controls.trim_norm;
    // The flight model's trim is positive nose down.
    *elevator = (*elevator - nose_up).clamp(-1.0, 1.0);
    airframe.set_system_controls(controls);
}

fn shares(asked: &ServoCommands) -> ServoShares {
    if asked.follow.is_some() {
        return ServoShares::TWO_AXIS;
    }
    // The force grows with how far the limit is exceeded.
    let pushing = |push: Option<Push>| push.map_or(0.0, |push| PUSH_SHARE * push.strength);
    ServoShares {
        aileron: pushing(asked.push.roll),
        elevator: pushing(asked.push.pitch),
        ..ServoShares::RELEASED
    }
}

fn attitude(sequence: u32, roll_deg: f64, pitch_deg: f64, throttle: f64) -> SystemCommand {
    let q = DQuat::from_euler(
        EulerRot::ZYX,
        0.0,
        pitch_deg.to_radians(),
        roll_deg.to_radians(),
    );
    SystemCommand::FlightControl(Command {
        mode: ControlMode::Attitude,
        setpoint: Setpoint {
            attitude: Some(Quaternion::new(
                q.w as f32, q.x as f32, q.y as f32, q.z as f32,
            )),
            collective_thrust: NormalizedThrust(throttle as f32),
            ..Setpoint::default()
        },
        config_mode_request: None,
        sensor_overrides: None,
        sequence,
        source: CommandSource::Autopilot,
    })
}
