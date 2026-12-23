//! The panel's voices and tones.

use sim3x_speaker::Speaker;

use crate::flight::Flight;

/// Environment variable with how loud the panel is, a percentage, or `off`.
const SOUND_ENV: &str = "SIMULATE_GLASS_SOUND";

/// Plays what the avionics of the aircraft flown give to hear.
pub(super) struct GlassSound {
    speaker: Speaker,
    /// From zero to one.
    volume: f32,
}

impl Default for GlassSound {
    fn default() -> Self {
        let wanted = std::env::var(SOUND_ENV).unwrap_or_default();
        Self {
            speaker: Speaker::new(),
            // A test flies the panel, but nobody listens to it.
            volume: if cfg!(test) { 0.0 } else { volume(&wanted) },
        }
    }
}

impl GlassSound {
    /// Plays what is new since the last frame. A paused flight holds no tone, and a flight
    /// taken back is heard again from there.
    pub(super) fn step(&mut self, flight: &Flight) {
        match flight.glass().filter(|_| self.volume > 0.0) {
            Some(suite) => self.speaker.hear(flight.glass_number(), suite, self.volume),
            None => self.speaker.rest(),
        }
    }
}

/// The loudness a person `wanted`; the whole when that says nothing.
fn volume(wanted: &str) -> f32 {
    if wanted.trim() == "off" {
        return 0.0;
    }
    let percent = wanted.trim().trim_end_matches('%').parse::<f32>();
    let percent = percent.ok().filter(|percent| percent.is_finite());
    percent.map_or(1.0, |percent| (percent / 100.0).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::volume;

    #[test]
    fn a_percentage_or_off_sets_the_volume() {
        let set = ["", "off", "35", "35%", "250", "loud"].map(volume);
        assert_eq!(set, [1.0, 0.0, 0.35, 0.35, 1.0, 1.0]);
    }
}
