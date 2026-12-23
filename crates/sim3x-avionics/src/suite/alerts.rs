//! Crew alerts, messages, sounds, the altitude alerter and the minimums.

use alloc::borrow::ToOwned;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

/// Sounds kept for a display that missed them.
const SOUNDS_KEPT: usize = 16;
/// Messages kept.
const MESSAGES_KEPT: usize = 60;
/// Seconds the selected altitude flashes.
const FLASH_S: f64 = 5.0;
/// The first alert comes this far from the selected altitude, feet.
const FAR_FT: f64 = 1_000.0;
/// The second alert, and the band flown in, feet.
const NEAR_FT: f64 = 200.0;

/// How urgent a crew alert is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum AlertLevel {
    /// For information.
    Advisory,
    /// Needs awareness.
    Caution,
    /// Needs immediate action.
    Warning,
}

/// A crew alert that holds while its cause does.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrewAlert {
    /// Its text.
    pub text: String,
    /// How urgent it is.
    pub level: AlertLevel,
    /// The pilot has acknowledged it.
    pub acknowledged: bool,
}

/// A message of the system.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message {
    /// Its text.
    pub text: String,
    /// When it came, seconds since power was applied.
    pub at_s: f64,
    /// The pilot has seen it.
    pub seen: bool,
}

/// A sound for the headset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Sound {
    /// "Minimums, minimums."
    Minimums,
    /// The altitude alerter's tone.
    Altitude,
    /// The autopilot's disconnect tone.
    Disconnect,
    /// "Engaging autopilot."
    EngagingAutopilot,
    /// "Five hundred."
    FiveHundred,
    /// "Vertical track."
    VerticalTrack,
    /// "Traffic, traffic."
    Traffic,
    /// "Traffic not available."
    TrafficLost,
    /// "Caution, terrain."
    CautionTerrain,
    /// "Terrain ahead, pull up."
    TerrainPullUp,
    /// "Caution, obstacle."
    CautionObstacle,
    /// "Obstacle ahead, pull up."
    ObstaclePullUp,
    /// "Caution, sink rate."
    CautionSinkRate,
    /// "Sink rate, pull up."
    SinkRatePullUp,
    /// "Airspeed."
    Airspeed,
    /// A message's chime.
    Chime,
    /// A warning's tone.
    Warning,
    /// "Caution, terrain ahead."
    CautionTerrainAhead,
    /// "Terrain, terrain, pull up, pull up."
    TerrainTwicePullUp,
    /// "Caution, obstacle ahead."
    CautionObstacleAhead,
    /// "Obstacle, obstacle, pull up, pull up."
    ObstacleTwicePullUp,
    /// "Pull up."
    PullUp,
    /// The tone of the yaw damper letting go.
    YawDamper,
}

/// The altitude alerter.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AltitudeAlerter {
    selected_ft: Option<f64>,
    stage: Stage,
    /// Seconds the selected altitude still flashes.
    pub flash_s: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
enum Stage {
    #[default]
    Away,
    Approaching,
    Near,
    Reached,
    Deviated,
}

impl AltitudeAlerter {
    /// The aircraft has left the altitude it had reached.
    #[must_use]
    pub fn deviated(&self) -> bool {
        self.stage == Stage::Deviated
    }

    /// Follows the altitude; true when the tone is due.
    fn step(&mut self, altitude_ft: Option<f64>, selected_ft: f64, dt_s: f64) -> bool {
        self.flash_s = (self.flash_s - dt_s).max(0.0);
        let Some(altitude) = altitude_ft else {
            return false;
        };
        let away = (altitude - selected_ft).abs();
        if self.selected_ft != Some(selected_ft) {
            // An altitude just selected is not announced where the aircraft already is.
            self.selected_ft = Some(selected_ft);
            self.stage = match away {
                a if a > FAR_FT => Stage::Away,
                a if a > NEAR_FT => Stage::Approaching,
                a if a > 50.0 => Stage::Near,
                _ => Stage::Reached,
            };
            return false;
        }
        let next = match self.stage {
            Stage::Away if away <= FAR_FT => Stage::Approaching,
            Stage::Approaching if away <= NEAR_FT => Stage::Near,
            Stage::Near if away <= 50.0 => {
                self.stage = Stage::Reached;
                return false;
            }
            Stage::Reached if away > NEAR_FT => Stage::Deviated,
            Stage::Deviated if away <= NEAR_FT => {
                self.stage = Stage::Reached;
                return false;
            }
            _ => return false,
        };
        self.stage = next;
        self.flash_s = FLASH_S;
        true
    }
}

/// Alerts, messages and sounds.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Alerts {
    /// The crew alerts now, the most urgent first.
    pub crew: Vec<CrewAlert>,
    /// Messages, latest first.
    pub messages: Vec<Message>,
    /// The last sounds with their serial numbers, oldest first.
    pub sounds: VecDeque<(u32, Sound)>,
    /// The altitude alerter.
    pub altitude: AltitudeAlerter,
    /// The minimums have been reached.
    pub at_minimums: bool,
    next_serial: u32,
}

impl Alerts {
    /// Plays `sound` once.
    pub fn play(&mut self, sound: Sound) {
        self.next_serial = self.next_serial.wrapping_add(1);
        self.sounds.push_back((self.next_serial, sound));
        if self.sounds.len() > SOUNDS_KEPT {
            self.sounds.pop_front();
        }
    }

    /// Serial number of the last sound.
    #[must_use]
    pub const fn last_serial(&self) -> u32 {
        self.next_serial
    }

    /// The sounds after serial number `heard`, in order.
    pub fn sounds_after(&self, heard: u32) -> impl Iterator<Item = (u32, Sound)> + '_ {
        self.sounds
            .iter()
            .copied()
            .filter(move |(serial, _)| serial.wrapping_sub(heard).cast_signed() > 0)
    }

    /// Gives the message `text`, unless it is the one given last.
    pub fn tell(&mut self, text: impl Into<String>, at_s: f64) {
        let text = text.into();
        let repeated = self
            .messages
            .first()
            .is_some_and(|last| last.text == text && at_s - last.at_s < 30.0);
        if repeated {
            return;
        }
        self.messages.insert(
            0,
            Message {
                text,
                at_s,
                seen: false,
            },
        );
        self.messages.truncate(MESSAGES_KEPT);
        self.play(Sound::Chime);
    }

    /// The pilot has looked at the messages.
    pub fn see_messages(&mut self) {
        for message in &mut self.messages {
            message.seen = true;
        }
    }

    /// The pilot acknowledges every crew alert.
    pub fn acknowledge(&mut self) {
        for alert in &mut self.crew {
            alert.acknowledged = true;
        }
    }

    /// Holds the crew alerts whose causes are in `causes`.
    pub(super) fn hold(&mut self, causes: &[(&str, AlertLevel)]) {
        self.crew
            .retain(|alert| causes.iter().any(|(text, _)| *text == alert.text));
        let mut warned = false;
        for (text, level) in causes {
            if self.crew.iter().any(|alert| alert.text == *text) {
                continue;
            }
            warned |= *level == AlertLevel::Warning;
            self.crew.push(CrewAlert {
                text: (*text).to_owned(),
                level: *level,
                acknowledged: false,
            });
        }
        self.crew
            .sort_by_key(|alert| core::cmp::Reverse(alert.level));
        if warned {
            self.play(Sound::Warning);
        }
    }

    pub(super) fn watch_altitude(
        &mut self,
        altitude_ft: Option<f64>,
        selected_ft: f64,
        sounds: bool,
        dt_s: f64,
    ) {
        if self.altitude.step(altitude_ft, selected_ft, dt_s) && sounds {
            self.play(Sound::Altitude);
        }
    }

    pub(super) fn watch_minimums(
        &mut self,
        altitude_ft: Option<f64>,
        minimums_ft: Option<f64>,
        descending: bool,
        sounds: bool,
    ) {
        let (Some(altitude), Some(minimums)) = (altitude_ft, minimums_ft) else {
            self.at_minimums = false;
            return;
        };
        if altitude > minimums + 100.0 {
            self.at_minimums = false;
        } else if altitude <= minimums && !self.at_minimums && descending {
            self.at_minimums = true;
            if sounds {
                self.play(Sound::Minimums);
            }
        }
    }
}
