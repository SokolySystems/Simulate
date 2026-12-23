//! Quantities worked out from what is sensed: true airspeed, wind, trends.

use libm::{atan2, cos, exp, hypot, pow, sin, sqrt};
use serde::{Deserialize, Serialize};

use crate::earth::{wrap_180, wrap_360};
use crate::sensed::{AirData, GpsFix, Sensed};

/// Seconds the airspeed and turn trends look ahead.
const TREND_S: f64 = 6.0;
/// Time constant of the acceleration behind the airspeed trend, seconds.
const TREND_TAU_S: f64 = 1.2;
/// Time constant of the wind estimate, seconds.
const WIND_TAU_S: f64 = 4.0;
/// Slowest true airspeed the wind is worked out at, knots.
const WIND_MIN_TAS_KT: f64 = 30.0;

/// The angles of attack the gauge changes at, shares of that of the stall.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IncidenceMarks {
    /// The gauge shows from here on.
    pub visible: f64,
    /// Best for an approach.
    pub approach: f64,
    /// The pilot is cautioned.
    pub caution: f64,
    /// The pilot is warned of the stall.
    pub stall: f64,
}

/// How the probe is calibrated. An approach is flown at 1.3 times the stall speed, where
/// the wing gives 0.59 of the lift it can; the warning comes five to ten knots above the
/// stall.
pub const INCIDENCE: IncidenceMarks = IncidenceMarks {
    visible: 0.4,
    approach: 0.59,
    caution: 0.72,
    stall: 0.85,
};

/// Wind where the aircraft is.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Wind {
    /// Component blowing toward the north, knots.
    pub(super) toward_north_kt: f64,
    /// Component blowing toward the east, knots.
    pub(super) toward_east_kt: f64,
}

impl Wind {
    /// Speed, knots.
    #[must_use]
    pub fn speed_kt(self) -> f64 {
        hypot(self.toward_north_kt, self.toward_east_kt)
    }

    /// True direction the wind blows from, degrees.
    #[must_use]
    pub fn from_deg(self) -> f64 {
        wrap_360(atan2(self.toward_east_kt, self.toward_north_kt).to_degrees() + 180.0)
    }

    /// Head wind on the true heading `heading_deg`, knots; negative is a tail wind.
    #[must_use]
    pub fn head_kt(self, heading_deg: f64) -> f64 {
        self.speed_kt() * cos((self.from_deg() - heading_deg).to_radians())
    }

    /// Wind from the right on the true heading `heading_deg`, knots.
    #[must_use]
    pub fn from_right_kt(self, heading_deg: f64) -> f64 {
        self.speed_kt() * sin((self.from_deg() - heading_deg).to_radians())
    }
}

/// Quantities worked out from what is sensed.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct FlightData {
    /// Baro-corrected altitude, feet.
    pub altitude_ft: Option<f64>,
    /// True airspeed, knots.
    pub tas_kt: Option<f64>,
    /// Density altitude, feet.
    pub density_alt_ft: Option<f64>,
    /// Rate of change of airspeed, knots per second.
    pub accel_kt_s: f64,
    /// Magnetic ground track, degrees.
    pub track_deg: Option<f64>,
    /// Wind.
    pub wind: Option<Wind>,
    /// Magnetic variation, degrees, east positive.
    pub variation_deg: f64,
    /// Height above the terrain in the database, feet.
    pub above_ground_ft: Option<f64>,
    /// The last fix the satellites gave. It stays while they give none, so that a map still
    /// has a place to show.
    pub last_fix: Option<GpsFix>,
    /// Least and greatest normal acceleration recorded, g.
    pub g_extremes: Option<[f64; 2]>,
    last_ias_kt: Option<f64>,
}

/// Altitude an altimeter set to `inhg` shows at the pressure altitude `pressure_ft`.
#[must_use]
pub fn indicated_altitude_ft(pressure_ft: f64, inhg: f64) -> f64 {
    pressure_ft + 145_366.45 * (1.0 - pow(super::selections::STANDARD_INHG / inhg, 0.190_284))
}

/// Altimeter setting that shows `indicated_ft` at the pressure altitude `pressure_ft`.
#[must_use]
pub fn altimeter_for(pressure_ft: f64, indicated_ft: f64) -> f64 {
    let ratio = 1.0 - (indicated_ft - pressure_ft) / 145_366.45;
    super::selections::STANDARD_INHG / pow(ratio.max(0.5), 1.0 / 0.190_284)
}

/// Temperature of the standard atmosphere at a pressure altitude, Celsius.
fn standard_c(pressure_ft: f64) -> f64 {
    15.0 - 0.001_981_2 * pressure_ft
}

/// Air density as a fraction of the sea-level standard.
fn density_ratio(pressure_ft: f64, oat_c: f64) -> f64 {
    let pressure = pow((1.0 - 6.875_59e-6 * pressure_ft).max(0.05), 5.255_88);
    pressure * 288.15 / (oat_c + 273.15).max(150.0)
}

fn true_airspeed_kt(air: &AirData) -> f64 {
    let oat = air.oat_c.unwrap_or_else(|| standard_c(air.pressure_alt_ft));
    air.ias_kt / sqrt(density_ratio(air.pressure_alt_ft, oat))
}

/// Share of a step of `dt_s` a filter of time constant `tau_s` takes.
pub(crate) fn blend(dt_s: f64, tau_s: f64) -> f64 {
    1.0 - exp(-dt_s.max(0.0) / tau_s)
}

impl FlightData {
    /// Airspeed expected in six seconds, knots, less the airspeed now.
    #[must_use]
    pub fn airspeed_trend_kt(&self) -> f64 {
        self.accel_kt_s * TREND_S
    }

    pub(super) fn step(&mut self, sensed: &Sensed, baro_inhg: f64, dt_s: f64) {
        let air = sensed.air;
        self.last_fix = sensed.gps.or(self.last_fix);
        self.altitude_ft = air.map(|a| indicated_altitude_ft(a.pressure_alt_ft, baro_inhg));
        self.tas_kt = air.as_ref().map(true_airspeed_kt);
        self.density_alt_ft = air.and_then(|a| {
            let ratio = density_ratio(a.pressure_alt_ft, a.oat_c?);
            Some(145_442.16 * (1.0 - pow(ratio, 0.234_969)))
        });
        self.track_deg = sensed
            .gps
            .map(|fix| wrap_360(fix.track_deg - self.variation_deg));
        self.step_trend(air.map(|a| a.ias_kt), dt_s);
        self.step_wind(sensed, dt_s);
        if let Some(attitude) = sensed.attitude {
            let g = attitude.normal_g;
            let [least, most] = self.g_extremes.unwrap_or([g, g]);
            self.g_extremes = Some([least.min(g), most.max(g)]);
        }
    }

    fn step_trend(&mut self, ias_kt: Option<f64>, dt_s: f64) {
        if let (Some(now), Some(before)) = (ias_kt, self.last_ias_kt)
            && dt_s > 0.0
        {
            let rate = (now - before) / dt_s;
            self.accel_kt_s += (rate - self.accel_kt_s) * blend(dt_s, TREND_TAU_S);
        } else {
            self.accel_kt_s = 0.0;
        }
        self.last_ias_kt = ias_kt;
    }

    /// The wind is the ground velocity less the air velocity.
    fn step_wind(&mut self, sensed: &Sensed, dt_s: f64) {
        let heading = sensed.attitude.and_then(|a| a.heading_deg);
        let (Some(tas), Some(heading), Some(fix)) = (self.tas_kt, heading, sensed.gps) else {
            self.wind = None;
            return;
        };
        if tas < WIND_MIN_TAS_KT || sensed.on_ground {
            self.wind = None;
            return;
        }
        let heading = (heading + self.variation_deg).to_radians();
        let track = fix.track_deg.to_radians();
        let north = fix.ground_speed_kt * cos(track) - tas * cos(heading);
        let east = fix.ground_speed_kt * sin(track) - tas * sin(heading);
        let share = blend(dt_s, WIND_TAU_S);
        self.wind = Some(match self.wind {
            None => Wind {
                toward_north_kt: north,
                toward_east_kt: east,
            },
            Some(was) => Wind {
                toward_north_kt: was.toward_north_kt + (north - was.toward_north_kt) * share,
                toward_east_kt: was.toward_east_kt + (east - was.toward_east_kt) * share,
            },
        });
    }

    /// Drift of the aircraft: its track less its heading, degrees, right positive.
    #[must_use]
    pub fn drift_deg(&self, heading_deg: f64) -> Option<f64> {
        self.track_deg.map(|track| wrap_180(track - heading_deg))
    }

    /// Forgets the recorded accelerations.
    pub fn reset_g(&mut self) {
        self.g_extremes = None;
    }
}
