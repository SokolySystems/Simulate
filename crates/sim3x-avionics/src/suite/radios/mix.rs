//! What the audio panel puts into every headset and the speaker.
//!
//! The host plays the sounds. This says for each listener which of them, how loud, from
//! which direction, and which are held back at the moment.

use alloc::vec::Vec;

use super::Radios;
use super::panel::Isolation;
use crate::sensed::Sensed;
use crate::suite::Suite;

/// A place somebody sits at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Seat {
    /// The left front seat.
    Pilot,
    /// The right front seat.
    Copilot,
    /// The seats behind, which share one channel.
    Passengers,
}

/// Something that can be heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AudioSource {
    /// The active frequency of a communication radio.
    Com(u8),
    /// The standby frequency a communication radio listens to as well.
    Monitored(u8),
    /// The noise of a communication radio whose squelch is off and that receives nobody.
    Noise(u8),
    /// The identification of a navigation receiver's station.
    Nav(u8),
    /// The marker beacon.
    Marker,
    /// Somebody on the intercom.
    Voice(Seat),
    /// The alerts and messages of the avionics.
    Alerts,
}

/// What holds a source back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MutedBy {
    /// Somebody is received on the radio's active frequency.
    ActiveFrequency,
    /// Somebody is received on the radio that is talked on.
    RadioInUse,
}

/// A source as one listener hears it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    /// The source.
    pub source: AudioSource,
    /// How loud, zero to one, when nothing holds it back.
    pub volume: f32,
    /// What holds it back.
    pub muted: Option<MutedBy>,
    /// The direction it seems to come from, degrees right of straight ahead; none in the
    /// middle of the head.
    pub from_deg: Option<f32>,
}

impl Heard {
    /// How loud it is now.
    #[must_use]
    pub const fn level(&self) -> f32 {
        if self.muted.is_some() {
            0.0
        } else {
            self.volume
        }
    }
}

/// One headset.
#[derive(Debug, Clone, PartialEq)]
pub struct Headset {
    /// Who wears it.
    pub seat: Seat,
    /// What is in it.
    pub hears: Vec<Heard>,
    /// The communication radio its microphone keys.
    pub talks_on: Option<u8>,
}

impl Headset {
    /// How loud `source` is in it.
    #[must_use]
    pub fn level(&self, source: AudioSource) -> f32 {
        level(&self.hears, source)
    }
}

/// What everybody hears.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioMix {
    /// The pilot's headset, the copilot's and the passengers'.
    pub headsets: [Headset; 3],
    /// The cabin speaker.
    pub speaker: Vec<Heard>,
}

impl AudioMix {
    /// How loud `source` is over the speaker.
    #[must_use]
    pub fn speaker_level(&self, source: AudioSource) -> f32 {
        level(&self.speaker, source)
    }
}

fn level(among: &[Heard], source: AudioSource) -> f32 {
    let found = among.iter().find(|heard| heard.source == source);
    found.map_or(0.0, Heard::level)
}

impl Suite {
    /// What everybody in the aircraft hears now: the host plays the sounds by it.
    #[must_use]
    pub fn audio_mix(&self) -> AudioMix {
        let messages = self.settings.sound.messages;
        self.radios.mix(&self.sensed, messages.clamp(0.0, 1.0))
    }
}

/// Directions of the two radios when both are heard: eleven and one o'clock.
const BOTH_DEG: [f32; 2] = [-30.0, 30.0];

impl Radios {
    /// What everybody hears, with alerts and messages at the volume `alerts`.
    pub(super) fn mix(&self, sensed: &Sensed, alerts: f32) -> AudioMix {
        let audio = &self.audio;
        let isolated = audio.isolation;
        let [first, second] = audio.com_heard;
        // Radios each pilot hears, and the one they talk on.
        let (pilots, copilots) = if audio.split {
            (([true, false], Some(0)), ([false, true], Some(1)))
        } else {
            let common = ([first, second], Some(audio.mic));
            let alone = isolated == Isolation::Pilot;
            (common, if alone { ([false; 2], None) } else { common })
        };
        let shared = isolated == Isolation::None && !audio.split;
        let behind = if shared { [first, second] } else { [false; 2] };
        let alert = Heard {
            source: AudioSource::Alerts,
            volume: alerts,
            muted: None,
            from_deg: None,
        };
        let headset = |seat, (radios, talks_on): ([bool; 2], Option<u8>)| {
            let mut hears = self.received(sensed, radios, talks_on);
            let common = match seat {
                Seat::Pilot => true,
                Seat::Copilot => isolated != Isolation::Pilot,
                Seat::Passengers => isolated == Isolation::None,
            };
            if common {
                self.add_stations(&mut hears);
            }
            self.add_voices(&mut hears, sensed, seat, talks_on);
            if seat != Seat::Passengers {
                hears.push(alert);
            }
            Headset {
                seat,
                hears,
                talks_on,
            }
        };
        let mut speaker = Vec::new();
        if audio.speaker {
            speaker = self.received(sensed, audio.com_selected(), Some(audio.mic));
            self.add_stations(&mut speaker);
        }
        speaker.push(alert);
        for heard in &mut speaker {
            heard.from_deg = None;
        }
        AudioMix {
            headsets: [
                headset(Seat::Pilot, pilots),
                headset(Seat::Copilot, copilots),
                headset(Seat::Passengers, (behind, None)),
            ],
            speaker,
        }
    }

    /// The communication radios of `selected` for somebody who talks on `talks_on`.
    fn received(&self, sensed: &Sensed, selected: [bool; 2], talks_on: Option<u8>) -> Vec<Heard> {
        let audio = &self.audio;
        let mut hears = Vec::new();
        // Passengers talk on no radio: the one the crew talks on goes first for them too.
        let in_use = talks_on.unwrap_or(audio.mic);
        let busy = receives(sensed, in_use);
        let radios = self.com.iter().zip(selected).zip(sensed.com_receiving);
        for (n, ((tuner, chosen), receiving)) in (0_u8..).zip(radios) {
            if !chosen {
                continue;
            }
            let from_deg = audio.radio_3d.then(|| {
                let both = selected == [true; 2];
                let side = BOTH_DEG.get(usize::from(n)).filter(|_| both);
                side.copied().unwrap_or(0.0)
            });
            let held = audio.monitor_mute && busy && in_use != n;
            let muted = held.then_some(MutedBy::RadioInUse);
            let heard = |source, muted| Heard {
                source,
                volume: tuner.volume,
                muted,
                from_deg,
            };
            hears.push(heard(AudioSource::Com(n), muted));
            if tuner.monitoring {
                let active = receiving.then_some(MutedBy::ActiveFrequency);
                hears.push(heard(AudioSource::Monitored(n), active.or(muted)));
            }
            if tuner.squelch_open && !receiving {
                hears.push(heard(AudioSource::Noise(n), muted));
            }
        }
        hears
    }

    /// The navigation stations and the marker beacon.
    fn add_stations(&self, hears: &mut Vec<Heard>) {
        let audio = &self.audio;
        let heard = |source, volume| Heard {
            source,
            volume,
            muted: None,
            from_deg: None,
        };
        for (n, (tuner, on)) in (0_u8..).zip(self.nav.iter().zip(audio.nav_heard)) {
            if on {
                hears.push(heard(AudioSource::Nav(n), tuner.volume));
            }
        }
        if audio.marker_heard {
            hears.push(heard(AudioSource::Marker, MARKER_VOLUME));
        }
    }

    /// The others on the intercom.
    fn add_voices(
        &self,
        hears: &mut Vec<Heard>,
        sensed: &Sensed,
        listener: Seat,
        talks_on: Option<u8>,
    ) {
        let audio = &self.audio;
        let [pilot, copilot, passengers] = audio.intercom_volume;
        let volume = match listener {
            Seat::Pilot => pilot,
            Seat::Copilot => copilot,
            Seat::Passengers => passengers,
        };
        for speaking in [Seat::Pilot, Seat::Copilot, Seat::Passengers] {
            if !connected(audio.isolation, listener, speaking) {
                continue;
            }
            let quiet = audio.radio_mutes_intercom
                && speaking == Seat::Passengers
                && listener != Seat::Passengers
                && receives(sensed, talks_on.unwrap_or(audio.mic));
            hears.push(Heard {
                source: AudioSource::Voice(speaking),
                volume,
                muted: quiet.then_some(MutedBy::RadioInUse),
                from_deg: audio.intercom_3d.then(|| direction(listener, speaking)),
            });
        }
    }
}

/// Whether somebody is received on radio `n`.
fn receives(sensed: &Sensed, n: u8) -> bool {
    let receiving = sensed.com_receiving.get(usize::from(n));
    receiving.copied().unwrap_or(false)
}

/// The marker beacon has no volume of its own on the panel.
const MARKER_VOLUME: f32 = 0.7;

/// Whether `listener` hears `speaking` on the intercom.
const fn connected(isolation: Isolation, listener: Seat, speaking: Seat) -> bool {
    use Seat::{Copilot, Passengers, Pilot};
    match (listener, speaking) {
        (Pilot, Pilot) | (Copilot, Copilot) => false,
        (Passengers, Passengers) => true,
        (Pilot, Copilot) | (Copilot, Pilot) => !matches!(isolation, Isolation::Pilot),
        (Copilot, Passengers) | (Passengers, Copilot) => !matches!(isolation, Isolation::Crew),
        (Pilot, Passengers) | (Passengers, Pilot) => matches!(isolation, Isolation::None),
    }
}

/// Where `speaking` sits, degrees right of straight ahead of `listener`.
const fn direction(listener: Seat, speaking: Seat) -> f32 {
    use Seat::{Copilot, Passengers, Pilot};
    match (listener, speaking) {
        (Pilot, Copilot) => 90.0,
        (Copilot, Pilot) => -90.0,
        (Pilot, Passengers) => 150.0,
        (Copilot, Passengers) => -150.0,
        (Passengers, Pilot) => -30.0,
        (Passengers, Copilot) => 30.0,
        (Pilot, Pilot) | (Copilot, Copilot) | (Passengers, Passengers) => 0.0,
    }
}
