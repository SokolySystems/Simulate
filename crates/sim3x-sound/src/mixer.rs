//! What a loudspeaker is given: the sounds in the order of their urgency, over the tones
//! that are held.

use core::cmp::Reverse;

use sim3x_avionics::suite::alerts::Sound;

use crate::bank::Bank;
use crate::held::{Held, Sounders};
use crate::urgency::Urgency;

/// Sounds that can wait for their turn, twice as many as the avionics keep.
const WAITING: usize = 32;
/// Seconds in which a sound that is cut short fades.
const FADE_S: f64 = 0.01;
/// Seconds between a sound and the next.
const PAUSE_S: f64 = 0.12;
/// Seconds after which held tones stop if they have not been ordered again: whoever orders
/// them has stopped, and a tone must not outlast its cause.
const RENEWED_S: f64 = 0.6;
/// What is left of the held tones while something is said over them.
const UNDER_A_VOICE: f64 = 0.3;

/// How loud it is, from zero to one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Levels {
    /// The alerts.
    pub alerts: f32,
    /// The tone of messages, as a part of that of the alerts.
    pub messages: f32,
}

impl Default for Levels {
    fn default() -> Self {
        Self {
            alerts: 1.0,
            messages: 1.0,
        }
    }
}

/// What a mixer is told to do.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Order {
    /// Plays a sound once, when its turn comes.
    Play(Sound),
    /// Says no more of a sound, whether it is heard now or still waits.
    Silence(Sound),
    /// Holds these tones and lets go of the others. To be repeated while they hold.
    Hold(Held),
    /// Sets how loud it is.
    Level(Levels),
}

/// The sound that is heard now.
#[derive(Debug, Clone, Copy)]
struct Heard {
    sound: Sound,
    /// The next of its samples.
    at: usize,
    /// It is being cut short, and this much of it is left.
    fading: Option<f64>,
}

/// The sounds that wait, in the order they came, and the free places after them.
#[derive(Debug, Clone, Default)]
struct Waiting([Option<Sound>; WAITING]);

impl Waiting {
    fn has_room(&self) -> bool {
        self.0.iter().any(Option::is_none)
    }

    fn push(&mut self, sound: Sound) {
        if let Some(place) = self.0.iter_mut().find(|place| place.is_none()) {
            *place = Some(sound);
        }
    }

    /// Keeps those that `which` names by their place, and moves them up.
    fn keep(&mut self, which: impl Fn(usize, Sound) -> bool) {
        let kept = self.0.into_iter().flatten().enumerate();
        let mut kept = kept.filter(|(place, sound)| which(*place, *sound));
        for place in &mut self.0 {
            *place = kept.next().map(|(_, sound)| sound);
        }
    }

    /// Takes out the most urgent, the first of them if there are several.
    fn take_most_urgent(&mut self) -> Option<Sound> {
        let waiting = self.0.iter().flatten().copied().enumerate();
        let (next, sound) =
            waiting.min_by_key(|(place, sound)| (Reverse(Urgency::of(*sound)), *place))?;
        self.keep(|place, _| place != next);
        Some(sound)
    }
}

/// Mixes the sounds of a [`Bank`]. It neither allocates nor frees anything after it is made.
#[derive(Debug, Clone)]
pub struct Mixer {
    bank: Bank,
    rate: f64,
    levels: Levels,
    heard: Option<Heard>,
    waiting: Waiting,
    /// Samples until the next sound may begin.
    pause: u32,
    held: Held,
    /// Seconds since the held tones were ordered.
    unrenewed_s: f64,
    /// How much of the held tones is heard, which sinks under a voice.
    room: f64,
    sounders: Sounders,
}

impl Mixer {
    /// A mixer for the sounds in `bank`, at the rate of the bank.
    #[must_use]
    pub fn new(bank: Bank) -> Self {
        Self {
            rate: f64::from(bank.rate_hz()),
            bank,
            levels: Levels::default(),
            heard: None,
            waiting: Waiting::default(),
            pause: 0,
            held: Held::default(),
            unrenewed_s: 0.0,
            room: 1.0,
            sounders: Sounders::default(),
        }
    }

    /// Whether another sound can wait. While none can, orders are to be left where they are.
    #[must_use]
    pub fn has_room(&self) -> bool {
        self.waiting.has_room()
    }

    /// The sound being heard.
    #[must_use]
    pub fn heard(&self) -> Option<Sound> {
        self.heard.map(|heard| heard.sound)
    }

    /// Does what it is told.
    pub fn obey(&mut self, order: Order) {
        match order {
            Order::Play(sound) => self.play(sound),
            Order::Silence(sound) => {
                self.waiting.keep(|_, other| other != sound);
                self.cut_short(|heard| heard == sound);
            }
            Order::Hold(held) => {
                self.held = held;
                self.unrenewed_s = 0.0;
            }
            Order::Level(levels) => self.levels = levels,
        }
    }

    /// Falls silent and forgets what waits.
    pub fn hush(&mut self) {
        self.waiting = Waiting::default();
        self.held = Held::default();
        self.cut_short(|_| true);
    }

    fn play(&mut self, sound: Sound) {
        self.waiting.push(sound);
        if Urgency::of(sound) == Urgency::Warning {
            self.cut_short(|heard| Urgency::of(heard) < Urgency::Warning);
        }
    }

    fn cut_short(&mut self, which: impl Fn(Sound) -> bool) {
        if let Some(heard) = &mut self.heard
            && heard.fading.is_none()
            && which(heard.sound)
        {
            heard.fading = Some(1.0);
        }
    }

    /// The next sample, between minus one and one.
    pub fn next_sample(&mut self) -> f32 {
        if self.heard.is_none() {
            self.begin_next();
        }
        let sound = self.sample_of_sound();
        self.unrenewed_s += 1.0 / self.rate;
        if self.unrenewed_s > RENEWED_S {
            self.held = Held::default();
        }
        let aim = if self.heard.is_some() {
            UNDER_A_VOICE
        } else {
            1.0
        };
        let step = 1.0 / (0.05 * self.rate);
        self.room += (aim - self.room).clamp(-step, step);
        let tones = self.sounders.next(&self.held, self.rate) * self.room;
        let alerts = f64::from(self.levels.alerts);
        ((sound + tones) * alerts).clamp(-1.0, 1.0) as f32
    }

    /// Begins the most urgent of those that wait, the first of them if there are several.
    fn begin_next(&mut self) {
        if self.pause > 0 {
            self.pause -= 1;
            return;
        }
        let Some(sound) = self.waiting.take_most_urgent() else {
            return;
        };
        self.heard = Some(Heard {
            sound,
            at: 0,
            fading: None,
        });
    }

    fn sample_of_sound(&mut self) -> f64 {
        let Some(heard) = &mut self.heard else {
            return 0.0;
        };
        let sample = self.bank.sample(heard.sound, heard.at);
        heard.at = heard.at.saturating_add(1);
        let left = heard.fading.unwrap_or(1.0);
        if let Some(fading) = &mut heard.fading {
            *fading -= 1.0 / (FADE_S * self.rate);
        }
        let loud = match heard.sound {
            Sound::Chime => f64::from(self.levels.messages),
            _ => 1.0,
        };
        match sample {
            Some(sample) if left > 0.0 => f64::from(sample) * left * loud,
            _ => {
                // What cuts a sound short does not wait.
                self.pause = if heard.fading.is_some() {
                    0
                } else {
                    (PAUSE_S * self.rate) as u32
                };
                self.heard = None;
                0.0
            }
        }
    }
}
