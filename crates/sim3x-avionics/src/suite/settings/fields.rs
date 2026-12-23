//! The data fields a bar or a page can show.

use serde::{Deserialize, Serialize};

/// A field about the flight plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlanField {
    /// Bearing to the next waypoint.
    Bearing,
    /// Distance to the next waypoint.
    Distance,
    /// Distance to the destination.
    DistanceToDestination,
    /// Desired track.
    DesiredTrack,
    /// Course that rejoins the leg.
    CourseToSteer,
    /// Time of arrival at the next waypoint.
    ArrivalTime,
    /// Time of arrival at the destination.
    ArrivalAtDestination,
    /// Time to the next waypoint.
    TimeEnroute,
    /// Time to the destination.
    TimeToDestination,
    /// Time to the vertical profile.
    TimeToProfile,
    /// Vertical speed the profile needs.
    RequiredVerticalSpeed,
    /// Safe altitude along the route.
    RouteSafeAltitude,
    /// The next waypoint.
    Waypoint,
    /// Distance off the course.
    CrossTrack,
}

/// A field about how the aircraft flies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlightField {
    /// Height above the ground.
    AboveGround,
    /// Climb gradient, percent.
    ClimbPercent,
    /// Climb gradient, feet per nautical mile.
    ClimbPerMile,
    /// Density altitude.
    DensityAltitude,
    /// Flight level.
    FlightLevel,
    /// Normal acceleration.
    Load,
    /// Geometric altitude.
    GpsAltitude,
    /// Glide ratio.
    GlideRatio,
    /// Ground speed.
    GroundSpeed,
    /// Difference from the standard temperature.
    StandardDeviation,
    /// Mach number.
    Mach,
    /// Outside air temperature.
    AirTemperature,
    /// Ram air temperature.
    RamTemperature,
    /// Ground track.
    Track,
    /// Rate of climb by the satellites.
    VerticalSpeed,
}

/// A field about fuel and time flown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FuelField {
    /// Distance per gallon.
    Economy,
    /// Endurance.
    Endurance,
    /// Fuel over the destination.
    OverDestination,
    /// Time in flight.
    FlightTime,
    /// Fuel flow.
    Flow,
    /// Fuel remaining.
    Remaining,
    /// Fuel used.
    Used,
    /// Time since the tanks were last to be changed.
    TankTimer,
}

/// A field about the place and the time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PlaceField {
    /// Local time.
    Local,
    /// Universal time.
    Universal,
    /// Safe altitude around the aircraft.
    SafeAltitude,
    /// Altimeter setting of the nearest reporting station.
    ReportedAltimeter,
    /// Wind at the nearest reporting station.
    ReportedWind,
    /// Dew point at the nearest reporting station.
    ReportedDewPoint,
    /// Relative humidity at the nearest reporting station.
    ReportedHumidity,
    /// Temperature at the nearest reporting station.
    ReportedTemperature,
    /// Accuracy of the position.
    Accuracy,
    /// When the sun rises here today.
    Sunrise,
    /// When it sets.
    Sunset,
}

/// A data field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataField {
    /// About the flight plan.
    Plan(PlanField),
    /// About how the aircraft flies.
    Flight(FlightField),
    /// About fuel and time flown.
    Fuel(FuelField),
    /// About the place and the time.
    Place(PlaceField),
}

macro_rules! fields {
    ($($group:ident $kind:ident $name:ident $short:literal $long:literal;)*) => {
        impl DataField {
            /// Every field, in the order a list shows them.
            pub const ALL: &'static [Self] = &[$(Self::$group($kind::$name)),*];

            /// The label over the value.
            #[must_use]
            pub const fn label(self) -> &'static str {
                match self { $(Self::$group($kind::$name) => $short),* }
            }

            /// What the field is, in words.
            #[must_use]
            pub const fn title(self) -> &'static str {
                match self { $(Self::$group($kind::$name) => $long),* }
            }
        }
    };
}

fields! {
    Flight FlightField AboveGround "AGL" "Height Above Ground";
    Plan PlanField Bearing "BRG" "Bearing";
    Flight FlightField ClimbPercent "CLG" "Climb Gradient (Percent)";
    Flight FlightField ClimbPerMile "CLM" "Climb Gradient (Alt/NM)";
    Plan PlanField CourseToSteer "CTS" "Course to Steer";
    Flight FlightField DensityAltitude "DA" "Density Altitude";
    Plan PlanField Distance "DIST" "Distance";
    Plan PlanField DistanceToDestination "DISTD" "Distance to Destination";
    Plan PlanField DesiredTrack "DTK" "Desired Track";
    Fuel FuelField Economy "ECO" "Fuel Economy";
    Fuel FuelField Endurance "EDR" "Fuel Endurance";
    Plan PlanField RouteSafeAltitude "ESA" "En Route Safe Altitude";
    Plan PlanField ArrivalTime "ETA" "Time of Arrival";
    Plan PlanField ArrivalAtDestination "ETAD" "Time of Arrival at Destination";
    Plan PlanField TimeEnroute "ETE" "Time En Route";
    Plan PlanField TimeToDestination "ETED" "Time to Destination";
    Plan PlanField TimeToProfile "ETV" "Time to VNAV";
    Fuel FuelField Flow "FF" "Fuel Flow";
    Flight FlightField FlightLevel "FL" "Flight Level";
    Fuel FuelField FlightTime "FLT" "Flight Time";
    Fuel FuelField OverDestination "FOD" "Fuel Over Destination";
    Fuel FuelField TankTimer "FUEL TMR" "Fuel Tank Timer";
    Flight FlightField Load "G" "G Meter";
    Flight FlightField GpsAltitude "GPS ALT" "GPS Altitude";
    Flight FlightField GlideRatio "GR" "Glide Ratio";
    Flight FlightField GroundSpeed "GS" "Ground Speed";
    Flight FlightField StandardDeviation "ISA" "ISA Temperature Deviation";
    Place PlaceField Local "LCL" "Local Time";
    Flight FlightField Mach "MACH" "Mach Number";
    Place PlaceField SafeAltitude "MSA" "Minimum Safe Altitude";
    Flight FlightField AirTemperature "OAT" "Outside Air Temperature";
    Place PlaceField Accuracy "ACC" "Position Accuracy";
    Flight FlightField RamTemperature "RAT" "Ram Air Temperature";
    Fuel FuelField Remaining "REM" "Fuel Remaining";
    Place PlaceField Sunrise "SUNRISE" "Sunrise";
    Place PlaceField Sunset "SUNSET" "Sunset";
    Flight FlightField Track "TRK" "Ground Track";
    Fuel FuelField Used "USD" "Fuel Used";
    Place PlaceField Universal "UTC" "Universal Time";
    Flight FlightField VerticalSpeed "VS" "Vertical Speed";
    Plan PlanField RequiredVerticalSpeed "VSR" "Vertical Speed Required";
    Plan PlanField Waypoint "WPT" "Next Waypoint";
    Place PlaceField ReportedAltimeter "WX ALTIM" "Reported Altimeter Setting";
    Place PlaceField ReportedDewPoint "WX DEW PT" "Wx (Dew Point)";
    Place PlaceField ReportedHumidity "WX HUMIDITY" "Wx (Rel. Humidity)";
    Place PlaceField ReportedTemperature "WX TEMP" "Wx (Temperature)";
    Place PlaceField ReportedWind "WX WIND" "Reported Wind";
    Plan PlanField CrossTrack "XTK" "Crosstrack Error";
}
