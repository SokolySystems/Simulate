//! What is entered on a keypad.

use sim3x_avionics::command::TunerId;
use sim3x_avionics::navdata::{NavPoint, PointKind, ProcedureKind};
use sim3x_avionics::suite::radios::Band;

use super::super::planning::Worked;

/// What a number typed on a keypad is for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum NumberFor {
    FuelRemaining,
    FuelUsed,
    ActualFuel,
    Station(usize),
    /// The fuel to plan the load with.
    LoadedFuel,
    ProximityRadius(usize),
    TrackEvery,
    VectorLength,
    LimitAt(usize),
    VnavAltitude,
    VnavRate,
    VnavBefore,
    ArrivalAlarm,
    WaypointDistance,
    TransitionDistance,
    TankInterval,
    TankFuel,
    FlowAdjustment,
    DirectCourse,
    PlanFuel,
    PlanSpeed,
    /// The shortest runway of an airport among the nearest.
    RunwayLength,
}

/// What a waypoint found on a keypad is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PointFor {
    /// Flying direct to it.
    Direct,
    /// Putting it before a point of the plan.
    Insert(usize),
    /// Looking at it.
    Look,
    /// Tuning a radio to one of its frequencies.
    Tune(TunerId),
    /// Putting a proximity circle around it.
    Proximity,
    /// Telling the satellite receiver that the aircraft is there.
    Location,
    /// Its procedures of a kind.
    Procedures(ProcedureKind),
}

impl PointFor {
    /// Whether `point` will do for it.
    pub(crate) fn takes(self, point: &NavPoint) -> bool {
        !matches!(self, Self::Procedures(_)) || point.kind == PointKind::Airport
    }
}

/// What a latitude and a longitude are typed for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PlaceFor {
    /// Flying direct to it.
    Direct,
    /// Moving a stored waypoint there.
    User(Box<str>),
}

/// What a text typed on a keypad is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TextFor {
    FlightId,
    /// The name of a frequency of the crew's own.
    FrequencyName(usize),
    PlanName,
    UserName(Box<str>),
    TrackName(usize),
    SearchName(PointFor),
    SearchCity(PointFor),
    Airway(usize),
}

/// What is being entered.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Entry {
    Heading,
    Altitude,
    Baro,
    Course,
    /// The course held through the active waypoint.
    Obs,
    Minimums,
    Code,
    Frequency(TunerId),
    /// A frequency of the crew's own.
    OwnFrequency(usize, Band),
    Number(NumberFor),
    Point(PointFor),
    Text(TextFor),
    Place(PlaceFor),
    /// The altitude of a stored waypoint.
    UserAltitude(Box<str>),
}

/// A key of a keypad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyCap {
    Type(char),
    Backspace,
    /// Changes the sign.
    Sign,
    /// Moves the cursor of a place by figures.
    Cursor(i32),
    /// Turns the figure under the cursor of a place.
    Spin(i32),
    Enter,
    /// Enters a frequency and puts it into use.
    Transfer,
    /// Enters a code and identifies.
    EnterIdent,
}

/// A keypad and what has been typed on it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pad {
    pub(crate) entry: Entry,
    pub(crate) typed: String,
    /// The character the next one replaces, counted from the first.
    pub(crate) cursor: usize,
    /// What is shown is the present value: the first key replaces it.
    pub(crate) fresh: bool,
    /// The flight plan a value of a plan is typed for.
    pub(crate) worked: Worked,
}
