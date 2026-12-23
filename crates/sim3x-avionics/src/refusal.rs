//! Why the avionics did not do what a pilot asked.

use serde::{Deserialize, Serialize};

/// The reason a command was refused. A refused command has changed nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Refusal {
    /// The director cannot fly without attitude, airspeed and altitude.
    AttitudeOrAirDataInvalid,
    /// The servos are not powered, or the disconnect button is held.
    ServosUnavailable,
    /// The servos are still testing themselves.
    PreflightTest,
    /// The aircraft has no yaw damper.
    NoYawDamper,
    /// The key does nothing while the autopilot is engaged.
    KeyInhibited,
    /// The active mode holds nothing the control could change.
    NoReference,
    /// There is no guidance from the navigation source to follow.
    NoGuidance,
    /// No descent is planned.
    NoVerticalProfile,
    /// The descent would be stopped by the selected altitude.
    SelectedAltitudeNotBelow,
    /// The aircraft has no such radio.
    NoSuchRadio,
    /// The radio does not cover the frequency, or it is not one of its channels.
    FrequencyOutOfRange,
    /// The code is not four digits from 0 to 7.
    CodeOutOfRange,
    /// The satellite receiver has no position.
    NoPosition,
    /// The plan has no such waypoint.
    NoSuchWaypoint,
    /// The airway does not join the waypoints.
    AirwayNotJoined,
    /// The database does not have the procedure.
    NoSuchProcedure,
    /// The procedure has no leg that can be flown.
    ProcedureNotFlyable,
    /// No approach is loaded.
    NoApproach,
    /// The loaded approach has no final course.
    NoFinalCourse,
    /// The loaded approach has no missed approach.
    NoMissedApproach,
    /// The memory of flight plans is full.
    MemoryFull,
    /// The memory has no such flight plan.
    NoSuchPlan,
    /// The value is not a number the control can take.
    ValueOutOfRange,
    /// The sensor the value is taken from gives nothing.
    NothingMeasured,
    /// There is no such item.
    NoSuchItem,
}

impl Refusal {
    /// What the crew is told; nothing when the control is simply dead at the moment.
    #[must_use]
    pub const fn message(self) -> Option<&'static str> {
        Some(match self {
            Self::KeyInhibited | Self::NoReference | Self::NothingMeasured | Self::NoSuchItem => {
                return None;
            }
            Self::AttitudeOrAirDataInvalid => "Attitude or air data invalid",
            Self::ServosUnavailable => "Autopilot servos not available",
            Self::PreflightTest => "Autopilot preflight test in progress",
            Self::NoYawDamper => "Yaw damper not installed",
            Self::NoGuidance => "No valid navigation signal",
            Self::NoVerticalProfile => "No vertical profile",
            Self::SelectedAltitudeNotBelow => "Selected altitude is not below",
            Self::NoSuchRadio => "No such radio",
            Self::FrequencyOutOfRange => "Frequency out of range",
            Self::CodeOutOfRange => "Invalid transponder code",
            Self::NoPosition => "No GPS position",
            Self::NoSuchWaypoint => "No such waypoint",
            Self::AirwayNotJoined => "Airway does not join those waypoints",
            Self::NoSuchProcedure => "Procedure is not in the database",
            Self::ProcedureNotFlyable => "Procedure has no flyable legs",
            Self::NoApproach => "No approach is loaded",
            Self::NoFinalCourse => "The approach has no final course",
            Self::NoMissedApproach => "No missed approach is loaded",
            Self::MemoryFull => "Flight plan memory is full",
            Self::NoSuchPlan => "No such flight plan",
            Self::ValueOutOfRange => "Value out of range",
        })
    }
}
