//! The audio panel: who talks on which radio and what is listened to.

use serde::{Deserialize, Serialize};

use crate::command::{AudioSwitch, TunerId};
use crate::refusal::Refusal;

/// Who is kept off the common intercom.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Isolation {
    /// Everybody talks with everybody.
    #[default]
    None,
    /// The pilot is alone with the radios.
    Pilot,
    /// The pilots are alone with the radios.
    Crew,
}

/// The audio panel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioPanel {
    /// The radio the microphones key, 0 or 1.
    pub mic: u8,
    /// The first radio is the pilot's and the second the copilot's, whatever else is
    /// selected.
    pub split: bool,
    /// Each communication radio is heard.
    pub com_heard: [bool; 2],
    /// The identification of each navigation receiver is heard.
    pub nav_heard: [bool; 2],
    /// The cabin speaker is on.
    pub speaker: bool,
    /// The marker beacon is heard.
    pub marker_heard: bool,
    /// The marker beacon receiver is on high sensitivity.
    pub marker_high: bool,
    /// The radio that is only listened to falls silent while the other is received.
    pub monitor_mute: bool,
    /// Who is kept off the common intercom.
    pub isolation: Isolation,
    /// Volume of the intercom for the pilot, the copilot and the passengers, zero to one.
    pub intercom_volume: [f32; 3],
    /// The passengers fall silent for the crew while the radio in use is received.
    pub radio_mutes_intercom: bool,
    /// Each radio is heard from a direction of its own.
    pub radio_3d: bool,
    /// Each voice of the intercom is heard from its seat.
    pub intercom_3d: bool,
}

impl Default for AudioPanel {
    fn default() -> Self {
        Self {
            mic: 0,
            split: false,
            com_heard: [true, false],
            nav_heard: [false; 2],
            speaker: false,
            marker_heard: false,
            marker_high: false,
            monitor_mute: false,
            isolation: Isolation::None,
            intercom_volume: [0.6; 3],
            radio_mutes_intercom: false,
            radio_3d: false,
            intercom_3d: false,
        }
    }
}

impl AudioPanel {
    /// The communication radios that are heard: in a split both, each by one pilot.
    #[must_use]
    pub const fn com_selected(&self) -> [bool; 2] {
        if self.split {
            [true; 2]
        } else {
            self.com_heard
        }
    }

    /// Whether communication radio `n` is one a microphone keys.
    #[must_use]
    pub const fn keys(&self, n: u8) -> bool {
        self.split || self.mic == n
    }

    /// Talks on radio `n`. It is always heard; the one before it only when both were.
    pub(super) fn talk_on(&mut self, n: u8) -> Result<(), Refusal> {
        let [first, second] = self.com_heard;
        self.com_heard = match n {
            0 => [true, first && second],
            1 => [first && second, true],
            _ => return Err(Refusal::NoSuchRadio),
        };
        self.mic = n;
        self.split = false;
        Ok(())
    }

    /// Listens to a radio, or no longer. The radio that is talked on is always heard.
    pub(super) fn hear(&mut self, id: TunerId, on: bool) -> Result<(), Refusal> {
        let place = match id {
            TunerId::Com(n) => {
                let heard = self.com_heard.get_mut(usize::from(n));
                let heard = heard.ok_or(Refusal::NoSuchRadio)?;
                if self.split || (n == self.mic && !on) {
                    return Err(Refusal::KeyInhibited);
                }
                heard
            }
            TunerId::Nav(n) => {
                let heard = self.nav_heard.get_mut(usize::from(n));
                heard.ok_or(Refusal::NoSuchRadio)?
            }
        };
        *place = on;
        Ok(())
    }

    /// Turns a switch over.
    pub(super) const fn turn(&mut self, switch: AudioSwitch) {
        let on = match switch {
            AudioSwitch::Split => &mut self.split,
            AudioSwitch::Speaker => &mut self.speaker,
            AudioSwitch::Marker => &mut self.marker_heard,
            AudioSwitch::MarkerHigh => &mut self.marker_high,
            AudioSwitch::MonitorMute => &mut self.monitor_mute,
            AudioSwitch::RadioMutesIntercom => &mut self.radio_mutes_intercom,
            AudioSwitch::Radio3d => &mut self.radio_3d,
            AudioSwitch::Intercom3d => &mut self.intercom_3d,
        };
        *on = !*on;
    }
}
