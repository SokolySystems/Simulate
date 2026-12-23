//! Crew alerts, messages, sounds, the altitude alerter and the minimums.

use alloc::borrow::ToOwned;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use super::messages::Cause;

/// Sounds kept for a display that missed them.
const SOUNDS_KEPT: usize = 16;
/// Messages kept.
const MESSAGES_KEPT: usize = 60;
/// A message about something that is over goes this long after the pilot has read it,
/// seconds.
const READ_S: f64 = 60.0;
/// Seconds the selected altitude flashes.
const FLASH_S: f64 = 5.0;
/// The first alert comes this far from the selected altitude, feet.
const FAR_FT: f64 = 1_000.0;
/// The second alert, and the band flown in, feet.
const NEAR_FT: f64 = 200.0;
/// The minimums are near from this far above them on the way down, feet.
const MINIMUMS_NEAR_FT: f64 = 100.0;
/// They are left again this far above them on the way up, feet.
const MINIMUMS_LEFT_FT: f64 = 50.0;
/// They are called anew after the aircraft has been this far above them, feet.
const MINIMUMS_AWAY_FT: f64 = 150.0;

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
    /// What it is about, while a cause that lasts holds it.
    about: Option<String>,
    urgency: u8,
    /// Seconds since the pilot has read it.
    read_s: f64,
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
    /// Where the aircraft is about the minimums.
    pub minimums: MinimumsStage,
    /// The minimums were called, and are not again until the aircraft has climbed away.
    minimums_called: bool,
    next_serial: u32,
}

/// Where the aircraft is about the minimums, which sets the colour of their bug.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MinimumsStage {
    /// Well above them, or on the way up.
    #[default]
    Away,
    /// Close above them.
    Near,
    /// At or below them.
    Reached,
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
        self.put(Message {
            text,
            at_s,
            seen: false,
            about: None,
            urgency: 0,
            read_s: 0.0,
        });
    }

    fn put(&mut self, message: Message) {
        self.messages.insert(0, message);
        self.messages.truncate(MESSAGES_KEPT);
        self.play(Sound::Chime);
    }

    /// Holds the messages whose causes are in `causes`, and takes away those whose cause has
    /// ended or that were read `dt_s` too long ago.
    pub(super) fn hold_messages(&mut self, causes: &[Cause], at_s: f64, dt_s: f64) {
        self.messages.retain_mut(|message| {
            let Some(about) = &message.about else {
                message.read_s += if message.seen { dt_s } else { 0.0 };
                return message.read_s < READ_S;
            };
            let cause = causes.iter().find(|cause| cause.about == *about);
            // One that has become more urgent comes again, as a new message.
            let Some(cause) = cause.filter(|cause| cause.urgency <= message.urgency) else {
                return false;
            };
            message.text.clone_from(&cause.text);
            message.urgency = cause.urgency;
            true
        });
        for cause in causes {
            let mut held = self.messages.iter().filter_map(|m| m.about.as_ref());
            if held.any(|about| *about == cause.about) {
                continue;
            }
            self.put(Message {
                text: cause.text.clone(),
                at_s,
                seen: false,
                about: Some(cause.about.clone()),
                urgency: cause.urgency,
                read_s: 0.0,
            });
        }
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
        // An alert that has become more urgent comes again, to be acknowledged again.
        self.crew.retain_mut(|alert| {
            let cause = causes.iter().find(|(text, _)| *text == alert.text);
            let Some((_, level)) = cause.filter(|(_, level)| *level <= alert.level) else {
                return false;
            };
            alert.level = *level;
            true
        });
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
            self.minimums = MinimumsStage::Away;
            self.minimums_called = false;
            return;
        };
        let above = altitude - minimums;
        let stage = match self.minimums {
            _ if above >= MINIMUMS_AWAY_FT => MinimumsStage::Away,
            MinimumsStage::Away if !descending || above > MINIMUMS_NEAR_FT => MinimumsStage::Away,
            MinimumsStage::Reached if above < MINIMUMS_LEFT_FT => MinimumsStage::Reached,
            _ if above <= 0.0 => MinimumsStage::Reached,
            _ => MinimumsStage::Near,
        };
        self.minimums = stage;
        match stage {
            MinimumsStage::Away => self.minimums_called = false,
            MinimumsStage::Near => {}
            MinimumsStage::Reached => {
                if !self.minimums_called && sounds {
                    self.play(Sound::Minimums);
                }
                self.minimums_called = true;
            }
        }
    }
}
