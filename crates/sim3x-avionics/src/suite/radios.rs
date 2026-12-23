//! The communication and navigation radios, the audio panel and the transponder.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::refusal::Refusal;

/// Channel spacing of the communication radios, kilohertz.
const COM_STEP_KHZ: u32 = 25;
/// Channel spacing of the navigation receivers, kilohertz.
const NAV_STEP_KHZ: u32 = 50;
/// Emergency frequency, kilohertz.
pub const GUARD_KHZ: u32 = 121_500;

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

    /// `khz` with its channel turned by `clicks`, wrapping within its megahertz.
    #[must_use]
    pub fn turned_channel(self, khz: u32, clicks: i32) -> u32 {
        let step = i64::from(self.step_khz());
        let channel = i64::from(khz % 1_000) / step + i64::from(clicks);
        let within = (channel * step).rem_euclid(1_000);
        khz / 1_000 * 1_000 + u32::try_from(within).unwrap_or(0)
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
    /// The automatic squelch is open.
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

/// The transponder's mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TransponderMode {
    /// Powered and silent.
    Standby,
    /// Replies without altitude.
    On,
    /// Replies with pressure altitude, and to surface radar on the ground.
    #[default]
    Altitude,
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
    /// Flight identification.
    pub flight_id: String,
    /// Position reports are broadcast.
    pub broadcasts: bool,
}

/// Code for flight under visual rules in the United States.
pub const VFR_CODE: u16 = 0o1200;
/// How long the identification pulse lasts, seconds.
const IDENT_S: f64 = 18.0;

impl Transponder {
    fn new(flight_id: &str) -> Self {
        Self {
            code: VFR_CODE,
            before_vfr: VFR_CODE,
            mode: TransponderMode::Altitude,
            ident_s: 0.0,
            flight_id: flight_id.to_owned(),
            broadcasts: true,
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
    pub fn ident(&mut self) {
        if self.mode != TransponderMode::Standby {
            self.ident_s = IDENT_S;
        }
    }
}

/// The audio panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioPanel {
    /// The radio the microphone keys, 0 or 1.
    pub mic: u8,
    /// Each communication radio is heard.
    pub com_heard: [bool; 2],
    /// Each navigation receiver's audio is heard.
    pub nav_heard: [bool; 2],
    /// The cabin speaker is on.
    pub speaker: bool,
    /// The marker beacon is heard.
    pub marker_heard: bool,
    /// The marker beacon receiver is on high sensitivity.
    pub marker_high: bool,
    /// The passengers share the pilots' intercom.
    pub passengers_joined: bool,
    /// The copilot shares the pilot's intercom.
    pub copilot_joined: bool,
    /// Music is muted.
    pub music_muted: bool,
    /// Intercom volume of the pilot, copilot and passengers, zero to one.
    pub intercom_volume: [f32; 3],
    /// Intercom squelch opens by itself.
    pub auto_squelch: bool,
}

impl Default for AudioPanel {
    fn default() -> Self {
        Self {
            mic: 0,
            com_heard: [true, false],
            nav_heard: [false; 2],
            speaker: false,
            marker_heard: false,
            marker_high: false,
            passengers_joined: true,
            copilot_joined: true,
            music_muted: false,
            intercom_volume: [0.6; 3],
            auto_squelch: true,
        }
    }
}

/// Every radio in the aircraft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Radios {
    /// The communication radios.
    pub com: [Tuner; 2],
    /// The navigation receivers.
    pub nav: [Tuner; 2],
    /// The audio panel.
    pub audio: AudioPanel,
    /// The transponder.
    pub transponder: Transponder,
}

impl Radios {
    /// The radios as they come up in the aircraft `registration`.
    #[must_use]
    pub fn new(registration: &str) -> Self {
        Self {
            com: [
                Tuner::new(Band::Com, 122_800, GUARD_KHZ),
                Tuner::new(Band::Com, GUARD_KHZ, 122_750),
            ],
            nav: [
                Tuner::new(Band::Nav, 110_300, 113_000),
                Tuner::new(Band::Nav, 113_000, 110_300),
            ],
            audio: AudioPanel::default(),
            transponder: Transponder::new(registration),
        }
    }

    pub(super) fn step(&mut self, dt_s: f64) {
        let xpdr = &mut self.transponder;
        xpdr.ident_s = (xpdr.ident_s - dt_s).max(0.0);
    }
}
