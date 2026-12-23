//! Which readings the avionics believe.
//!
//! A reading that is too old, that is no number, or that no working sensor can give is
//! taken away before anything is worked out from it. The instrument is then flagged, and
//! the modes that need it end, just as when the sensor gives nothing.

use serde::{Deserialize, Serialize};

use super::{AirData, Attitude, EngineSensors, GpsFix, NavGuidance, NavSignal, Sensed};

/// Oldest attitude still flown on, seconds.
const ATTITUDE_S: f64 = 0.25;
/// Oldest air data still shown, seconds.
const AIR_S: f64 = 0.5;
/// Oldest position still navigated on: the receiver gives one at least every second.
const GPS_S: f64 = 2.0;
/// Oldest guidance of a navigation receiver still followed, seconds.
const NAV_S: f64 = 0.5;
/// Oldest engine readings still shown, seconds.
const ENGINE_S: f64 = 2.0;
/// Oldest report of the servos they are still engaged on, seconds.
const SERVOS_S: f64 = 0.5;

/// How long ago each unit measured what it gives, seconds.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Ages {
    /// Air data.
    pub air_s: f64,
    /// Attitude and heading.
    pub attitude_s: f64,
    /// The standby instrument.
    pub standby_s: f64,
    /// Satellite navigation.
    pub gps_s: f64,
    /// Engine and airframe.
    pub engine_s: f64,
    /// The two navigation receivers.
    pub nav_s: [f64; 2],
    /// The autopilot servos.
    pub servos_s: f64,
}

/// A reading measured `age_s` ago may be used. An age that is no number is not one.
fn fresh(age_s: f64, limit_s: f64) -> bool {
    age_s <= limit_s
}

/// `value` when it lies between `low` and `high`, which no value but a number does.
fn within(value: f64, low: f64, high: f64) -> bool {
    (low..=high).contains(&value)
}

fn keep(reading: &mut Option<f64>, low: f64, high: f64) {
    *reading = reading.filter(|value| within(*value, low, high));
}

impl AirData {
    fn believed(mut self) -> Option<Self> {
        keep(&mut self.oat_c, -100.0, 100.0);
        keep(&mut self.aoa, -2.0, 3.0);
        let sound = within(self.ias_kt, 0.0, 600.0)
            && within(self.pressure_alt_ft, -2_000.0, 60_000.0)
            && within(self.vs_fpm, -30_000.0, 30_000.0);
        sound.then_some(self)
    }
}

impl Attitude {
    fn believed(mut self) -> Option<Self> {
        keep(&mut self.heading_deg, 0.0, 360.0);
        let sound = within(self.pitch_deg, -90.0, 90.0)
            && within(self.roll_deg, -180.0, 180.0)
            && within(self.turn_rate_dps, -400.0, 400.0)
            && within(self.lateral_g, -20.0, 20.0)
            && within(self.normal_g, -20.0, 20.0);
        sound.then_some(self)
    }
}

impl GpsFix {
    fn believed(self) -> Option<Self> {
        let sound = self.at.is_on_earth()
            && within(self.altitude_ft, -2_000.0, 200_000.0)
            && within(self.ground_speed_kt, 0.0, 2_000.0)
            && within(self.track_deg, 0.0, 360.0)
            && self.vertical_fpm.is_finite()
            && within(self.accuracy_ft, 0.0, f64::MAX);
        sound.then_some(self)
    }
}

impl NavSignal {
    fn is_believed(&self) -> bool {
        match self.guidance {
            NavGuidance::Vor { radial_deg } => within(radial_deg, 0.0, 360.0),
            NavGuidance::Localizer {
                course_deg,
                right_deg,
                up_deg,
            } => {
                within(course_deg, 0.0, 360.0)
                    && within(right_deg, -180.0, 180.0)
                    && up_deg.is_none_or(f64::is_finite)
            }
        }
    }
}

impl EngineSensors {
    /// Only the probe that gives no number is left out: the others still tell the pilot
    /// about the engine.
    fn believed(mut self) -> Self {
        let single = [
            &mut self.rpm,
            &mut self.manifold_inhg,
            &mut self.fuel_flow_gph,
            &mut self.fuel_psi,
            &mut self.oil_psi,
            &mut self.oil_f,
            &mut self.fuel_left_gal,
            &mut self.fuel_right_gal,
            &mut self.volts,
            &mut self.amps,
            &mut self.flaps_deg,
            &mut self.pitch_trim,
        ];
        let probes = self.cht_f.iter_mut().chain(&mut self.egt_f);
        for reading in single.into_iter().chain(probes) {
            *reading = reading.filter(|value| value.is_finite());
        }
        self
    }
}

impl Sensed {
    /// Takes away every reading that is not to be believed.
    pub(crate) fn discard_invalid(&mut self) {
        let ages = self.ages;
        self.air = self.air.filter(|_| fresh(ages.air_s, AIR_S));
        self.air = self.air.and_then(AirData::believed);
        self.attitude = self.attitude.filter(|_| fresh(ages.attitude_s, ATTITUDE_S));
        self.attitude = self.attitude.and_then(Attitude::believed);
        self.standby = self.standby.filter(|_| fresh(ages.standby_s, AIR_S));
        if let Some(standby) = &mut self.standby {
            standby.air = standby.air.and_then(AirData::believed);
            standby.attitude = standby.attitude.and_then(Attitude::believed);
        }
        self.gps = self.gps.filter(|_| fresh(ages.gps_s, GPS_S));
        self.gps = self.gps.and_then(GpsFix::believed);
        for (signal, age_s) in self.nav.iter_mut().zip(ages.nav_s) {
            *signal = signal
                .take()
                .filter(|signal| fresh(age_s, NAV_S) && signal.is_believed());
        }
        self.engine = if fresh(ages.engine_s, ENGINE_S) {
            self.engine.believed()
        } else {
            EngineSensors::default()
        };
        if !fresh(ages.servos_s, SERVOS_S) {
            self.servos.available = false;
        }
        self.utc_s = self.utc_s.filter(|utc| utc.is_finite());
        self.discard_unheard();
        if let Some(weather) = &mut self.weather {
            weather.discard_expired();
        }
        self.aligning = self.aligning.filter(|done| done.is_finite());
        for part in [&mut self.light_bus, &mut self.cockpit_lux] {
            *part = part.filter(|value| value.is_finite());
        }
    }
}
