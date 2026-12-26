//! How long a frame may take on the display the window is on.

/// The longest frame the instruments allow on any display, seconds.
const LONGEST_S: f64 = 1.0 / 60.0;
/// A display slower than this is taken for one that reports its rate wrongly.
const SLOWEST_HZ: f64 = 24.0;

/// The time a frame may take before the picture falls behind: a 60th of a second, or one
/// refresh of a display that is slower than that.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct FrameTarget(f64);

impl Default for FrameTarget {
    fn default() -> Self {
        Self(LONGEST_S)
    }
}

impl FrameTarget {
    /// The target on a display of `rate_hz`. The default stands in for a rate that is not
    /// known or cannot be right.
    pub(super) fn of_display(rate_hz: Option<f64>) -> Self {
        rate_hz
            .filter(|hz| (SLOWEST_HZ..1.0 / LONGEST_S).contains(hz))
            .map_or_else(Self::default, |hz| Self(1.0 / hz))
    }

    /// The target in seconds.
    pub(super) const fn seconds(self) -> f64 {
        self.0
    }

    /// `at_60_hz`, a limit chosen for a 60 Hz display, stretched to this target.
    pub(super) fn scaled(self, at_60_hz: f64) -> f64 {
        at_60_hz * self.0 / LONGEST_S
    }
}

impl crate::cockpit_rig::CockpitRig {
    /// Whether the rate of the display has to be read, at the start and after
    /// [`Self::forget_display_rate`].
    pub(crate) const fn needs_display_rate(&self) -> bool {
        !self.presentation.display_known
    }

    /// Has the rate of the display read again, for a window that may be on another one.
    pub(crate) fn forget_display_rate(&mut self) {
        self.presentation.display_known = false;
    }

    /// Sets the rate of the display the window is on, or `None` if the system does not say.
    pub(crate) fn set_display_rate(&mut self, rate_hz: Option<f64>) {
        self.presentation.display_known = true;
        self.presentation.follow(FrameTarget::of_display(rate_hz));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Mode, Presentation};
    use super::*;

    #[test]
    fn only_a_slower_display_gives_a_frame_more_time() {
        let hz = |rate| 1.0 / FrameTarget::of_display(rate).seconds();
        assert!((hz(Some(50.0)) - 50.0).abs() < 1e-9);
        assert!((hz(Some(30.0)) - 30.0).abs() < 1e-9);
        for rate in [
            None,
            Some(60.0),
            Some(144.0),
            Some(0.0),
            Some(1.0),
            Some(f64::NAN),
        ] {
            assert!((hz(rate) - 60.0).abs() < 1e-9, "{rate:?}");
        }
    }

    #[test]
    fn a_steady_fifty_hz_display_is_not_overloaded() {
        let mut state = Presentation::default();
        state.follow(FrameTarget::of_display(Some(50.0)));
        state.quality.configure(Mode::Observe, true);
        for _ in 0..1000 {
            let (retained, limited) = state.scenery_cadence(0.020, true);
            assert!(!retained && !limited);
            state.quality.presented(0.020, true, [1920, 1080], true);
        }
        assert_eq!(state.quality.pixels(u64::MAX, true), u64::MAX);
        let missed = state.quality.report.map(|report| report.rates.missed_pct);
        assert_eq!(missed, Some(0.0));
    }

    #[test]
    fn a_fifty_hz_display_still_shows_an_overload() {
        let mut state = Presentation::default();
        state.follow(FrameTarget::of_display(Some(50.0)));
        assert!((0..40).any(|_| state.scenery_cadence(0.030, true).1));
    }

    #[test]
    fn a_display_change_starts_a_new_measurement() {
        let mut state = Presentation::default();
        assert!((0..40).any(|_| state.scenery_cadence(0.020, true).1));
        state.follow(FrameTarget::of_display(Some(50.0)));
        assert!(!state.scenery_cadence(0.020, true).1);
    }
}
