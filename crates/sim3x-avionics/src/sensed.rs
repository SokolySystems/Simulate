//! What the aircraft's sensors and receivers give the avionics.
//!
//! Every reading is optional: a unit that has failed, is still aligning or is not fitted
//! gives nothing, and the display then flags the instrument instead of showing a number.
//! A reading too old or out of any sensor's range counts as none.

use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::earth::LatLon;

mod data_link;
mod faults;
pub mod units;
mod validity;
mod weather;

pub use data_link::{DataLink, GroundStation, ReceiverState, Traffic, TrafficService};
pub use faults::{Fault, FaultKind, Unit};
pub use validity::Ages;
pub use weather::{
    Advisory, AdvisoryKind, AirmetKind, Aloft, AloftStation, Forecast, Intensity, Metar, Notam,
    Observed, PilotReport, RadarLoop, Reported, SkyCover, Weather, WeatherGrid, WeatherProduct,
    WeatherSlice,
};

/// Cylinders the engine monitor reads.
pub const CYLINDERS: usize = 4;

/// The air data computer's readings.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct AirData {
    /// Indicated airspeed, knots.
    pub ias_kt: f64,
    /// Pressure altitude, feet.
    pub pressure_alt_ft: f64,
    /// Vertical speed, feet per minute.
    pub vs_fpm: f64,
    /// Outside air temperature, Celsius, from its probe.
    pub oat_c: Option<f64>,
    /// Angle of attack as a fraction of the calibrated stall angle, from its probe.
    pub aoa: Option<f64>,
}

/// The attitude and heading reference's readings.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Attitude {
    /// Pitch, degrees, nose up positive.
    pub pitch_deg: f64,
    /// Bank, degrees, right wing down positive.
    pub roll_deg: f64,
    /// Magnetic heading, degrees, while the magnetometer is valid.
    pub heading_deg: Option<f64>,
    /// The heading is valid, yet it may be outside the reference's own accuracy.
    pub heading_doubtful: bool,
    /// Rate of turn, degrees per second, right positive.
    pub turn_rate_dps: f64,
    /// Lateral acceleration, g, positive when the ball is displaced to the left.
    pub lateral_g: f64,
    /// Normal acceleration, g, one in level flight.
    pub normal_g: f64,
}

/// A satellite the receiver tracks.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Satellite {
    /// Its pseudo-random noise number.
    pub prn: u8,
    /// Elevation above the horizon, degrees.
    pub elevation_deg: f32,
    /// True azimuth, degrees.
    pub azimuth_deg: f32,
    /// Signal strength, zero to one.
    pub signal: f32,
    /// It is part of the solution.
    pub used: bool,
}

/// The satellite navigation receiver's solution.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct GpsFix {
    /// Position.
    pub at: LatLon,
    /// Geometric altitude above mean sea level, feet.
    pub altitude_ft: f64,
    /// Ground speed, knots.
    pub ground_speed_kt: f64,
    /// True ground track, degrees.
    pub track_deg: f64,
    /// Vertical velocity, feet per minute.
    pub vertical_fpm: f64,
    /// Estimated horizontal position error, feet.
    pub accuracy_ft: f64,
    /// Wide-area corrections are in use.
    pub augmented: bool,
}

/// The engine and airframe sensors.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct EngineSensors {
    /// Crankshaft speed, revolutions per minute.
    pub rpm: Option<f64>,
    /// Manifold pressure, inches of mercury.
    pub manifold_inhg: Option<f64>,
    /// Fuel flow, gallons per hour.
    pub fuel_flow_gph: Option<f64>,
    /// Fuel pressure, pounds per square inch.
    pub fuel_psi: Option<f64>,
    /// Oil pressure, pounds per square inch.
    pub oil_psi: Option<f64>,
    /// Oil temperature, Fahrenheit.
    pub oil_f: Option<f64>,
    /// Cylinder head temperatures, Fahrenheit.
    pub cht_f: [Option<f64>; CYLINDERS],
    /// Exhaust gas temperatures, Fahrenheit.
    pub egt_f: [Option<f64>; CYLINDERS],
    /// Usable fuel in the left tank, gallons.
    pub fuel_left_gal: Option<f64>,
    /// Usable fuel in the right tank, gallons.
    pub fuel_right_gal: Option<f64>,
    /// Main bus voltage.
    pub volts: Option<f64>,
    /// Alternator load, amperes.
    pub amps: Option<f64>,
    /// Trailing-edge flap angle, degrees.
    pub flaps_deg: Option<f64>,
    /// Elevator trim, minus one full nose down to one full nose up.
    pub pitch_trim: Option<f64>,
}

/// What a navigation receiver makes of the station it is tuned to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavSignal {
    /// The frequency it is tuned to, kilohertz.
    pub khz: u32,
    /// The station's decoded identifier.
    pub ident: String,
    /// The guidance it gives.
    pub guidance: NavGuidance,
    /// Distance to a co-located distance measuring station, nautical miles.
    pub dme_nm: Option<f64>,
}

/// The guidance of a navigation signal.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum NavGuidance {
    /// An omnidirectional range.
    Vor {
        /// The magnetic radial the aircraft is on, degrees.
        radial_deg: f64,
    },
    /// A localizer.
    Localizer {
        /// Published magnetic inbound course, degrees.
        course_deg: f64,
        /// The beam lies this many degrees to the right of the aircraft.
        right_deg: f64,
        /// The glide slope lies this many degrees above the aircraft, if it transmits.
        up_deg: Option<f64>,
    },
}

/// The buttons on the yoke that are wired to the servos, past the display.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Yoke {
    /// The autopilot disconnect button is held: the servos are free.
    pub disconnect: bool,
    /// Where the electric trim switch is held: 1 nose up, -1 nose down, 0 let go.
    pub trim: i8,
}

/// The autopilot servos' state.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Servos {
    /// The servos are fitted, powered and able to engage.
    pub available: bool,
    /// The pilot is holding the disconnect button.
    pub disconnect_held: bool,
    /// Steady effort of the pitch servo as a fraction of its limit, nose up positive.
    pub pitch_effort: f64,
    /// The pilot is working the electric trim switch.
    pub trim_switch: bool,
    /// The pitch trim has failed.
    pub trim_failed: bool,
}

/// What the independent standby instrument measures.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Standby {
    /// Its air data.
    pub air: Option<AirData>,
    /// Its attitude and heading.
    pub attitude: Option<Attitude>,
}

/// Everything the sensors gave at one moment.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Sensed {
    /// Seconds since the avionics were powered.
    pub uptime_s: f64,
    /// Coordinated universal time, seconds since 1970, once the receiver knows it.
    pub utc_s: Option<f64>,
    /// Air data.
    pub air: Option<AirData>,
    /// Attitude and heading.
    pub attitude: Option<Attitude>,
    /// While the attitude reference is finding its level: the share of that it has done, zero
    /// to one. An attitude it gives meanwhile is usable, but to be checked against the
    /// standby's; until it first knows its level it gives none.
    pub aligning: Option<f64>,
    /// The independent standby instrument.
    pub standby: Option<Standby>,
    /// Satellite navigation.
    pub gps: Option<GpsFix>,
    /// The satellites in view.
    pub satellites: Vec<Satellite>,
    /// Engine and airframe.
    pub engine: EngineSensors,
    /// The two navigation receivers.
    pub nav: [Option<NavSignal>; 2],
    /// A communication radio is receiving.
    pub com_receiving: [bool; 2],
    /// A communication radio is transmitting.
    pub com_transmitting: [bool; 2],
    /// The data link receiver.
    pub data_link: DataLink,
    /// Traffic, absent when no receiver is working.
    pub traffic: Option<Vec<Traffic>>,
    /// Data-link weather, absent when none is received.
    pub weather: Option<Weather>,
    /// The aircraft's weight is on its wheels.
    pub on_ground: bool,
    /// What the radio units report of themselves.
    pub units: units::RadioUnits,
    /// The marker beacon being received: 0 outer, 1 middle, 2 inner.
    pub marker: Option<u8>,
    /// The autopilot servos.
    pub servos: Servos,
    /// The dimmer of the cockpit's lights, zero to one, where it is wired to the displays.
    pub light_bus: Option<f32>,
    /// The light that falls on the bezel, lux.
    pub cockpit_lux: Option<f32>,
    /// What the units report about themselves.
    pub faults: Vec<Fault>,
    /// Nothing here comes from an aircraft: the display is being demonstrated.
    pub demonstration: bool,
    /// How long ago all this was measured.
    pub ages: Ages,
}
