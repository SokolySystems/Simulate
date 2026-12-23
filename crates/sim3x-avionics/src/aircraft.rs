//! The aircraft the display is configured for: its speeds, its engine limits, what its
//! autopilot may do, how it is loaded, and its checklists.

use alloc::string::String;
use alloc::vec::Vec;

mod c172s;

pub use c172s::c172s;

use serde::{Deserialize, Serialize};

/// The airspeeds painted on the tape, knots.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpeedMarks {
    /// Stall with full flaps: the white range starts.
    pub stall_flaps_kt: f64,
    /// Stall clean: the green range starts.
    pub stall_clean_kt: f64,
    /// Full flaps may be out below this: the white range ends.
    pub full_flaps_kt: f64,
    /// The first notch of flaps may be out below this.
    pub first_flaps_kt: f64,
    /// Greatest speed in rough air: the green range ends and the yellow starts.
    pub rough_air_kt: f64,
    /// Never exceed.
    pub never_exceed_kt: f64,
}

/// A reference speed flagged beside the tape.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpeedFlag {
    /// The letter on the flag.
    pub letter: char,
    /// The speed, knots.
    pub kt: f64,
}

/// A band of a gauge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BandKind {
    /// Normal operation.
    Normal,
    /// Allowed with care.
    Caution,
    /// Outside the limits.
    Warning,
    /// Neither good nor bad.
    Plain,
}

/// A range of a gauge's scale.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ScaleBand {
    /// Where it starts.
    pub from: f64,
    /// Where it ends.
    pub to: f64,
    /// What it means.
    pub kind: BandKind,
}

/// A gauge: its scale and its ranges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Gauge {
    /// The low end of the scale.
    pub low: f64,
    /// The high end of the scale.
    pub high: f64,
    /// The ranges, in order. A value in none of them is unmarked.
    pub bands: Vec<ScaleBand>,
}

impl Gauge {
    /// What a reading of `value` means.
    #[must_use]
    pub fn judge(&self, value: f64) -> BandKind {
        self.bands
            .iter()
            .find(|band| (band.from..=band.to).contains(&value))
            .map_or_else(|| self.beyond(value), |band| band.kind)
    }

    /// A reading off the end of the scale means what the end means.
    fn beyond(&self, value: f64) -> BandKind {
        let end = if value > self.high {
            self.bands.last().filter(|band| band.to >= self.high)
        } else if value < self.low {
            self.bands.first().filter(|band| band.from <= self.low)
        } else {
            None
        };
        end.map_or(BandKind::Plain, |band| band.kind)
    }

    /// Where `value` lies on the scale, zero to one.
    #[must_use]
    pub fn fraction(&self, value: f64) -> f64 {
        ((value - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
    }
}

/// The engine's gauges.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EngineLimits {
    /// Rated power, horsepower.
    pub rated_hp: f64,
    /// Speed rated power is made at, revolutions per minute.
    pub rated_rpm: f64,
    /// Manifold pressure.
    pub manifold: Gauge,
    /// Speed.
    pub rpm: Gauge,
    /// Fuel flow.
    pub fuel_flow: Gauge,
    /// Oil pressure.
    pub oil_pressure: Gauge,
    /// Oil temperature.
    pub oil_temperature: Gauge,
    /// Cylinder head temperature.
    pub cht: Gauge,
    /// Exhaust gas temperature.
    pub egt: Gauge,
    /// Fuel pressure.
    pub fuel_pressure: Gauge,
    /// Quantity in each tank.
    pub fuel: Gauge,
    /// Bus voltage.
    pub volts: Gauge,
    /// Alternator load.
    pub amps: Gauge,
}

/// What the autopilot may do.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AutopilotLimits {
    /// Slowest and fastest airspeed it flies at, knots.
    pub speed_kt: [f64; 2],
    /// Least and greatest pitch it commands, degrees.
    pub pitch_deg: [f64; 2],
    /// Greatest bank it commands, degrees.
    pub bank_deg: f64,
    /// Pitch of the takeoff and go-around modes, degrees.
    pub takeoff_pitch_deg: f64,
    /// Speed of the best rate of climb, knots.
    pub climb_kt: f64,
    /// A yaw damper is fitted.
    pub yaw_damper: bool,
    /// Bank protection starts pushing at the first and lets go at the second, degrees.
    pub protected_bank_deg: [f64; 2],
    /// Pitch protection keeps between these, degrees.
    pub protected_pitch_deg: [f64; 2],
    /// Speed protection keeps between these, knots.
    pub protected_speed_kt: [f64; 2],
}

/// What a loading station holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StationKind {
    /// People.
    Seats,
    /// Baggage.
    Baggage,
    /// Usable fuel.
    Fuel,
}

/// A place the aircraft is loaded at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Station {
    /// Its name.
    pub name: String,
    /// What it holds.
    pub kind: StationKind,
    /// Its arm aft of the datum, inches.
    pub arm_in: f64,
    /// The most it holds, pounds.
    pub max_lb: f64,
}

/// How the aircraft is loaded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MassLayout {
    /// Basic empty weight, pounds.
    pub empty_lb: f64,
    /// Arm of the empty aircraft, inches.
    pub empty_arm_in: f64,
    /// Its stations.
    pub stations: Vec<Station>,
    /// Greatest weight on the ramp, pounds.
    pub max_ramp_lb: f64,
    /// Greatest weight at takeoff, pounds.
    pub max_takeoff_lb: f64,
    /// Greatest weight at landing, pounds.
    pub max_landing_lb: f64,
    /// Outline of the envelope: arm in inches, weight in pounds.
    pub envelope: Vec<[f64; 2]>,
}

/// An item of a checklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckItem {
    /// What to check.
    pub challenge: String,
    /// What it should be; empty for a note.
    pub response: String,
}

/// A checklist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checklist {
    /// The group it belongs to.
    pub group: String,
    /// Its title.
    pub title: String,
    /// Its items.
    pub items: Vec<CheckItem>,
}

/// The aircraft the display is configured for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Aircraft {
    /// Registration.
    pub registration: String,
    /// Type.
    pub type_name: String,
    /// The airspeeds painted on the tape.
    pub speeds: SpeedMarks,
    /// The reference speeds flagged beside it.
    pub flags: Vec<SpeedFlag>,
    /// Speed of the best glide, knots.
    pub glide_kt: f64,
    /// Distance flown for each foot lost at that speed, feet.
    pub glide_ratio: f64,
    /// The engine's gauges.
    pub engine: EngineLimits,
    /// Usable fuel with full tanks, gallons.
    pub fuel_capacity_gal: f64,
    /// Usable fuel filled to the tabs, gallons.
    pub fuel_tabs_gal: f64,
    /// Weight of a gallon of fuel, pounds.
    pub fuel_lb_per_gal: f64,
    /// Navigation receivers fitted.
    pub nav_receivers: u8,
    /// What its autopilot may do.
    pub autopilot: AutopilotLimits,
    /// How it is loaded.
    pub mass: MassLayout,
    /// Its checklists.
    pub checklists: Vec<Checklist>,
}
