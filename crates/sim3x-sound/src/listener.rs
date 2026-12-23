//! Follows what the avionics give to hear.

use sim3x_avionics::Suite;
use sim3x_avionics::suite::afcs::Disconnect;
use sim3x_avionics::suite::alerts::Sound;

use crate::held::{Held, Marker, Stalling};
use crate::mixer::{Levels, Order};

/// Where the tone of the angle of attack begins and where it no longer pauses, as parts of
/// the stall's angle: at the lowest chevron of the gauge, which is its caution, and at the
/// highest, its warning of the stall.
const CAUTION: f64 = 0.72;
const STALL_WARNING: f64 = 0.85;

/// Seconds of the avionics' time after which what was missed is no longer told: by then the
/// aircraft is elsewhere.
const STALE_S: f64 = 5.0;

/// Turns the state of the avionics into orders: each sound they queue once and in their
/// order, and the tones for as long as their causes hold.
#[derive(Debug, Clone, Default)]
pub struct Listener {
    /// Whose avionics it has followed, and how far.
    followed: Option<Followed>,
    levels: Option<Levels>,
}

#[derive(Debug, Clone, Copy)]
struct Followed {
    source: u32,
    /// Serial number of the last sound that was ordered.
    heard: u32,
    /// The avionics' time, seconds.
    uptime_s: f64,
    /// The autopilot's release by hand is being alerted.
    let_go: bool,
}

impl Listener {
    /// Forgets the avionics it followed. What it is shown next it follows from then on.
    pub fn forget(&mut self) {
        self.followed = None;
        self.levels = None;
    }

    /// Orders what `suite` gives to hear since the last time, at the loudness `volume` from
    /// zero to one. `source` tells one set of avionics from another. `give` passes an order
    /// on and answers whether it could; what it cannot take now is ordered the next time.
    pub fn hear(
        &mut self,
        source: u32,
        suite: &Suite,
        volume: f32,
        mut give: impl FnMut(Order) -> bool,
    ) {
        let levels = Levels {
            alerts: volume.clamp(0.0, 1.0),
            messages: suite.settings.sound.messages.clamp(0.0, 1.0),
        };
        if self.levels != Some(levels) && give(Order::Level(levels)) {
            self.levels = Some(levels);
        }
        let last = suite.alerts.last_serial();
        let let_go = matches!(suite.afcs.disconnect, Some(Disconnect::Manual(_)));
        let known = self
            .followed
            .filter(|known| known.source == source && known.precedes(suite, last));
        // The past of avionics it has not followed, or that were taken back in time, has been
        // heard or never will be.
        let mut now = known.unwrap_or(Followed {
            source,
            heard: last,
            uptime_s: f64::NEG_INFINITY,
            let_go: false,
        });
        for (serial, sound) in suite.alerts.sounds_after(now.heard) {
            // The tone of an autopilot that let go by itself is held, not played once.
            let is_held =
                sound == Sound::Disconnect && suite.afcs.disconnect == Some(Disconnect::Automatic);
            if !is_held && !give(Order::Play(sound)) {
                break;
            }
            now.heard = serial;
        }
        if now.let_go && !let_go {
            give(Order::Silence(Sound::Disconnect));
        }
        now.let_go = let_go;
        // Avionics that stand still, as in a paused flight, hold no tone.
        if suite.sensed.uptime_s > now.uptime_s {
            give(Order::Hold(held(suite)));
        }
        now.uptime_s = suite.sensed.uptime_s;
        self.followed = Some(now);
    }
}

impl Followed {
    /// Whether `suite` is what became of the avionics that were followed, not long after.
    fn precedes(&self, suite: &Suite, last: u32) -> bool {
        let later_s = suite.sensed.uptime_s - self.uptime_s;
        last.wrapping_sub(self.heard).cast_signed() >= 0 && (0.0..=STALE_S).contains(&later_s)
    }
}

/// The tones `suite` holds.
fn held(suite: &Suite) -> Held {
    let marker = suite
        .sensed
        .marker
        .filter(|_| suite.radios.audio.marker_heard);
    let angle = suite.sensed.air.and_then(|air| air.aoa);
    Held {
        disconnect: suite.afcs.disconnect == Some(Disconnect::Automatic),
        marker: marker.and_then(|marker| match marker {
            0 => Some(Marker::Outer),
            1 => Some(Marker::Middle),
            2 => Some(Marker::Inner),
            _ => None,
        }),
        stalling: angle
            .filter(|_| !suite.sensed.on_ground)
            .and_then(|angle| match angle {
                a if a >= STALL_WARNING => Some(Stalling::Now),
                a if a >= CAUTION => {
                    Some(Stalling::Near((a - CAUTION) / (STALL_WARNING - CAUTION)))
                }
                _ => None,
            }),
    }
}
