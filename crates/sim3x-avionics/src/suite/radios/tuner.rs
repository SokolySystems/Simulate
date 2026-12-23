//! The bands, and a radio with an active and a standby frequency.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::refusal::Refusal;

/// Channel spacing of the communication radios, kilohertz.
const COM_STEP_KHZ: u32 = 25;
/// Channel spacing of the navigation receivers, kilohertz.
const NAV_STEP_KHZ: u32 = 50;

/// The band a radio tunes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Band {
    /// Voice communication, 118.000 to 136.990 MHz.
    Com,
    /// Navigation, 108.00 to 117.95 MHz.
    Nav,
}

impl Band {
    const fn limits_khz(self) -> [u32; 2] {
        match self {
            Self::Com => [118_000, 136_990],
            Self::Nav => [108_000, 117_950],
        }
    }

    const fn step_khz(self) -> u32 {
        match self {
            Self::Com => COM_STEP_KHZ,
            Self::Nav => NAV_STEP_KHZ,
        }
    }

    /// The band `khz` lies in, when it is a channel of one.
    #[must_use]
    pub fn of(khz: u32) -> Option<Self> {
        [Self::Com, Self::Nav]
            .into_iter()
            .find(|band| band.tunes(khz))
    }

    /// Whether a radio of this band can tune `khz`.
    #[must_use]
    pub fn tunes(self, khz: u32) -> bool {
        let [low, high] = self.limits_khz();
        let on_step = match self {
            // 8.33 kHz channels are named on a 5 kHz grid that skips the 25 kHz gaps.
            Self::Com => khz.is_multiple_of(5) && !matches!(khz % 100, 20 | 45 | 70 | 95),
            Self::Nav => khz.is_multiple_of(NAV_STEP_KHZ),
        };
        (low..=high).contains(&khz) && on_step
    }

    /// `khz` with the whole megahertz turned by `clicks`, wrapping at the band's ends.
    #[must_use]
    pub fn turned_mhz(self, khz: u32, clicks: i32) -> u32 {
        let [low, high] = self.limits_khz();
        let (first, last) = (i64::from(low / 1_000), i64::from(high / 1_000));
        let span = last - first + 1;
        let mhz = first + (i64::from(khz / 1_000) - first + i64::from(clicks)).rem_euclid(span);
        u32::try_from(mhz).unwrap_or(low / 1_000) * 1_000 + khz % 1_000
    }

    /// `khz` with its channel turned by `clicks`, wrapping within its megahertz. The knob
    /// goes by the wide channels: from a narrow one between them, the first click goes to
    /// its neighbour.
    #[must_use]
    pub fn turned_channel(self, khz: u32, clicks: i32) -> u32 {
        let step = i64::from(self.step_khz());
        let within = i64::from(khz % 1_000);
        let start = if clicks < 0 {
            within + (step - within % step) % step
        } else {
            within - within % step
        };
        let turned = (start + i64::from(clicks) * step).rem_euclid(1_000);
        khz / 1_000 * 1_000 + u32::try_from(turned).unwrap_or(0)
    }
}

/// A frequency as it is written: `118.100` for a voice channel, `110.30` for a navaid.
#[must_use]
pub fn written(khz: u32, band: Band) -> String {
    match band {
        Band::Com => format!("{}.{:03}", khz / 1_000, khz % 1_000),
        Band::Nav => format!("{}.{:02}", khz / 1_000, khz % 1_000 / 10),
    }
}

/// A radio with an active and a standby frequency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tuner {
    /// The band.
    pub band: Band,
    /// The frequency in use, kilohertz.
    pub active_khz: u32,
    /// The frequency waiting, kilohertz.
    pub standby_khz: u32,
    /// Frequencies used lately, latest first.
    pub recent_khz: Vec<u32>,
    /// Volume, zero to one.
    pub volume: f32,
    /// The automatic squelch is off, so the receiver is always heard.
    pub squelch_open: bool,
    /// The standby frequency is listened to as well.
    pub monitoring: bool,
}

/// Frequencies the recent list holds.
const RECENT: usize = 10;

impl Tuner {
    /// A radio of `band` on `active_khz` with `standby_khz` waiting.
    #[must_use]
    pub const fn new(band: Band, active_khz: u32, standby_khz: u32) -> Self {
        Self {
            band,
            active_khz,
            standby_khz,
            recent_khz: Vec::new(),
            volume: 0.7,
            squelch_open: false,
            monitoring: false,
        }
    }

    /// Exchanges the active and the standby frequency.
    pub fn swap(&mut self) {
        core::mem::swap(&mut self.active_khz, &mut self.standby_khz);
        self.remember(self.active_khz);
    }

    /// Puts `khz` in standby.
    ///
    /// # Errors
    ///
    /// Returns [`Refusal::FrequencyOutOfRange`] for a frequency the radio cannot tune.
    pub fn set_standby(&mut self, khz: u32) -> Result<(), Refusal> {
        if !self.band.tunes(khz) {
            return Err(Refusal::FrequencyOutOfRange);
        }
        self.standby_khz = khz;
        Ok(())
    }

    fn remember(&mut self, khz: u32) {
        self.recent_khz.retain(|kept| *kept != khz);
        self.recent_khz.insert(0, khz);
        self.recent_khz.truncate(RECENT);
    }
}

/// A frequency the crew keeps under a name of their own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserFrequency {
    /// The band it is kept for.
    pub band: Band,
    /// Its name, empty until one is given.
    pub name: String,
    /// The frequency, kilohertz, once one is given.
    pub khz: Option<u32>,
}

/// Frequencies the memory holds.
pub const USER_FREQUENCIES: usize = 20;
/// Letters a name of one has at most.
pub const USER_NAME: usize = 12;

/// Changes the crew's own frequencies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UserFrequencyCommand {
    /// Adds one, still without a name and a frequency.
    Add(Band),
    /// Names one.
    Name(usize, String),
    /// Gives one its frequency, kilohertz.
    Tune(usize, u32),
    /// Forgets one.
    Delete(usize),
}

impl UserFrequencyCommand {
    /// Does it to `kept`.
    pub(super) fn apply(self, kept: &mut Vec<UserFrequency>) -> Result<(), Refusal> {
        match self {
            Self::Add(_) if kept.len() >= USER_FREQUENCIES => return Err(Refusal::FrequenciesFull),
            Self::Add(band) => kept.push(UserFrequency {
                band,
                name: String::new(),
                khz: None,
            }),
            Self::Name(index, name) => {
                let one = kept.get_mut(index).ok_or(Refusal::NoSuchItem)?;
                one.name = name.trim().chars().take(USER_NAME).collect();
            }
            Self::Tune(index, khz) => {
                let one = kept.get_mut(index).ok_or(Refusal::NoSuchItem)?;
                if !one.band.tunes(khz) {
                    return Err(Refusal::FrequencyOutOfRange);
                }
                one.khz = Some(khz);
            }
            Self::Delete(index) if index < kept.len() => {
                kept.remove(index);
            }
            Self::Delete(_) => return Err(Refusal::NoSuchItem),
        }
        Ok(())
    }
}
