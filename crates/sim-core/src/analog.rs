//! Signals shared by physical attitude, turn and radio navigation instruments.
//! Each receiver can drive several heads. Missing information raises only the
//! warning flags associated with that signal.

/// Optional engine instruments and clock.
pub mod auxiliary;

/// The ambiguity indication for the selected course.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sense {
    /// No directional information, including the zone abeam a VOR.
    #[default]
    Off,
    /// The selected course leads to the station.
    To,
    /// The selected course leads from the station.
    From,
    /// A localizer has no VOR ambiguity indication.
    Localizer,
}

/// Input source advertised on a radio head.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tuning {
    /// The receiver is off.
    #[default]
    Off,
    /// Active radio frequency in kHz.
    Vhf(u32),
    /// Explicitly simulated approach to the selected runway.
    Runway,
}

/// One receiver's output. Course is magnetic. Deviations are fractions
/// of full scale in the direction of needle movement.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Receiver {
    /// Setting retained across reception loss.
    pub tuning: Tuning,
    /// Identified station or runway, zero-padded ASCII. Blank in a signal outage.
    pub ident: [u8; 4],
    /// Whether the tuning and course controls address this receiver.
    pub selected: bool,
    /// Selected course in radians, available even without a signal.
    pub course_rad: f32,
    /// Positive right, absent if the lateral signal is invalid.
    pub right: Option<f32>,
    /// Positive up, absent if the glide slope is missing or invalid.
    pub up: Option<f32>,
    /// Direction of the station along the selected course.
    pub sense: Sense,
}

/// What an automatic direction finder has tuned and found.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DirectionFinder {
    /// Frequency in kHz.
    pub khz: u32,
    /// Whether the tuning controls address this set.
    pub selected: bool,
    /// Identified beacon, zero-padded ASCII. Blank in a signal outage.
    pub ident: [u8; 4],
    /// Direction of the beacon clockwise from the nose in radians.
    pub bearing_rad: Option<f32>,
}

/// What a distance measuring set has found.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Distance {
    /// Slant range to the station, metres.
    pub slant_m: f32,
    /// Rate at which it shrinks, metres per second.
    pub closing_m_s: f32,
}

/// The lamps of a marker beacon receiver, lit in time with the tone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MarkerLamps {
    /// Blue: the outer marker.
    pub outer: bool,
    /// Amber: the middle marker.
    pub middle: bool,
    /// White: the inner marker.
    pub inner: bool,
}

/// Position of a transponder's function switch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransponderMode {
    /// Without power.
    #[default]
    Off,
    /// Warm, and silent.
    Standby,
    /// Answers radars with its code.
    On,
    /// Answers them with its code and the pressure altitude.
    Altitude,
}

/// What a transponder's head shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TransponderHead {
    /// Position of the function switch.
    pub mode: TransponderMode,
    /// Whether the tuning controls address this set.
    pub selected: bool,
    /// The four digits it answers with, each from 0 to 7.
    pub code: [u8; 4],
    /// Pressure altitude it reports, in hundreds of feet.
    pub flight_level: Option<i16>,
    /// The lamp of a set that is just answering a radar.
    pub replying: bool,
    /// Whether the identification pulse goes along with the replies.
    pub identifying: bool,
}

/// What an aircraft senses of itself and the air and ground around it, for the
/// gauges that no gyro or radio drives. An absent reading shows as a parked
/// hand or a flag.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Airframe {
    /// Height over the ground or sea below that the radio altimeter tracks, metres.
    pub radar_height_m: Option<f32>,
    /// Angle between the air met and the aircraft's datum, radians, nose up.
    pub incidence_rad: Option<f32>,
    /// Temperature of the still air outside, degrees Celsius.
    pub air_temperature_c: Option<f32>,
    /// Trailing-edge flap deflection, degrees.
    pub flap_deg: Option<f32>,
    /// Landing gear extension from 0 (up) to 1 (down and locked).
    pub gear_extension: Option<f32>,
}

/// Indications as sampled for an instrument panel, independent of the
/// arrangement of its instruments or the graphics backend.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Panel {
    /// Bank right and nose up, radians.
    pub attitude_rad: Option<[f32; 2]>,
    /// Magnetic heading in radians clockwise from north.
    pub magnetic_rad: Option<f32>,
    /// Physical card angle behind a heading warning, independent of signal validity.
    pub held_heading_rad: Option<f32>,
    /// Optional physical presentation of the fitted radio needles and shutters.
    pub travel: Option<auxiliary::Travel>,
    /// East-positive variation from the heading sensor's magnetic model.
    pub variation_rad: Option<f32>,
    /// Turn coordinator input, radians per second, positive right.
    pub coordinator_rad_s: Option<f32>,
    /// The rate gyro has lost supply or speed, even if its rotor is still coasting.
    pub turn_flag: bool,
    /// Lateral specific force in metres per second squared, positive right.
    pub lateral_m_s2: Option<f32>,
    /// Selected magnetic heading in radians.
    pub bug_rad: Option<f32>,
    /// Independent NAV1 and NAV2 channels in that order.
    pub receivers: [Receiver; 2],
    /// The direction finder.
    pub adf: DirectionFinder,
    /// Distance to the station that the measuring set follows.
    pub dme: Option<Distance>,
    /// Marker beacon lamps.
    pub markers: MarkerLamps,
    /// The transponder.
    pub transponder: TransponderHead,
    /// Readings of the airframe, the air and the ground.
    pub airframe: Airframe,
}
