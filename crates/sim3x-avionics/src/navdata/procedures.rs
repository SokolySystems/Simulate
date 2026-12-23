//! Departures, arrivals and approaches.

use alloc::string::String;
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use super::NavPoint;

/// What a terminal procedure is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcedureKind {
    /// A standard instrument departure.
    Departure,
    /// A standard terminal arrival.
    Arrival,
    /// An instrument approach.
    Approach,
}

/// The guidance the final segment of an approach gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ApproachGuidance {
    /// Lateral satellite guidance only.
    Lnav,
    /// Lateral satellite guidance with an advisory glidepath.
    LnavPlusV,
    /// Satellite guidance with an approved barometric or augmented glidepath.
    LnavVnav,
    /// Localizer performance with vertical guidance.
    Lpv,
    /// An instrument landing system.
    Ils,
    /// A localizer without a glideslope.
    Localizer,
    /// A VHF omnidirectional range.
    Vor,
    /// A non-directional beacon.
    Ndb,
    /// No instrument guidance: a visual or unclassified procedure.
    Visual,
}

impl ApproachGuidance {
    /// It is published with vertical satellite guidance.
    #[must_use]
    pub const fn has_glidepath(self) -> bool {
        matches!(self, Self::Lpv | Self::LnavVnav | Self::LnavPlusV)
    }
}

/// A procedure in the database.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcedureHead {
    /// The database's own name for it, unique at its airport.
    pub key: String,
    /// What a pilot calls it: `ILS 04R`.
    pub title: String,
    /// What it is.
    pub kind: ProcedureKind,
    /// The runway it serves, if one.
    pub runway: Option<String>,
    /// The guidance of an approach's final segment.
    pub guidance: ApproachGuidance,
    /// Its transitions, by name.
    pub transitions: Vec<String>,
}

/// An altitude a procedure or the pilot puts on a waypoint, feet above mean sea level.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum AltitudeLimit {
    /// Cross at the altitude.
    At(f64),
    /// Cross at the altitude or above.
    AtOrAbove(f64),
    /// Cross at the altitude or below.
    AtOrBelow(f64),
    /// Cross between two altitudes, the lower first.
    Between(f64, f64),
}

/// What a fix of a procedure is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FixRole {
    /// No particular role.
    #[default]
    Enroute,
    /// Initial approach fix.
    Initial,
    /// Final approach fix.
    Final,
    /// Missed approach point.
    MissedApproachPoint,
    /// Part of the missed approach.
    Missed,
}

/// One flyable leg of a procedure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProcedureFix {
    /// The point the leg ends at.
    pub point: NavPoint,
    /// Its altitude limit.
    pub limit: Option<AltitudeLimit>,
    /// What it is for.
    pub role: FixRole,
}
