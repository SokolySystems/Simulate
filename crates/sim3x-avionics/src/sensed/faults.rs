//! What the units of the installation report about themselves.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use serde::{Deserialize, Serialize};

/// A unit on the avionics network.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    /// The display itself.
    Display,
    /// The air data, attitude and heading reference.
    Adahrs,
    /// The magnetometer.
    Magnetometer,
    /// The engine and airframe interface.
    EngineInterface,
    /// The roll servo of the autopilot.
    RollServo,
    /// The pitch servo of the autopilot.
    PitchServo,
    /// The transponder.
    Transponder,
    /// The audio panel.
    AudioPanel,
    /// A navigation and communication radio, counted from one.
    NavCom(u8),
}

impl Unit {
    /// What the unit is called in a message.
    #[must_use]
    pub fn name(self) -> String {
        match self {
            Self::Display => "PFD1",
            Self::Adahrs => "ADAHRS1",
            Self::Magnetometer => "MAG1",
            Self::EngineInterface => "EIS",
            Self::RollServo => "Roll servo",
            Self::PitchServo => "Pitch servo",
            Self::Transponder => "XPDR",
            Self::AudioPanel => "Audio panel",
            Self::NavCom(number) => return format!("COM{number}"),
        }
        .to_owned()
    }
}

/// What is wrong with a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FaultKind {
    /// Its hardware has failed.
    Hardware,
    /// Its configuration memory cannot be written or read.
    ConfigurationError,
    /// Its configuration memory is not connected.
    ConfigurationMissing,
    /// It is heard over its second wire only.
    BackupInterface,
    /// It is too hot or too cold.
    Temperature,
    /// Its supply voltage is out of limits.
    PowerSupply,
    /// Another unit answers to its network address.
    NetworkConflict,
    /// Its network address is not certain.
    NetworkAddress,
    /// The attitude reference has not been calibrated.
    NotCalibrated,
    /// The magnetometer has not been calibrated.
    MagnetometerNotCalibrated,
    /// The field the magnetometer measures is not the Earth's.
    MagneticAnomaly,
    /// The model of the Earth's field cannot be used.
    FieldModelInvalid,
    /// The model of the Earth's field is too old for the day.
    FieldModelOutOfDate,
    /// The sounds are not installed.
    AudioDatabaseMissing,
    /// The sounds are of another version.
    AudioDatabaseIncompatible,
    /// A database cannot be read.
    DatabaseError,
    /// The satellite antenna draws no current.
    AntennaOpen,
    /// The satellite antenna is short-circuited.
    AntennaShorted,
    /// The satellite receiver does not answer.
    ReceiverService,
    /// Nothing is heard from it.
    Silent,
    /// It answers with another course than the one it was given.
    CourseMismatch,
}

/// A fault a unit reports, for as long as it lasts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fault {
    /// The unit.
    pub unit: Unit,
    /// What is wrong with it.
    pub kind: FaultKind,
}

impl Fault {
    /// The message the crew reads.
    #[must_use]
    pub fn text(self) -> String {
        let unit = self.unit.name();
        match self.kind {
            FaultKind::Hardware => format!("{unit} hardware fault"),
            FaultKind::ConfigurationError => "Config module error".to_owned(),
            FaultKind::ConfigurationMissing => "Config module missing".to_owned(),
            FaultKind::BackupInterface => format!("{unit} using backup RS-232 interface"),
            FaultKind::Temperature => format!("{unit} temperature out of spec"),
            FaultKind::PowerSupply => format!("{unit} power supply fault"),
            FaultKind::NetworkConflict => "Network communication error".to_owned(),
            FaultKind::NetworkAddress => format!("{unit} Network address changed"),
            FaultKind::NotCalibrated => "AHRS not calibrated".to_owned(),
            FaultKind::MagnetometerNotCalibrated => "AHRS magnetometer not calibrated".to_owned(),
            FaultKind::MagneticAnomaly => {
                "AHRS magnetic anomaly - check mag installation".to_owned()
            }
            FaultKind::FieldModelInvalid => "AHRS magnetic field model invalid".to_owned(),
            FaultKind::FieldModelOutOfDate => "AHRS IGRF data out of date".to_owned(),
            FaultKind::AudioDatabaseMissing => format!("{unit} audio database missing"),
            FaultKind::AudioDatabaseIncompatible => format!("{unit} audio database incompatible"),
            FaultKind::DatabaseError => "Database Error".to_owned(),
            FaultKind::AntennaOpen => format!("{unit} GPS antenna not connected"),
            FaultKind::AntennaShorted => format!("{unit} GPS antenna shorted to ground"),
            FaultKind::ReceiverService => format!("{unit} GPS receiver needs service"),
            FaultKind::Silent => match self.unit {
                Unit::NavCom(number) => format!("Not receiving nav/comm {number} RS-232 data"),
                // What the display hears from it is the traffic.
                Unit::Transponder => format!("Not receiving {unit} TIS-A RS-232 data"),
                _ => format!("Not receiving {unit} RS-232 data"),
            },
            FaultKind::CourseMismatch => "VHF nav/comm communication error".to_owned(),
        }
    }
}
