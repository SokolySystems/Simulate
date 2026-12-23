//! The transponder: what it answers to radar, and what it broadcasts.

use alloc::borrow::ToOwned;
use alloc::string::String;
use serde::{Deserialize, Serialize};

use crate::earth::LatLon;
use crate::refusal::Refusal;
use crate::sensed::Sensed;

/// The mode the crew chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TransponderMode {
    /// Powered and silent, on the ground and in the air.
    Standby,
    /// Replies without altitude.
    On,
    /// Replies with pressure altitude in the air, and to surface radar on the ground.
    #[default]
    Altitude,
}

/// What the transponder does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// It is silent.
    Standby,
    /// It replies without altitude.
    On,
    /// It replies to surface radar.
    Ground,
    /// It replies with altitude.
    Altitude,
}

impl Operation {
    /// Its name on the bar.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Standby => "STBY",
            Self::On => "ON",
            Self::Ground => "GND",
            Self::Altitude => "ALT",
        }
    }
}

/// What the transponder answers to an interrogation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reply {
    /// The code.
    pub code: u16,
    /// Pressure altitude, feet, when it is reported.
    pub altitude_ft: Option<f64>,
    /// The identification pulse goes with it.
    pub ident: bool,
}

/// What the transponder broadcasts to everyone.
#[derive(Debug, Clone, PartialEq)]
pub struct Broadcast {
    /// Flight identification, empty when none is set.
    pub flight_id: String,
    /// Where the aircraft is.
    pub at: LatLon,
    /// Pressure altitude, feet, when it is known.
    pub altitude_ft: Option<f64>,
    /// The aircraft is on the ground.
    pub on_ground: bool,
    /// The identification pulse is being sent.
    pub ident: bool,
}

/// The transponder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transponder {
    /// The code, four octal digits.
    pub code: u16,
    /// The code `VFR` returns to, and the code it replaced.
    pub before_vfr: u16,
    /// The mode.
    pub mode: TransponderMode,
    /// Seconds of the identification pulse left.
    pub ident_s: f64,
    /// Seconds the sign of a reply stays lit.
    reply_s: f64,
    /// Flight identification.
    pub flight_id: String,
    /// The crew lets positions be broadcast.
    pub broadcasts: bool,
}

/// Code for flight under visual rules in the United States.
pub const VFR_CODE: u16 = 0o1200;
/// How long the identification pulse lasts, seconds.
const IDENT_S: f64 = 18.0;
/// How long the sign of a reply stays lit: long enough to be seen.
const REPLY_S: f64 = 0.5;
/// Characters a flight identification has at most on the air.
const FLIGHT_ID: usize = 8;

impl Transponder {
    /// It as power is applied again, in `mode`: what it sent before is over.
    pub(in crate::suite) fn restarted(self, mode: TransponderMode) -> Self {
        Self {
            mode,
            ident_s: 0.0,
            reply_s: 0.0,
            ..self
        }
    }

    pub(super) fn new(flight_id: &str) -> Self {
        Self {
            code: VFR_CODE,
            before_vfr: VFR_CODE,
            mode: TransponderMode::Altitude,
            ident_s: 0.0,
            reply_s: 0.0,
            flight_id: flight_id.to_owned(),
            broadcasts: true,
        }
    }

    pub(super) fn step(&mut self, sensed: &Sensed, dt_s: f64) {
        self.ident_s = (self.ident_s - dt_s).max(0.0);
        self.reply_s = (self.reply_s - dt_s).max(0.0);
        if self.mode == TransponderMode::Standby {
            self.reply_s = 0.0;
        } else if sensed.units.replying {
            self.reply_s = REPLY_S;
        }
    }

    /// Selects `code`.
    ///
    /// # Errors
    ///
    /// Returns [`Refusal::CodeOutOfRange`] for a number that is not four octal digits.
    pub fn set_code(&mut self, code: u16) -> Result<(), Refusal> {
        if code > 0o7777 {
            return Err(Refusal::CodeOutOfRange);
        }
        self.code = code;
        Ok(())
    }

    /// Selects the visual-rules code, or the code it last replaced when already on it.
    pub fn toggle_vfr(&mut self) {
        if self.code == VFR_CODE {
            self.code = self.before_vfr;
        } else {
            self.before_vfr = self.code;
            self.code = VFR_CODE;
        }
    }

    /// Sends the identification pulse.
    pub(super) fn ident(&mut self) -> Result<(), Refusal> {
        if self.mode == TransponderMode::Standby {
            return Err(Refusal::KeyInhibited);
        }
        self.ident_s = IDENT_S;
        Ok(())
    }

    /// Sets the flight identification; an empty one takes it away.
    pub(super) fn set_flight_id(&mut self, id: String) -> Result<(), Refusal> {
        let sendable = |letter: char| letter.is_ascii_uppercase() || letter.is_ascii_digit();
        if id.len() > FLIGHT_ID || !id.chars().all(sendable) {
            return Err(Refusal::ValueOutOfRange);
        }
        self.flight_id = id;
        Ok(())
    }

    /// Whether it has just answered an interrogation.
    #[must_use]
    pub fn replied(&self) -> bool {
        self.reply_s > 0.0
    }

    /// What it does with the aircraft `on_ground` or in the air.
    #[must_use]
    pub const fn operation(&self, on_ground: bool) -> Operation {
        match self.mode {
            TransponderMode::Standby => Operation::Standby,
            TransponderMode::On => Operation::On,
            TransponderMode::Altitude if on_ground => Operation::Ground,
            TransponderMode::Altitude => Operation::Altitude,
        }
    }

    /// What it answers to radar; nothing in standby.
    #[must_use]
    pub fn reply(&self, sensed: &Sensed) -> Option<Reply> {
        let operation = self.operation(sensed.on_ground);
        let altitude = sensed.air.map(|air| air.pressure_alt_ft);
        (operation != Operation::Standby).then(|| Reply {
            code: self.code,
            altitude_ft: altitude.filter(|_| operation != Operation::On),
            ident: self.ident_s > 0.0,
        })
    }

    /// Whether positions can be broadcast: the crew lets them, and the receiver has one.
    #[must_use]
    pub const fn can_broadcast(&self, sensed: &Sensed) -> bool {
        self.broadcasts && sensed.gps.is_some()
    }

    /// What it broadcasts; nothing in standby.
    #[must_use]
    pub fn broadcast(&self, sensed: &Sensed) -> Option<Broadcast> {
        let fix = sensed.gps.filter(|_| self.broadcasts)?;
        let reply = self.reply(sensed)?;
        Some(Broadcast {
            flight_id: self.flight_id.clone(),
            at: fix.at,
            altitude_ft: reply.altitude_ft,
            on_ground: sensed.on_ground,
            ident: reply.ident,
        })
    }
}
