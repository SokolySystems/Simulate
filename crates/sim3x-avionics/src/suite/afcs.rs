//! The flight director, its modes and the autopilot that follows it.
//!
//! The director works out the pitch and the bank that fly the selected modes. The
//! autopilot couples the servos to them; without it the pilot flies the command bars.
//! The aircraft's own control law moves the surfaces.

mod capture;
mod keys;
mod laws;
mod modes;
mod protection;
mod reversion;
mod status;
#[cfg(test)]
mod tests;

pub use keys::AfcsKey;
pub use modes::{Lateral, Vertical};
pub use protection::{EnvelopeProtection, EnvelopePush, Push};
pub use status::{AutopilotStatus, YawDamperStatus};

use serde::{Deserialize, Serialize};

use crate::aircraft::AutopilotLimits;
use crate::sensed::Sensed;

use super::fms::Fms;
use super::nav::Nav;
use super::selections::Selections;
use super::vnav::Vnav;
use laws::{AirState, Laws, State};
use modes::Rejoin;

/// Seconds a mode change is flashed.
const FLASH_S: f64 = 10.0;
/// Seconds the disconnect of the autopilot is flashed.
const DISCONNECT_S: f64 = 5.0;
/// Seconds the servos test themselves after power is applied.
const PREFLIGHT_TEST_S: f64 = 8.0;

/// The attitude the director asks for.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Commands {
    /// Bank, degrees, right positive.
    pub roll_deg: f64,
    /// Pitch, degrees, up positive.
    pub pitch_deg: f64,
}

/// What each vertical mode holds, and the bank roll hold keeps.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct References {
    /// Bank of roll hold, degrees.
    pub roll_deg: f64,
    /// Pitch of pitch hold, degrees.
    pub pitch_deg: f64,
    /// Altitude of altitude hold, feet.
    pub altitude_ft: f64,
    /// Altitude held when the mode began, feet, which the wheel moves about.
    pub altitude_begun_ft: f64,
    /// Vertical speed, feet per minute.
    pub vs_fpm: f64,
    /// Airspeed, knots.
    pub ias_kt: f64,
}

/// How the autopilot was disconnected.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Disconnect {
    /// The pilot disconnected it this many seconds ago.
    Manual(f64),
    /// It disconnected itself; it alerts until acknowledged.
    Automatic,
}

/// Annunciations that flash for a while.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Flashing {
    /// Seconds the active lateral mode still flashes.
    pub lateral_s: f64,
    /// Seconds the active vertical mode still flashes.
    pub vertical_s: f64,
    /// Seconds the reference is still shown after it, or its mode, was changed.
    pub reference_s: f64,
    /// A lateral mode lost its data, and how long that still flashes.
    pub lost_lateral: Option<(Lateral, f64)>,
    /// A vertical mode lost its data, and how long that still flashes.
    pub lost_vertical: Option<(Vertical, f64)>,
}

/// A speed the director will not fly past.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpeedLimit {
    /// Too slow: the nose is lowered.
    Minimum,
    /// Too fast: the nose is raised.
    Maximum,
}

/// The automatic flight control system.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Afcs {
    /// The flight director is on.
    pub director: bool,
    /// The autopilot is engaged.
    pub engaged: bool,
    /// The yaw damper is engaged.
    pub yaw_damper: bool,
    /// The servos are testing themselves.
    pub testing: bool,
    /// The active lateral mode.
    pub lateral: Lateral,
    /// The active vertical mode.
    pub vertical: Vertical,
    /// The lateral mode waiting to capture.
    pub lateral_armed: Option<Lateral>,
    /// The path waiting to be captured: a glide slope, a glidepath or a descent.
    pub path_armed: Option<Vertical>,
    /// The altitude waiting to be captured.
    pub altitude_armed: Option<Vertical>,
    /// What the modes hold.
    pub reference: References,
    /// What the director asks for, while it can.
    pub commands: Option<Commands>,
    /// The last disconnection, while it is alerted.
    pub disconnect: Option<Disconnect>,
    /// The last disconnection of the yaw damper, while it is alerted.
    pub yaw_disconnect: Option<Disconnect>,
    /// There is an attitude to work with.
    pub attitude_valid: bool,
    /// The servos are able to engage.
    pub servos_ready: bool,
    /// Annunciations that flash.
    pub flashing: Flashing,
    /// The speed limit being held instead of the vertical mode.
    pub limit: Option<SpeedLimit>,
    /// Envelope protection.
    pub protection: EnvelopeProtection,
    laws: Laws,
    /// Where the armed descent is captured.
    rejoin: Rejoin,
    /// The change of the source to the localizer has been answered: the crew may have given
    /// the localizer up since.
    source_switched: bool,
    /// The selected altitude, while the aircraft is still at it since the mode began.
    began_at_ft: Option<f64>,
}

/// Everything the director reads.
pub(super) struct Situation<'a> {
    pub(super) sensed: &'a Sensed,
    pub(super) altitude_ft: Option<f64>,
    pub(super) tas_kt: Option<f64>,
    pub(super) track_deg: Option<f64>,
    pub(super) accel_kt_s: f64,
    pub(super) above_ground_ft: Option<f64>,
    pub(super) variation_deg: f64,
    pub(super) selected_ft: f64,
    pub(super) nav: &'a Nav,
    pub(super) fms: &'a Fms,
    pub(super) vnav: &'a Vnav,
    pub(super) limits: &'a AutopilotLimits,
}

impl Situation<'_> {
    /// What the laws read, while there is an attitude.
    fn state(&self) -> Option<State> {
        let attitude = self.sensed.attitude?;
        Some(State {
            pitch_deg: attitude.pitch_deg,
            roll_deg: attitude.roll_deg,
            heading_deg: attitude.heading_deg,
            track_deg: self.track_deg,
            ground_speed_kt: self.sensed.gps.map(|fix| fix.ground_speed_kt),
            selected_ft: self.selected_ft,
            air: self.air(),
        })
    }

    fn air(&self) -> Option<AirState> {
        let air = self.sensed.air?;
        Some(AirState {
            ias_kt: air.ias_kt,
            tas_kt: self.tas_kt?,
            accel_kt_s: self.accel_kt_s,
            vs_fpm: air.vs_fpm,
            altitude_ft: self.altitude_ft?,
        })
    }
}

impl Afcs {
    pub(super) fn step(
        &mut self,
        situation: &Situation<'_>,
        selections: &mut Selections,
        dt_s: f64,
    ) {
        self.count_down(dt_s);
        let servos = situation.sensed.servos;
        self.testing = servos.available && situation.sensed.uptime_s < PREFLIGHT_TEST_S;
        self.servos_ready = servos.available;
        self.attitude_valid = situation.sensed.attitude.is_some();
        if self.yaw_damper && !servos.available {
            self.yaw_damper = false;
            self.yaw_disconnect = Some(Disconnect::Automatic);
        }
        let Some(state) = situation.state() else {
            self.lose_attitude();
            return;
        };
        if self.engaged && !(servos.available && state.air.is_some()) {
            self.drop_out();
        }
        if servos.disconnect_held {
            self.disconnect_by_hand();
        } else if servos.trim_switch {
            self.disengage();
        }
        self.protect(situation, &state, dt_s);
        if !self.director {
            self.commands = None;
            self.limit = None;
            self.laws.rest(&state);
            return;
        }
        let bug_from = if self.lateral == Lateral::Track {
            state.track_deg
        } else {
            state.heading_deg
        };
        if let Some(now) = bug_from {
            selections.follow_heading(now);
        }
        self.check_modes(situation, &state);
        self.capture_lateral(situation, &state);
        self.capture_path(situation, &state);
        self.capture_altitude(situation, &state);
        self.commands = Some(self.fly(situation, &state, selections, dt_s));
    }

    fn count_down(&mut self, dt_s: f64) {
        let flashing = &mut self.flashing;
        flashing.lateral_s = (flashing.lateral_s - dt_s).max(0.0);
        flashing.vertical_s = (flashing.vertical_s - dt_s).max(0.0);
        flashing.reference_s = (flashing.reference_s - dt_s).max(0.0);
        let older = |left: f64| (left > dt_s).then_some(left - dt_s);
        flashing.lost_lateral = flashing
            .lost_lateral
            .and_then(|(mode, left)| Some((mode, older(left)?)));
        flashing.lost_vertical = flashing
            .lost_vertical
            .and_then(|(mode, left)| Some((mode, older(left)?)));
        for alert in [&mut self.disconnect, &mut self.yaw_disconnect] {
            if let Some(Disconnect::Manual(since)) = *alert {
                let since = since + dt_s;
                *alert = (since < DISCONNECT_S).then_some(Disconnect::Manual(since));
            }
        }
    }

    /// Without attitude the director has nothing to command.
    fn lose_attitude(&mut self) {
        if self.engaged {
            self.drop_out();
        }
        self.turn_off();
        if self.yaw_damper {
            self.yaw_damper = false;
            self.yaw_disconnect = Some(Disconnect::Automatic);
        }
        self.commands = None;
        self.limit = None;
        self.protection.release();
    }

    /// Turns the director off. It keeps no mode, so the next key begins afresh.
    pub(super) fn turn_off(&mut self) {
        self.director = false;
        self.lateral = Lateral::default();
        self.vertical = Vertical::default();
        self.flashing = Flashing::default();
        self.clear_modes();
    }

    fn drop_out(&mut self) {
        self.engaged = false;
        self.disconnect = Some(Disconnect::Automatic);
    }

    /// The disconnect button on the yoke, which lets go of the yaw damper too.
    pub(super) fn disconnect_by_hand(&mut self) {
        if self.yaw_damper {
            self.yaw_damper = false;
            self.yaw_disconnect = Some(Disconnect::Manual(0.0));
        }
        self.disengage();
    }

    fn disengage(&mut self) {
        if self.engaged {
            self.engaged = false;
            self.disconnect = Some(Disconnect::Manual(0.0));
        }
    }

    /// Silences the alert of a disconnection.
    pub(super) fn acknowledge(&mut self) {
        self.disconnect = None;
        self.yaw_disconnect = None;
    }

    /// What the servos are to do: follow the director, or push back at the envelope.
    #[must_use]
    pub fn servo_commands(&self) -> ServoCommands {
        ServoCommands {
            follow: self.engaged.then_some(self.commands).flatten(),
            push: self.protection.push(),
        }
    }
}

/// What the servos are to do.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct ServoCommands {
    /// Attitude to fly, while the autopilot is engaged.
    pub follow: Option<Commands>,
    /// Force to apply against the pilot at the edge of the envelope.
    pub push: EnvelopePush,
}
