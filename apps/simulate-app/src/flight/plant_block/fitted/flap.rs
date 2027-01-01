//! Resolve the optional split-flap readings at installation. The simulator's
//! single aerodynamic flap angle remains available to the flight model.

use sim_avionics_bay::{Signal, SignalKind};
use sim_core::AirframeArticulation;

use super::Fitted;

/// The handle, cable indicator and two surfaces at a single systems tick.
pub(super) struct Feedback {
    handle: usize,
    indicator: usize,
    left: usize,
    right: usize,
}

impl Feedback {
    /// Match the complete 172S contract, including units, once per installation.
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
            handle: radians("flap.handle")?,
            indicator: radians("flap.angle")?,
            left: radians("flap.left")?,
            right: radians("flap.right")?,
        })
    }

    fn apply(&self, values: &[Option<f64>], art: &mut AirframeArticulation) {
        let angle = |slot: usize| {
            values
                .get(slot)
                .copied()
                .flatten()
                .filter(|v| v.is_finite())
                .map(|v| v.to_degrees().clamp(0., 30.))
        };
        if let Some(handle) = angle(self.handle) {
            art.cockpit.flap_handle_norm = handle / 30.;
        }
        art.flap_panel_deg = angle(self.left).zip(angle(self.right)).map(|(l, r)| [l, r]);
        art.flap_indicator_deg = angle(self.indicator);
    }
}

impl Fitted {
    /// Read the installed linkage without advancing it or feeding the pose back to aerodynamics.
    pub(in crate::flight) fn pose_flaps(&self, art: &mut AirframeArticulation) {
        if let Some(channels) = &self.flap {
            channels.apply(self.told(), art);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signals() -> [Signal; 4] {
        ["flap.angle", "flap.right", "flap.handle", "flap.left"]
            .map(|name| Signal::quantity(name, "rad"))
    }

    #[test]
    fn flap_pose_requires_the_aircraft_and_radian_units() {
        assert!(Feedback::bind("other", &signals()).is_none());
        let [pointer, right, handle, left] = signals();
        assert!(Feedback::bind("c172s", &[pointer.clone(), handle.clone()]).is_none());
        let wrong = [pointer, right, handle, Signal::quantity(&left.name, "deg")];
        assert!(Feedback::bind("c172s", &wrong).is_none());
    }

    #[test]
    fn disconnected_left_cable_keeps_the_handle_and_right_pickoff_independent()
    -> Result<(), &'static str> {
        let link = Feedback::bind("c172s", &signals()).ok_or("unbound")?;
        let mut art = AirframeArticulation {
            flap_deg: 7.,
            ..AirframeArticulation::default()
        };
        let state = [14_f64, 14., 30., 0.].map(|v| Some(v.to_radians()));
        link.apply(&state, &mut art);
        assert!((art.cockpit.flap_handle_norm - 1.).abs() < 1e-12);
        let [left, right] = art.flap_panel_deg.ok_or("no surfaces")?;
        assert_eq!(left, 0.);
        assert!((right - 14.).abs() < 1e-12);
        assert_eq!(Some(right), art.flap_indicator_deg);
        assert_eq!(art.flap_deg, 7.);
        link.apply(&[None], &mut art);
        assert_eq!(art.flap_panel_deg, None);
        assert_eq!(art.flap_indicator_deg, None);
        Ok(())
    }
}
