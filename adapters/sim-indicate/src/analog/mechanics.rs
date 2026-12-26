//! Motion in the plane of the face. A tilted rate gyro also responds to
//! roll during entry into a turn. The slip ball responds to force alone.

use core::f32::consts::{FRAC_PI_2, PI, TAU};

use super::{Input, law};
use crate::{AircraftState, GaugeState, Sig};
use serde::Deserialize;
use sim_core::analog::{Airframe, Panel, Receiver, Sense};

/// Where the pointer of a direction finder rests without a bearing.
const PARKED_RAD: f32 = FRAC_PI_2;

/// Apply the physical gyro and tube response to resolved Indicate samples.
/// A zero time step settles a new aircraft or a time jump immediately.
#[must_use]
pub fn gyros(state: &GaugeState, flight: Option<&AircraftState>, prev: Panel, dt_s: f64) -> Panel {
    let data = &state.data;
    let shown = |s: Sig<f32>| (s.status.shows_value() && s.value.is_finite()).then_some(s.value);
    let attitude_rad = shown(data.roll_rad)
        .zip(shown(data.pitch_rad))
        .map(|(r, p)| [r, p]);
    let roll_rate = flight
        .and_then(|s| s.attitude.data)
        .map(|a| {
            let [p, _, _] = a.rates_rps;
            p
        })
        .filter(|p| p.is_finite());
    let turn = shown(data.yaw_rate_rps).zip(roll_rate).map(|(yaw, roll)| {
        // A 30 degree cant gives tan(30) units of roll response per unit of yaw.
        (yaw + 0.577_350_26 * roll).clamp(-6_f32.to_radians(), 6_f32.to_radians())
    });
    Panel {
        attitude_rad,
        magnetic_rad: shown(data.heading.magnetic_heading_rad()),
        variation_rad: flight
            .and_then(|s| s.variation.data)
            .map(|v| v.east_positive_rad),
        coordinator_rad_s: damp(prev.coordinator_rad_s, turn, dt_s, 0.38),
        lateral_m_s2: damp(prev.lateral_m_s2, shown(data.slip_lat_mps2), dt_s, 0.25),
        ..Panel::default()
    }
}

/// The needles of an airframe's own gauges follow their readings with a lag.
/// Lamps and shutters do not.
#[must_use]
pub fn airframe(now: Airframe, prev: Airframe, dt_s: f64) -> Airframe {
    Airframe {
        radar_height_m: damp(prev.radar_height_m, now.radar_height_m, dt_s, 0.10),
        incidence_rad: damp(prev.incidence_rad, now.incidence_rad, dt_s, 0.40),
        air_temperature_c: damp(prev.air_temperature_c, now.air_temperature_c, dt_s, 5.0),
        flap_deg: damp(prev.flap_deg, now.flap_deg, dt_s, 0.30),
        ..now
    }
}

/// The pointer of a direction finder after its servo has followed the received bearing for
/// `dt_s`. It turns the short way, and starts from the bearing itself after a loss or a jump
/// in time.
#[must_use]
pub fn bearing_pointer(now: Option<f32>, prev: Option<f32>, dt_s: f64) -> Option<f32> {
    let to = now?;
    let from = prev.map(|at| to + signed_angle(at - to));
    damp(from, now, dt_s, 0.5).map(|at| at.rem_euclid(TAU))
}

/// `angle` as the turn of at most half a circle that it stands for, radians.
fn signed_angle(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

fn damp(prev: Option<f32>, now: Option<f32>, dt: f64, time: f64) -> Option<f32> {
    match (prev, now) {
        (Some(a), Some(b)) if dt > 0.0 => Some(b + (a - b) * (-dt / time).exp() as f32),
        _ => now,
    }
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
pub(super) enum Drive {
    Fixed,
    Horizon,
    Bank,
    Turn,
    Ball,
    AttitudeFlag,
    TurnFlag,
    Heading,
    Obs,
    Bug,
    Course,
    CourseBar,
    CourseTo,
    CourseFrom,
    Lateral,
    Glide,
    GlideBugs,
    To,
    From,
    NavFlag,
    GlideFlag,
    HeadingFlag,
    /// Pointer of a direction finder.
    Bearing,
    OuterMarker,
    MiddleMarker,
    InnerMarker,
    /// A gauge of the airframe itself, which no exported plate has.
    #[serde(skip)]
    Gauge(Gauge),
}

/// What moves a gauge of the airframe itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Gauge {
    /// Hand of a radar altimeter, out of sight above its scale.
    RadarHeight,
    /// Shutter over the OFF label of a radar altimeter that reads.
    RadarShutter,
    Incidence,
    AirTemperature,
    Flaps,
    GearDown,
    GearMoving,
    GearUp,
}

/// A mechanical connection established when a plane is composed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    drive: Drive,
    input: Input,
    radius_um: u32,
}

/// Rotation about the spindle, followed by travel along the rotated axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    /// Clockwise angle from twelve o'clock in radians.
    pub rotation_rad: f32,
    /// Travel right along the plate, metres.
    pub right_m: f32,
    /// Travel down along the plate, metres.
    pub down_m: f32,
}

impl Link {
    pub(super) fn new(drive: Drive, input: Input, radius: f32) -> Self {
        Self {
            drive,
            input,
            radius_um: (1e6 * radius).round() as u32,
        }
    }

    /// Place this component, hiding an invalid pointer or a retracted flag.
    #[must_use]
    pub fn pose(self, panel: &Panel) -> Option<Pose> {
        let [one, two] = panel.receivers;
        let radio = match self.input {
            Input::Nav1 => one,
            Input::Nav2 => two,
            Input::None | Input::Adf | Input::Dme | Input::Transponder => Receiver::default(),
        };
        let [turn, right, down] = self.drive.position(panel, radio)?;
        let radius = self.radius_um as f32 * 1e-6;
        Some(Pose {
            rotation_rad: turn,
            right_m: radius * right,
            down_m: radius * down,
        })
    }
}

impl Drive {
    fn position(self, panel: &Panel, radio: Receiver) -> Option<[f32; 3]> {
        let fixed = [0.; 3];
        let angle = |a| [a, 0., 0.];
        let heading = panel.magnetic_rad.unwrap_or_default();
        let course = radio.course_rad - heading;
        let valid = radio.right.is_some();
        // The KI 208A/209A and KI 525A show TO on a usable front
        // course. This is a flag position, independent of the OBS.
        let show_to = valid && matches!(radio.sense, Sense::To | Sense::Localizer);
        let deviation = |v: f32| v.clamp(-1., 1.);
        match self {
            Self::Fixed => Some(fixed),
            Self::Horizon => {
                let [roll, pitch] = panel.attitude_rad.unwrap_or_default();
                Some([-roll, 0., 0.021 * pitch.to_degrees().clamp(-20., 20.)])
            }
            Self::Bank => Some(angle(-panel.attitude_rad?.first().copied()?)),
            Self::Turn => {
                let bank = panel.coordinator_rad_s.unwrap_or_default() * (20. / 3.);
                Some(angle(bank.clamp(-0.62, 0.62)))
            }
            Self::Ball => {
                // Specific force acts opposite apparent gravity. Follow the
                // tube arc, keeping the ball below the level reference.
                let tilt = (-panel.lateral_m_s2? / 9.80665).atan().clamp(-0.32, 0.32);
                Some([0., 1.55 * tilt.sin(), 1.55 * (tilt.cos() - 1.)])
            }
            Self::Heading => Some(angle(-heading)),
            Self::Obs => Some(angle(-radio.course_rad)),
            Self::Bug => Some(angle(panel.bug_rad? - panel.magnetic_rad?)),
            Self::Course => Some(angle(course)),
            Self::CourseBar => Some([course, 0.28 * deviation(radio.right?), 0.]),
            Self::CourseTo => show_to.then_some(angle(course)),
            Self::CourseFrom => (valid && radio.sense == Sense::From).then_some(angle(course)),
            Self::Lateral => Some([0., 0.42 * deviation(radio.right?), 0.]),
            Self::Glide => Some([0., 0., -0.42 * deviation(radio.up?)]),
            Self::GlideBugs => Some([0., 0., -0.30 * deviation(radio.up?)]),
            Self::To => show_to.then_some(fixed),
            Self::From => (valid && radio.sense == Sense::From).then_some(fixed),
            Self::NavFlag => (!valid).then_some(fixed),
            Self::GlideFlag => radio.up.is_none().then_some(fixed),
            Self::HeadingFlag => panel.magnetic_rad.is_none().then_some(fixed),
            Self::AttitudeFlag => panel.attitude_rad.is_none().then_some(fixed),
            Self::TurnFlag => {
                (panel.turn_flag || panel.coordinator_rad_s.is_none()).then_some(fixed)
            }
            Self::Bearing => Some(angle(panel.adf.bearing_rad.unwrap_or(PARKED_RAD))),
            Self::OuterMarker => panel.markers.outer.then_some(fixed),
            Self::MiddleMarker => panel.markers.middle.then_some(fixed),
            Self::InnerMarker => panel.markers.inner.then_some(fixed),
            Self::Gauge(gauge) => gauge.position(&panel.airframe),
        }
    }
}

impl Gauge {
    fn position(self, of: &Airframe) -> Option<[f32; 3]> {
        let hand = |deg: f32| [deg.to_radians(), 0., 0.];
        let gear =
            |shown: fn(f32) -> bool| of.gear_extension.filter(|g| shown(*g)).map(|_| [0.; 3]);
        match self {
            Self::RadarHeight => radar_feet(of).map(|ft| hand(law::RADAR_FT.at(ft))),
            Self::RadarShutter => radar_feet(of).map(|_| [0.; 3]),
            Self::Incidence => Some(hand(law::INCIDENCE_DEG.at(of.incidence_rad?.to_degrees()))),
            Self::AirTemperature => Some(hand(law::AIR_C.at(of.air_temperature_c?))),
            Self::Flaps => {
                let percent = law::FLAP_TRAVEL_PERCENT.at(of.flap_deg?);
                Some(hand(law::FLAP_PERCENT.at(percent)))
            }
            Self::GearDown => gear(|g| g > 0.99),
            Self::GearMoving => gear(|g| (0.01..=0.99).contains(&g)),
            Self::GearUp => gear(|g| g < 0.01),
        }
    }
}

/// What a radar altimeter reads, feet, up to the end of its scale.
fn radar_feet(of: &Airframe) -> Option<f32> {
    let ft = of.radar_height_m? / 0.3048;
    (ft <= law::RADAR_FT.end()).then_some(ft)
}
