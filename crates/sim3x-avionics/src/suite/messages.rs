//! The messages of the system: what they say, and what holds them.
//!
//! Most messages have a cause that lasts, and go when it ends. The others tell of something
//! that happened; those go some time after the pilot has read them.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::command::Command;
use crate::navdata::{Database, NavDb, PointKind};
use crate::refusal::Refusal;
use crate::sensed::Unit;

use super::Suite;
use super::fms::{Fms, PlanCommand, PlanPoint, PointOrigin};
use super::receiver::GpsState;
use super::status::AhrsInput;

/// A point of a stored plan this far from the database's has moved, nautical miles.
const MOVED_NM: f64 = 0.1;

/// Messages that say the same whatever they are about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Notice {
    /// The final altitude of the vertical profile is near.
    ApproachingTarget,
    /// The descent of the vertical profile starts within a minute.
    ApproachingProfile,
    /// A change of the plan ended vertical navigation.
    VnavCancelled,
    /// The tanks are to be changed.
    SwitchTanks,
    /// The turn ahead is steep.
    SteepTurn,
    /// The satellite signal is lost.
    LostReception,
    /// Two proximity circles overlap.
    ProximityOverlap,
    /// No more plans can be stored.
    RouteMemoryFull,
    /// The track log is full and its recording has ended.
    TrackLogFull,
    /// No more waypoints can be stored.
    WaypointMemoryFull,
    /// A point of a stored plan is not in the database any more.
    WaypointDeleted,
    /// A point of a stored plan is elsewhere in the database.
    WaypointMoved,
    /// The active plan has a point the database does not know.
    PointUnknown,
    /// The display is being demonstrated.
    Demonstration,
}

impl Notice {
    /// What the crew reads.
    #[must_use]
    pub const fn text(self) -> &'static str {
        match self {
            Self::ApproachingTarget => "Approaching Target Altitude",
            Self::ApproachingProfile => "Approaching VNAV Profile",
            Self::VnavCancelled => "VNAV Cancelled",
            Self::SwitchTanks => "Switch Fuel Tanks",
            Self::SteepTurn => "Steep Turn Ahead",
            Self::LostReception => "Lost Satellite Reception",
            Self::ProximityOverlap => "Proximity Waypoints Overlap",
            Self::RouteMemoryFull => "Route Memory Full",
            Self::TrackLogFull => "Track Log Full",
            Self::WaypointMemoryFull => "Waypoint Memory Full",
            Self::WaypointDeleted => "Aviation waypoint was deleted",
            Self::WaypointMoved => "Aviation waypoint has moved",
            Self::PointUnknown => "Point no longer in navigation database",
            Self::Demonstration => "Demo Mode - Do not use for navigation",
        }
    }

    /// The guide's own words for a command refused for want of memory.
    pub(super) const fn of(refusal: Refusal, command: &Command) -> Option<Self> {
        match (refusal, command) {
            (Refusal::MemoryFull, Command::Plan(PlanCommand::StoreUser(_))) => {
                Some(Self::WaypointMemoryFull)
            }
            (Refusal::MemoryFull, Command::Plan(_)) => Some(Self::RouteMemoryFull),
            _ => None,
        }
    }
}

/// What holds a message now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cause {
    /// What the message is about. A cause that changes its text keeps this.
    pub(super) about: String,
    /// What the crew reads.
    pub(super) text: String,
    /// A message that becomes more urgent is new to the pilot.
    pub(super) urgency: u8,
}

impl Cause {
    /// A message that is about just what it says.
    pub(super) fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        Self {
            about: text.clone(),
            text,
            urgency: 0,
        }
    }

    /// A message about `subject`, whose text changes with the `urgency`.
    pub(super) fn about(subject: &str, text: String, urgency: u8) -> Self {
        Self {
            about: subject.to_owned(),
            text,
            urgency,
        }
    }
}

impl From<Notice> for Cause {
    fn from(notice: Notice) -> Self {
        Self::new(notice.text())
    }
}

/// What the avionics have found out about their database, which is looked at now and then.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(super) struct Installed {
    missing: Vec<Database>,
    notices: Vec<Notice>,
}

impl Installed {
    pub(super) fn look(fms: &Fms, db: &dyn NavDb) -> Self {
        let missing = db.missing();
        let mut notices = Vec::new();
        // Without a database every waypoint would count as deleted.
        if !missing.contains(&Database::Navigation) {
            let stored = fms.stored.iter().flat_map(|plan| &plan.points);
            let found: Vec<_> = stored.map(|p| find(p, db)).collect();
            if found.contains(&Found::Nowhere) {
                notices.push(Notice::WaypointDeleted);
            }
            if found.contains(&Found::Elsewhere) {
                notices.push(Notice::WaypointMoved);
            }
            let mut flown = fms.plan.points.iter();
            if flown.any(|p| find(p, db) == Found::Nowhere) {
                notices.push(Notice::PointUnknown);
            }
        }
        Self { missing, notices }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found {
    Here,
    Elsewhere,
    Nowhere,
}

/// Where the database has the point of `planned`. It is asked only for what it lists by
/// name: not for what the pilot stored, nor for the fixes of a procedure.
fn find(planned: &PlanPoint, db: &dyn NavDb) -> Found {
    let point = &planned.point;
    let published = matches!(
        point.kind,
        PointKind::Airport
            | PointKind::Vor
            | PointKind::Ndb
            | PointKind::Fix
            | PointKind::VisualPoint
    );
    if !published || matches!(planned.origin, PointOrigin::Procedure(_)) {
        return Found::Here;
    }
    let named = db.named(&point.ident, point.at);
    let mut alike = named.iter().filter(|known| known.kind == point.kind);
    match alike.next() {
        None => Found::Nowhere,
        Some(known) if known.at.distance_nm(point.at) > MOVED_NM => Found::Elsewhere,
        Some(_) => Found::Here,
    }
}

impl Suite {
    /// Everything that holds a message now.
    pub(super) fn message_causes(&self) -> Vec<Cause> {
        let mut causes = Vec::new();
        let mut hold = |notice: Notice, holds: bool| {
            if holds {
                causes.push(Cause::from(notice));
            }
        };
        let logs = &self.logs;
        hold(Notice::Demonstration, self.sensed.demonstration);
        hold(Notice::LostReception, self.receiver.state == GpsState::Lost);
        hold(Notice::TrackLogFull, logs.track.full);
        hold(Notice::ProximityOverlap, self.proximity.overlap());
        for notice in &self.installed.notices {
            hold(*notice, true);
        }
        causes.extend(self.sensed.faults.iter().map(|f| Cause::new(f.text())));
        causes.extend(self.status.lacking.iter().map(|input| {
            Cause::new(match input {
                AhrsInput::Gps => "AHRS not receiving GPS data",
                AhrsInput::AirData => "AHRS not receiving air data",
                AhrsInput::Magnetometer => "AHRS not receiving magnetometer data",
            })
        }));
        let display = Unit::Display.name();
        causes.extend(
            self.installed.missing.iter().map(|database| {
                Cause::new(format!("{display} {} database missing", database.name()))
            }),
        );
        causes.extend(self.near_circles());
        causes.extend(self.advisories.causes());
        causes.extend(self.hazards.airspace_causes());
        causes
    }

    /// The proximity circles the aircraft is in.
    fn near_circles(&self) -> impl Iterator<Item = Cause> + '_ {
        let fix = self.sensed.gps.filter(|_| self.settings.alarms.proximity);
        let points = self.proximity.points.iter();
        points
            .filter(move |kept| fix.is_some_and(|fix| kept.holds(fix.at)))
            .map(|kept| Cause::new(format!("Proximity Alarm {}", kept.point.ident)))
    }
}
