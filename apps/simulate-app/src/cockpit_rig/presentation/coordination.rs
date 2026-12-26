//! Interaction between cadence retries and the pixel budget.

use super::*;

impl crate::cockpit_rig::CockpitRig {
    /// Isolate tests from process-wide scenery environment variables.
    pub(crate) fn set_test_budget(&mut self, limit: bool, pixels: Option<u64>) {
        self.presentation.limit = limit;
        self.presentation.explicit_pixels = pixels;
    }
}

fn run_frame(state: &mut Presentation, dt: f64) -> (bool, u64) {
    let (retained, limited) = state.scenery_cadence(dt, true);
    let baseline = if limited { SPLIT_PIXELS } else { u64::MAX };
    let size = state.quality.pixels(baseline, !retained);
    state.quality.presented(dt, !retained, [1440, 810], true);
    (limited, size)
}

#[test]
fn only_a_single_primary_camera_is_eligible() {
    use OperatorViewportMode::*;
    for mode in [
        Cockpit,
        HudForward,
        Chase,
        ChartMap,
        VolumetricScene,
        SensorAperture,
    ] {
        assert_eq!(primary_eye(mode, 0), matches!(mode, Cockpit | HudForward));
        assert!(!primary_eye(mode, 1));
        assert!(!primary_eye(mode, 3));
    }
}

#[test]
fn restore_pixels_before_retrying_full_world_cadence() -> Result<(), &'static str> {
    let mut state = Presentation::default();
    state.quality.configure(Mode::Active, true);
    let mut first_drop = None;
    let mut split_at = None;
    for i in 0..360 {
        let (split, pixels) = run_frame(&mut state, 0.025);
        if split {
            split_at.get_or_insert(i);
        }
        if pixels < SPLIT_PIXELS {
            assert!(split);
            first_drop.get_or_insert(i);
        }
    }
    assert!(first_drop.ok_or("no downshift")? > split_at.ok_or("no cadence limit")? + 200);
    let mut recovered_at = None;
    for i in 0..1000 {
        let (split, pixels) = run_frame(&mut state, DISPLAY_PERIOD_S);
        if pixels == SPLIT_PIXELS {
            recovered_at.get_or_insert(i);
        }
        if !split {
            let high = recovered_at.ok_or("retry before pixel recovery")?;
            assert!(i - high >= 359, "full rate too close to the pixel change");
            return Ok(());
        }
    }
    Err("the split cadence never recovered")
}

#[test]
fn a_streaming_recommendation_never_alters_the_original_clock() {
    let mut observer = Presentation::default();
    observer.quality.configure(Mode::Observe, true);
    let mut baseline = SceneryClock::default();
    for dt in std::iter::repeat_n(0.025, 400).chain(std::iter::repeat_n(DISPLAY_PERIOD_S, 600)) {
        let expected = baseline.retain(dt, false, true, FrameTarget::default());
        let (retained, limited) = observer.scenery_cadence(dt, true);
        assert_eq!(retained, expected);
        assert_eq!(limited, baseline.limited_s > 0.0);
        let original = if limited { SPLIT_PIXELS } else { u64::MAX };
        assert_eq!(observer.quality.pixels(original, !retained), original);
        observer.quality.presented(dt, !retained, [1440, 810], true);
    }
}

#[test]
fn a_cadence_transition_discards_prior_pressure() {
    let mut state = Presentation::default();
    state.quality.configure(Mode::Active, true);
    for _ in 0..235 {
        state.quality.presented(0.025, true, [1440, 810], true);
    }
    for _ in 0..90 {
        assert_eq!(run_frame(&mut state, 0.025).1, SPLIT_PIXELS);
    }
}
