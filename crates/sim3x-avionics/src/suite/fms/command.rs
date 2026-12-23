//! What the pilot can do to the flight plan, to the plans in memory and to waypoints.

use alloc::boxed::Box;
use alloc::string::String;
use serde::{Deserialize, Serialize};

use crate::earth::{LatLon, wrap_360};
use crate::navdata::{AltitudeLimit, NavDb, NavPoint, ProcedureKind};
use crate::refusal::Refusal;

use super::{CardCommand, CdiScale, FlightPlan, Fms, PlanSource, Transition};

/// A change to a plan, the active one or one in memory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PlanEdit {
    /// Puts a point before the plan's point at the index, or at its end.
    Insert(usize, Box<NavPoint>),
    /// Puts the points of an airway after the plan's point at the index, to its exit.
    InsertAirway {
        /// The point the airway is joined at.
        index: usize,
        /// The airway.
        route: String,
        /// The point it is left at.
        exit: String,
    },
    /// Takes a point out.
    Remove(usize),
    /// Moves a point to another place.
    Move(usize, usize),
    /// Puts an altitude on a point, or takes it off.
    Limit(usize, Option<AltitudeLimit>),
    /// Takes the procedure of a kind out.
    RemoveProcedure(ProcedureKind),
    /// Turns the plan round.
    Invert,
    /// Names the plan, or lets its ends name it.
    Name(Option<String>),
    /// Sets the fuel flow it is worked out with, gallons an hour.
    Fuel(Option<f64>),
    /// Sets the speed it is worked out with, knots.
    Speed(Option<f64>),
}

/// Something the pilot does to the plans in memory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum StoredCommand {
    /// Starts an empty plan at the end of the list.
    New,
    /// Copies the active plan into memory, under a name if one is given.
    Save(Option<String>),
    /// Makes a copy of a plan the active one.
    Activate(usize),
    /// Changes a plan.
    Edit(usize, PlanEdit),
    /// Loads a procedure into a plan.
    Load {
        /// The plan.
        index: usize,
        /// The procedure's airport.
        airport: String,
        /// The database's name for it.
        key: String,
        /// The transition; none is vectors to final.
        transition: Option<String>,
    },
    /// Copies a plan to the end of the list.
    Copy(usize),
    /// Takes a plan out of memory.
    Delete(usize),
    /// Takes every plan out of memory.
    DeleteAll,
}

/// Something the pilot does to the waypoints in memory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UserCommand {
    /// Stores a waypoint, replacing one of the same name.
    Store(Box<NavPoint>),
    /// Changes the waypoint of a name, in the plans it is in too.
    Change(String, Box<NavPoint>),
    /// Takes the waypoint of a name out.
    Delete(String),
}

/// Something the pilot does to the flight plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PlanCommand {
    /// Changes the active plan.
    Edit(PlanEdit),
    /// Stops navigating and takes the active plan away.
    Clear,
    /// Replaces the whole plan.
    Replace(Box<FlightPlan>),
    /// Flies the leg that ends at the index.
    ActivateLeg(usize),
    /// Flies direct to a point, on a magnetic course when one is given.
    DirectTo(Box<NavPoint>, Option<f64>),
    /// Ends direct-to navigation and rejoins the plan.
    CancelDirect,
    /// Loads a procedure, and starts it at once when `activate`.
    Load {
        /// Its airport.
        airport: String,
        /// The database's name for it.
        key: String,
        /// The transition; none is vectors to final.
        transition: Option<String>,
        /// Fly it now.
        activate: bool,
    },
    /// Flies the loaded approach from its first fix.
    ActivateApproach,
    /// Flies the final course, intercepted from vectors.
    VectorsToFinal,
    /// Flies the missed approach.
    MissedApproach,
    /// Holds a magnetic course through the active point, or releases it.
    Obs(Option<f64>),
    /// Resumes sequencing at the missed approach point.
    Resume,
    /// Works on the plans in memory.
    Stored(StoredCommand),
    /// Works on the waypoints in memory.
    User(UserCommand),
    /// Works the memory card.
    Card(CardCommand),
    /// Chooses the navigator that steers.
    Source(PlanSource),
    /// Chooses the deviation scale.
    Scale(CdiScale),
    /// Chooses when a leg gives way to the next.
    SetTransition(Transition),
}

impl PlanEdit {
    fn is_sound(&self) -> bool {
        match self {
            Self::Insert(_, point) => point.at.is_on_earth(),
            Self::Fuel(Some(value)) | Self::Speed(Some(value)) => {
                value.is_finite() && (1.0..1_000.0).contains(value)
            }
            _ => true,
        }
    }
}

impl PlanCommand {
    /// Its places are on the Earth and its values are numbers: it may come over a network.
    fn is_sound(&self) -> bool {
        match self {
            Self::Edit(edit) | Self::Stored(StoredCommand::Edit(_, edit)) => edit.is_sound(),
            Self::User(UserCommand::Store(point) | UserCommand::Change(_, point))
            | Self::DirectTo(point, None) => point.at.is_on_earth(),
            Self::DirectTo(point, Some(course)) => point.at.is_on_earth() && course.is_finite(),
            Self::Obs(Some(course)) => course.is_finite(),
            Self::Replace(plan) => plan.points.iter().all(|p| p.point.at.is_on_earth()),
            _ => true,
        }
    }
}

/// Where the aircraft is and which way north is there.
#[derive(Debug, Clone, Copy)]
pub(in crate::suite) struct Here {
    pub(in crate::suite) at: Option<LatLon>,
    pub(in crate::suite) variation_deg: f64,
}

impl Fms {
    /// A waypoint entered into a plan is among the recent ones.
    pub(super) fn remember_entered(&mut self, edit: &PlanEdit) {
        if let PlanEdit::Insert(_, point) = edit {
            self.remember(point);
        }
    }

    /// Does `command`, or tells why it cannot be done. The caller keeps the plan that was
    /// when it cannot.
    pub(in crate::suite) fn command(
        &mut self,
        command: PlanCommand,
        here: Here,
        db: &dyn NavDb,
    ) -> Result<(), Refusal> {
        if !command.is_sound() {
            return Err(Refusal::ValueOutOfRange);
        }
        match command {
            PlanCommand::Edit(edit) => {
                self.remember_entered(&edit);
                return self.change(here, db, |plan| plan.edit(edit, db));
            }
            PlanCommand::Clear => *self = self.without_plan(),
            PlanCommand::Replace(plan) => {
                return self.change(here, db, |old| {
                    *old = *plan;
                    old.checked()
                });
            }
            PlanCommand::ActivateLeg(index) => {
                self.plan.points.get(index).ok_or(Refusal::NoSuchWaypoint)?;
                self.fly_leg(index, here.at);
            }
            PlanCommand::DirectTo(point, course) => return self.direct_to(*point, course, here),
            PlanCommand::CancelDirect => self.cancel_direct(here),
            PlanCommand::Load {
                airport,
                key,
                transition,
                activate,
            } => return self.load((airport, key, transition), activate, here, db),
            PlanCommand::ActivateApproach => return self.activate_approach(here),
            PlanCommand::VectorsToFinal => return self.vectors_to_final(),
            PlanCommand::MissedApproach => return self.fly_missed(here.at),
            PlanCommand::Obs(course) => self.obs_deg = course.map(wrap_360),
            PlanCommand::Resume => self.suspended = false,
            PlanCommand::Stored(stored) => return self.stored_command(stored, here, db),
            PlanCommand::User(user) => return self.user_command(user),
            PlanCommand::Card(card) => return self.card_command(card, db),
            PlanCommand::Source(source) => self.source = source,
            PlanCommand::Scale(scale) => self.scale = scale,
            PlanCommand::SetTransition(transition) => self.transition = transition,
        }
        Ok(())
    }
}
