//! The tones that are heard for as long as a state of the avionics holds.

use libm::{floor, fmod};

use crate::tone::timbre;

/// Seconds a tone takes to come and to go.
const EDGE_S: f64 = 0.004;
/// Beeps a second where the angle of attack begins to be told.
const SLOWEST_HZ: f64 = 2.5;
/// Beeps a second just before the stall.
const FASTEST_HZ: f64 = 10.0;

/// A marker beacon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Marker {
    /// Four to seven miles from the runway.
    Outer,
    /// At the decision height.
    Middle,
    /// Before the runway's threshold.
    Inner,
}

/// How near the wing is to its stall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stalling {
    /// From zero, where the tone begins, to one, where it no longer pauses.
    Near(f64),
    /// So near that the tone does not pause.
    Now,
}

/// The states with a tone that hold now.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Held {
    /// The autopilot has let go by itself, and nobody has acknowledged it.
    pub disconnect: bool,
    /// The marker beacon the aircraft is above, if it is listened to.
    pub marker: Option<Marker>,
    /// The wing nears its stall.
    pub stalling: Option<Stalling>,
}

/// A tone that repeats.
#[derive(Debug, Clone, Copy)]
struct Pattern {
    /// Its pitch in the first and in the second half of each turn.
    hz: [f64; 2],
    /// How often it repeats in a second.
    turns_hz: f64,
    /// The parts of a turn it is heard in.
    keyed: [(f64, f64); 2],
    /// How loud it is beside a voice that is heard alone.
    loud: f64,
}

const ALWAYS: [(f64, f64); 2] = [(0.0, 1.0), (1.0, 1.0)];

impl Pattern {
    /// High and low without a pause.
    const DISCONNECT: Self = Self {
        hz: [1_150.0, 820.0],
        turns_hz: 2.0,
        keyed: ALWAYS,
        loud: 0.5,
    };

    fn of_marker(marker: Marker) -> Self {
        let (hz, turns_hz, keyed) = match marker {
            // Two dashes a second.
            Marker::Outer => (400.0, 2.0, [(0.0, 0.75), (1.0, 1.0)]),
            // Ninety-five pairs of a dot and a dash a minute.
            Marker::Middle => (
                1_300.0,
                95.0 / 60.0,
                [(0.0, 1.0 / 6.0), (2.0 / 6.0, 5.0 / 6.0)],
            ),
            // Six dots a second.
            Marker::Inner => (3_000.0, 6.0, [(0.0, 0.5), (1.0, 1.0)]),
        };
        Self {
            hz: [hz; 2],
            turns_hz,
            keyed,
            loud: 0.35,
        }
    }

    fn of_stalling(stalling: Stalling) -> Self {
        let (turns_hz, keyed) = match stalling {
            Stalling::Near(part) => {
                let part = part.clamp(0.0, 1.0);
                let turns_hz = SLOWEST_HZ + (FASTEST_HZ - SLOWEST_HZ) * part;
                (turns_hz, [(0.0, 0.5), (1.0, 1.0)])
            }
            Stalling::Now => (FASTEST_HZ, ALWAYS),
        };
        Self {
            hz: [1_600.0; 2],
            turns_hz,
            keyed,
            loud: 0.45,
        }
    }

    fn is_keyed(&self, turn: f64) -> bool {
        self.keyed
            .iter()
            .any(|(from, to)| (*from..*to).contains(&turn))
    }
}

/// Makes the samples of a tone that repeats.
#[derive(Debug, Clone, Copy, Default)]
struct Sounder {
    /// Turns of its note, less the whole ones.
    note: f64,
    /// How far it is into the pattern, from zero to one.
    turn: f64,
    /// How loud it is now, which follows the key.
    loud: f64,
    /// The last pitch, in which it fades.
    hz: f64,
}

impl Sounder {
    fn next(&mut self, pattern: Option<Pattern>, rate: f64) -> f64 {
        let aim = match pattern {
            Some(pattern) => {
                let [first, second] = pattern.hz;
                self.hz = if self.turn < 0.5 { first } else { second };
                let keyed = pattern.is_keyed(self.turn);
                self.turn = fmod(self.turn + pattern.turns_hz / rate, 1.0);
                if keyed { pattern.loud } else { 0.0 }
            }
            None if self.loud <= 0.0 => {
                *self = Self::default();
                return 0.0;
            }
            None => 0.0,
        };
        let step = 0.5 / (EDGE_S * rate);
        self.loud += (aim - self.loud).clamp(-step, step);
        self.note += self.hz / rate;
        self.note -= floor(self.note);
        self.loud * timbre(self.note, self.hz, rate)
    }
}

/// Makes the samples of every tone that is held.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Sounders {
    disconnect: Sounder,
    marker: Sounder,
    stalling: Sounder,
}

impl Sounders {
    /// The next sample at `rate`.
    pub(crate) fn next(&mut self, held: &Held, rate: f64) -> f64 {
        let disconnect = held.disconnect.then_some(Pattern::DISCONNECT);
        let marker = held.marker.map(Pattern::of_marker);
        let stalling = held.stalling.map(Pattern::of_stalling);
        self.disconnect.next(disconnect, rate)
            + self.marker.next(marker, rate)
            + self.stalling.next(stalling, rate)
    }
}
