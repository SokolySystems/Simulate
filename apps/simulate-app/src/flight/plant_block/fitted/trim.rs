//! Mechanical pitch trim feedback, separate from the flight control input.

use sim_avionics_bay::{Signal, SignalKind};
use sim_core::AirframeArticulation;

use super::Fitted;

// 172 MM 27-31-00. Positive tab travel is trailing edge down (nose up).
// The aircraft renderer uses the opposite sign with its authored -X hinge.
const TAB_UP: f64 = 22_f64.to_radians();
const TAB_DOWN: f64 = 19_f64.to_radians();

pub(super) struct Feedback {
    wheel: usize,
    index: usize,
    tab: usize,
}

impl Feedback {
    pub(super) fn bind(aircraft: &str, signals: &[Signal]) -> Option<Self> {
        if aircraft != "c172s" {
            return None;
        }
        let radians = |key: &str| {
            signals.iter().position(|s| {
                s.name == key && matches!(&s.kind, SignalKind::Quantity { unit } if unit == "rad")
            })
        };
        Some(Self {
            wheel: radians("trim.wheel_angle")?,
            index: radians("trim.indicator")?,
            tab: radians("trim.pitch")?,
        })
    }

    fn apply(&self, values: &[Option<f64>], art: &mut AirframeArticulation) {
        let read = |i: usize| values.get(i).copied().flatten().filter(|x| x.is_finite());
        art.pitch_trim_wheel_rad = read(self.wheel);
        art.pitch_trim_indicator_norm = read(self.index).map(|angle| {
            let stop = if angle > 0. { TAB_DOWN } else { TAB_UP };
            (-angle / stop).clamp(-1., 1.)
        });
        if let Some(tab) = read(self.tab) {
            set_tab(art, -tab.clamp(-TAB_UP, TAB_DOWN));
        }
    }
}

fn set_tab(art: &mut AirframeArticulation, radians: f64) {
    let [roll, _, yaw] = art.trim_tab_rad;
    art.trim_tab_rad = [roll, radians, yaw];
}

/// Basic 172S has no pickups. Scale the flight model's normalized command
/// to the same asymmetric stops without reporting any measured channels.
pub(super) fn unfitted(art: &mut AirframeArticulation) {
    let [_, pitch, _] = art.cockpit.trim_norm;
    if pitch.is_finite() {
        let stop = if pitch > 0. { TAB_UP } else { TAB_DOWN };
        set_tab(art, pitch.clamp(-1., 1.) * stop);
    }
}

impl Fitted {
    /// Project the last completed sample without writing to the pilot or FDM.
    pub(in crate::flight) fn pose_trim(&self, art: &mut AirframeArticulation) {
        if let Some(channels) = &self.trim {
            channels.apply(self.told(), art);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signals() -> [Signal; 3] {
        ["trim.pitch", "trim.indicator", "trim.wheel_angle"]
            .map(|name| Signal::quantity(name, "rad"))
    }

    #[test]
    fn trim_contract_requires_all_three_radian_readings() {
        assert!(Feedback::bind("other", &signals()).is_none());
        let [tab, index, wheel] = signals();
        let wrong = [tab, index, Signal::quantity(&wheel.name, "deg")];
        assert!(Feedback::bind("c172s", &wrong).is_none());
        assert!(Feedback::bind("c172s", &[wheel]).is_none());
    }

    #[test]
    fn broken_index_does_not_stop_the_spindle_or_the_tab() -> Result<(), &'static str> {
        let linkage = Feedback::bind("c172s", &signals()).ok_or("trim inputs")?;
        let mut art = AirframeArticulation {
            trim_tab_rad: [0.03, 0., 0.04],
            ..Default::default()
        };
        art.cockpit.trim_norm = [0., 0.31, 0.];
        for (tab, expected) in [(TAB_DOWN, -1.), (-TAB_UP, 1.), (0., 0.)] {
            let sample = [Some(tab), Some(0.), Some(7.5)];
            linkage.apply(&sample, &mut art);
            assert_eq!(art.pitch_trim_indicator_norm, Some(0.));
            assert_eq!(art.pitch_trim_wheel_rad, Some(7.5));
            assert_eq!(art.trim_tab_rad, [0.03, -tab, 0.04]);
            linkage.apply(&[Some(tab), Some(tab), None], &mut art);
            assert_eq!(art.pitch_trim_indicator_norm, Some(expected));
            assert_eq!(art.pitch_trim_wheel_rad, None);
            assert_eq!(art.cockpit.trim_norm, [0., 0.31, 0.]);
            linkage.apply(&[Some(f64::INFINITY), Some(f64::NAN)], &mut art);
            assert_eq!(art.pitch_trim_indicator_norm, None);
            assert_eq!(art.trim_tab_rad, [0.03, -tab, 0.04]);
        }
        Ok(())
    }

    #[test]
    fn basic_trim_sees_both_stops() {
        for (cmd, tab) in [(1., TAB_UP), (-1., -TAB_DOWN), (0., 0.)] {
            let mut art = AirframeArticulation::default();
            art.cockpit.trim_norm = [0., cmd, 0.];
            unfitted(&mut art);
            assert_eq!(art.trim_tab_rad, [0., tab, 0.]);
            assert!(art.pitch_trim_indicator_norm.is_none());
        }
    }
}
