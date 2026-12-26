//! Presentation state for the powered conventional panel. The receiver
//! and its consumers still see invalid guidance immediately.

use sim_core::analog::{
    Receiver, Sense,
    auxiliary::{Deflections, Travel},
};
use sim_core::{InstrumentNeedles, SimInstant};
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Last radio sample, discarded on aircraft or timeline changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReceiverMotion {
    state: Option<Box<Sample>>,
}

#[derive(Clone, Debug, PartialEq)]
struct Sample {
    at: SimInstant,
    powered: bool,
    bearing: f64,
    travel: Travel,
}

impl ReceiverMotion {
    /// Apply power after reception. Repeated reads at one instant cannot
    /// advance the needle. Panels without the bank retain their original poses.
    pub fn pose(&mut self, needles: &mut InstrumentNeedles, at: SimInstant) {
        let Some(windows) = needles.auxiliary else {
            self.state = None;
            return;
        };
        needles.apply_receiver_power();
        let panel = &mut needles.analog;
        let powered = windows.avionics_powered;
        // Supplement 6 specifies the 90° park in powered ANT mode. Adopt
        // that stop for a missing station. Assume the undriven pointer holds
        // on loss of receiver excitation (wiring 34-51-01, sheet 1).
        let target = panel
            .adf
            .bearing_rad
            .filter(|v| v.is_finite())
            .map_or(FRAC_PI_2, f64::from);
        if self.state.as_ref().is_some_and(|last| last.at > at) {
            self.state = None;
        }
        let initial = self.state.is_none();
        let sample = self.state.get_or_insert_with(|| {
            Box::new(Sample {
                at,
                powered,
                bearing: target,
                travel: Travel::default(),
            })
        });
        let dt = at.duration_since(sample.at).as_seconds();
        if powered && sample.powered {
            // Assume at most half a turn per second through the shorter arc.
            let step = dt * PI;
            let error = (target - sample.bearing + PI).rem_euclid(TAU) - PI;
            sample.bearing = (sample.bearing + error.clamp(-step, step)).rem_euclid(TAU);
        }
        sample.powered = powered;
        sample.at = at;
        // Model flag travel and pointer withdrawal by the exposed fraction.
        // Assume 100 ms from hidden to fully visible, independent of frame rate.
        let seconds = if initial { 1. } else { dt as f32 };
        let delta = seconds * 10.;
        let travel = &mut sample.travel;
        travel.bearing_rad = sample.bearing as f32;
        travel.turn_flag = expose(
            travel.turn_flag,
            panel.turn_flag || panel.coordinator_rad_s.is_none(),
            delta,
        );
        travel.heading_flag = expose(travel.heading_flag, panel.magnetic_rad.is_none(), delta);
        travel.attitude_flag = expose(travel.attitude_flag, panel.attitude_rad.is_none(), delta);
        for (nav, radio) in travel.nav.iter_mut().zip(panel.receivers) {
            update(nav, radio, seconds);
        }
        panel.travel = Some(*travel);
    }
}

fn expose(current: f32, shown: bool, delta: f32) -> f32 {
    if shown {
        (current + delta).min(1.)
    } else {
        (current - delta).max(0.)
    }
}

fn update(nav: &mut Deflections, radio: Receiver, dt: f32) {
    // Assume two full-scale deviations per second on reacquisition. A
    // withdrawn bar retains its last position until another valid sample.
    let follow = |from: f32, target: Option<f32>| {
        let step = 2. * dt;
        target.map_or(from, |v| {
            from + (v.clamp(-1., 1.) - from).clamp(-step, step)
        })
    };
    nav.right = follow(nav.right, radio.right);
    nav.up = follow(nav.up, radio.up);
    let valid = radio.right.is_some();
    nav.lateral = expose(nav.lateral, valid, 10. * dt);
    nav.vertical = expose(nav.vertical, radio.up.is_some(), 10. * dt);
    nav.to = expose(
        nav.to,
        valid && matches!(radio.sense, Sense::To | Sense::Localizer),
        10. * dt,
    );
    nav.from = expose(nav.from, valid && radio.sense == Sense::From, 10. * dt);
}
