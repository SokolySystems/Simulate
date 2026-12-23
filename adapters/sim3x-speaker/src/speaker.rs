//! What a host shows its avionics to.

mod device;
mod making;

use sim3x_avionics::Suite;
use sim3x_sound::Listener;
use tracing::{info, warn};

use crate::line::Health;
use device::{DeviceError, Found, Playing, find};
use making::Making;

/// Frames between two looks for a device while there is none.
const LOOK_AGAIN: u32 = 600;

/// Plays what the avionics give to hear.
///
/// ```no_run
/// # let suite = sim3x_avionics::Suite::new(sim3x_avionics::aircraft::c172s("N12345"));
/// let mut speaker = sim3x_speaker::Speaker::new();
/// // Once for every frame, after the avionics have been stepped:
/// speaker.hear(1, &suite, 1.0);
/// ```
#[derive(Default)]
pub struct Speaker {
    listener: Listener,
    state: State,
    /// It has said that nothing can be heard.
    warned: bool,
}

#[derive(Default)]
enum State {
    /// It has not been asked to play yet.
    #[default]
    New,
    /// The sounds are being made for a device.
    Making(Found, Making),
    Playing(Playing),
    /// There is no device, or it has failed; frames since then.
    Silent(u32),
}

impl Speaker {
    /// A speaker that opens the sound device when it first has something to follow.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Plays what `suite` gives to hear since it was last shown, at the loudness `volume`
    /// from zero to one. To be called once for every frame. `source` tells one set of
    /// avionics from another: what others gave before they were first shown is not played.
    pub fn hear(&mut self, source: u32, suite: &Suite, volume: f32) {
        self.go_on();
        match &mut self.state {
            State::Playing(playing) => match playing.look() {
                Health::Awake => {
                    let line = &mut playing.line;
                    self.listener
                        .hear(source, suite, volume, |order| line.give(order));
                }
                // What it slept through is no longer true when it wakes.
                Health::Asleep { knock } => {
                    if knock {
                        playing.line.hush();
                    }
                    self.listener.forget();
                }
                Health::Lost => {
                    info!("the sound device is gone; looking for another");
                    self.listener.forget();
                    self.state = State::New;
                }
            },
            // Nothing is lost while the sounds are made: it is ordered as soon as they are.
            State::Making(..) => self.listener.hear(source, suite, volume, |_| false),
            State::New | State::Silent(_) => self.listener.forget(),
        }
    }

    /// Falls silent while there are no avionics to follow.
    pub fn rest(&mut self) {
        self.listener.forget();
        if let State::Playing(playing) = &mut self.state {
            playing.line.hush();
        }
    }

    /// Opens a device, a step for every frame.
    fn go_on(&mut self) {
        self.state = match std::mem::take(&mut self.state) {
            State::New => self.look(),
            State::Silent(frames) if frames >= LOOK_AGAIN => self.look(),
            State::Silent(frames) => State::Silent(frames.wrapping_add(1)),
            State::Making(found, making) => match making.go_on() {
                Ok(bank) => match found.play(bank) {
                    Ok(playing) => {
                        self.warned = false;
                        State::Playing(playing)
                    }
                    Err(error) => self.fall_silent(&error),
                },
                Err(making) => State::Making(found, making),
            },
            playing @ State::Playing(_) => playing,
        };
    }

    fn look(&mut self) -> State {
        let found = match find() {
            Ok(found) => found,
            Err(error) => return self.fall_silent(&error),
        };
        match Making::begin(found.rate_hz()) {
            Ok(making) => State::Making(found, making),
            Err(error) => {
                warn!(%error, "no thread to make the voices with");
                State::Silent(0)
            }
        }
    }

    fn fall_silent(&mut self, error: &DeviceError) -> State {
        if !self.warned {
            warn!(
                error = error as &dyn std::error::Error,
                "the voices and tones of the panel are not heard"
            );
            self.warned = true;
        }
        State::Silent(0)
    }
}
