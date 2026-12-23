//! What the pilot can do to the flight plan.

use alloc::borrow::ToOwned;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};

use crate::earth::{LatLon, wrap_360};
use crate::navdata::{AltitudeLimit, FixRole, NavDb, NavPoint, ProcedureFix, ProcedureKind};
use crate::refusal::Refusal;

use super::approach::{FinalPath, runway_end};
use super::{
    CdiScale, FlightPlan, Fms, LegKind, LoadedProcedure, PlanPoint, PlanSource, PointOrigin,
    Transition,
};

/// Plans the memory holds.
const MAX_STORED: usize = 100;

/// Something the pilot does to the flight plan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PlanCommand {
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
    /// Takes every point out.
    Clear,
    /// Turns the plan round.
    Invert,
    /// Replaces the whole plan.
    Replace(Box<FlightPlan>),
    /// Flies the leg that ends at the index.
    ActivateLeg(usize),
    /// Flies direct to a point, on a magnetic course when one is given.
    DirectTo(Box<NavPoint>, Option<f64>),
    /// Ends direct-to navigation and rejoins the plan.
    CancelDirect,
    /// Stops navigating the plan, which stays in memory.
    StopNavigation,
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
    /// Takes the procedure of a kind out.
    RemoveProcedure(ProcedureKind),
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
    /// Copies the active plan into memory.
    Store(Option<String>),
    /// Makes a stored plan the active one.
    Recall(usize),
    /// Takes a stored plan out of memory.
    DeleteStored(usize),
    /// Names a stored plan.
    RenameStored(usize, String),
    /// Stores a waypoint, replacing one of the same name.
    StoreUser(Box<NavPoint>),
    /// Takes a stored waypoint out.
    DeleteUser(String),
    /// Chooses the navigator that steers.
    Source(PlanSource),
    /// Chooses the deviation scale.
    Scale(CdiScale),
    /// Chooses when a leg gives way to the next.
    SetTransition(Transition),
}

impl PlanCommand {
    /// Its places are on the Earth and its courses are numbers: it may come over a network.
    fn can_be_flown(&self) -> bool {
        match self {
            Self::Insert(_, point) | Self::StoreUser(point) | Self::DirectTo(point, None) => {
                point.at.is_on_earth()
            }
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
    /// Does `command`, or tells why it cannot be done. The caller keeps the plan that was
    /// when it cannot.
    pub(in crate::suite) fn command(
        &mut self,
        command: PlanCommand,
        here: Here,
        db: &dyn NavDb,
    ) -> Result<(), Refusal> {
        if !command.can_be_flown() {
            return Err(Refusal::ValueOutOfRange);
        }
        match command {
            PlanCommand::ActivateLeg(index) => {
                self.plan.points.get(index).ok_or(Refusal::NoSuchWaypoint)?;
                self.fly_leg(index, here.at);
            }
            PlanCommand::DirectTo(point, course) => return self.direct_to(*point, course, here),
            PlanCommand::CancelDirect => self.cancel_direct(here),
            PlanCommand::StopNavigation => self.leg = None,
            PlanCommand::Load {
                airport,
                key,
                transition,
                activate,
            } => {
                self.load(&airport, &key, transition, db)?;
                if activate {
                    return self.activate_approach(here);
                }
            }
            PlanCommand::ActivateApproach => return self.activate_approach(here),
            PlanCommand::VectorsToFinal => return self.vectors_to_final(),
            PlanCommand::MissedApproach => return self.fly_missed(here.at),
            PlanCommand::Obs(course) => self.obs_deg = course.map(wrap_360),
            PlanCommand::Resume => self.suspended = false,
            PlanCommand::Source(source) => self.source = source,
            PlanCommand::Scale(scale) => self.scale = scale,
            PlanCommand::SetTransition(transition) => self.transition = transition,
            stored @ (PlanCommand::Store(_)
            | PlanCommand::Recall(_)
            | PlanCommand::DeleteStored(_)
            | PlanCommand::RenameStored(..)
            | PlanCommand::StoreUser(_)
            | PlanCommand::DeleteUser(_)) => return self.memory(stored, here, db),
            edit => return self.edit(edit, here, db),
        }
        Ok(())
    }

    fn edit(&mut self, edit: PlanCommand, here: Here, db: &dyn NavDb) -> Result<(), Refusal> {
        let flown = self
            .active_index()
            .and_then(|index| self.plan.points.get(index))
            .cloned();
        let was_flying = self.active_index();
        match edit {
            PlanCommand::Insert(index, point) => {
                self.remember(&point);
                self.plan.insert(index, vec![PlanPoint::new(*point)]);
            }
            PlanCommand::InsertAirway { index, route, exit } => {
                self.insert_airway(index, &route, &exit, db)?;
            }
            PlanCommand::Remove(index) if index < self.plan.points.len() => {
                self.plan.points.remove(index);
            }
            PlanCommand::Move(from, to) if from < self.plan.points.len() => {
                let point = self.plan.points.remove(from);
                self.plan
                    .points
                    .insert(to.min(self.plan.points.len()), point);
            }
            PlanCommand::Limit(index, limit) => {
                let point = self.plan.points.get_mut(index);
                point.ok_or(Refusal::NoSuchWaypoint)?.limit = limit;
            }
            PlanCommand::Clear => self.plan = FlightPlan::default(),
            PlanCommand::Invert => self.plan = self.plan.inverted(),
            PlanCommand::Replace(plan) => self.plan = *plan,
            PlanCommand::RemoveProcedure(kind) => {
                self.plan.remove_procedure(kind);
            }
            _ => return Err(Refusal::NoSuchWaypoint),
        }
        self.settle(flown.as_ref(), was_flying, here, db);
        Ok(())
    }

    /// After an edit: finds the active point again, and starts a plan that can be flown
    /// and was not being flown.
    fn settle(
        &mut self,
        flown: Option<&PlanPoint>,
        was_flying: Option<usize>,
        here: Here,
        db: &dyn NavDb,
    ) {
        let found = flown.and_then(|leg_end| {
            self.plan
                .points
                .iter()
                .enumerate()
                .filter(|(_, p)| p.point.ident == leg_end.point.ident && p.role == leg_end.role)
                .map(|(index, _)| index)
                .min_by_key(|index| index.abs_diff(was_flying.unwrap_or(0)))
        });
        let next = was_flying.filter(|index| *index < self.plan.points.len());
        self.follow_edit(found.or(next), here.at);
        if self.leg.is_none() && self.plan.points.len() > 1 {
            self.fly_leg(1, here.at);
        }
        self.final_path = self.final_path_from(db);
    }

    fn insert_airway(
        &mut self,
        index: usize,
        route: &str,
        exit: &str,
        db: &dyn NavDb,
    ) -> Result<(), Refusal> {
        let entry = self.plan.points.get(index).ok_or(Refusal::NoSuchWaypoint)?;
        let along = db.airway(route, &entry.point.ident, exit);
        if along.is_empty() {
            return Err(Refusal::AirwayNotJoined);
        }
        let points = along
            .into_iter()
            .skip(1)
            .map(|point| PlanPoint {
                origin: PointOrigin::Airway(route.to_owned()),
                ..PlanPoint::new(point)
            })
            .collect();
        self.plan.insert(index + 1, points);
        Ok(())
    }

    fn direct_to(
        &mut self,
        point: NavPoint,
        course: Option<f64>,
        here: Here,
    ) -> Result<(), Refusal> {
        let at = here.at.ok_or(Refusal::NoPosition)?;
        let in_plan = self
            .plan
            .points
            .iter()
            .position(|p| p.point.ident == point.ident && p.point.kind == point.kind);
        let to = in_plan
            .and_then(|index| self.plan.points.get(index).cloned())
            .unwrap_or_else(|| PlanPoint::new(point));
        // A course chosen by the pilot starts far enough back to be intercepted.
        let from = course.map_or(at, |magnetic| {
            let back = wrap_360(magnetic + here.variation_deg + 180.0);
            let reach = at.distance_nm(to.point.at).max(5.0) + 5.0;
            to.point.at.moved(back, reach)
        });
        self.fly_direct(to, in_plan, from);
        Ok(())
    }

    fn cancel_direct(&mut self, here: Here) {
        let resume = match self.leg.as_ref().map(|leg| leg.kind) {
            Some(LegKind::DirectToPlan(index)) => Some(index),
            Some(LegKind::DirectTo) => self.nearest_leg(here.at),
            _ => return,
        };
        match resume {
            Some(index) => self.fly_leg(index, here.at),
            None => self.leg = None,
        }
    }

    /// The leg of the plan the aircraft is closest to.
    fn nearest_leg(&self, here: Option<LatLon>) -> Option<usize> {
        let here = here?;
        let ends = self.plan.points.iter().zip(self.plan.points.iter().skip(1));
        ends.enumerate()
            .map(|(index, (a, b))| {
                let (from, to) = (a.point.at, b.point.at);
                let place = here.about(from, from.course_deg(to));
                let length = from.distance_nm(to);
                let beyond = (place.along_nm - length).max(-place.along_nm).max(0.0);
                (index + 1, place.across_nm.abs() + beyond)
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }

    fn load(
        &mut self,
        airport: &str,
        key: &str,
        transition: Option<String>,
        db: &dyn NavDb,
    ) -> Result<(), Refusal> {
        let heads = db.procedures(airport);
        let head = heads
            .iter()
            .find(|head| head.key == key)
            .ok_or(Refusal::NoSuchProcedure)?;
        let fixes: Vec<ProcedureFix> = db.procedure(airport, key, transition.as_deref());
        if fixes.is_empty() {
            return Err(Refusal::ProcedureNotFlyable);
        }
        let flown = self
            .active_index()
            .and_then(|index| self.plan.points.get(index))
            .cloned();
        let was_flying = self.active_index();
        self.plan
            .load(LoadedProcedure::of(airport, head, transition), fixes);
        let here = Here {
            at: None,
            variation_deg: 0.0,
        };
        self.settle(flown.as_ref(), was_flying, here, db);
        Ok(())
    }

    fn final_path_from(&self, db: &dyn NavDb) -> Option<FinalPath> {
        let approach = self.approach()?;
        let airport = db.airport(&approach.airport)?;
        runway_end(&airport, approach.runway.as_deref()?).map(FinalPath::to_runway)
    }

    fn first_with(&self, role: impl Fn(&PlanPoint) -> bool) -> Option<usize> {
        self.plan.points.iter().position(role)
    }

    fn activate_approach(&mut self, here: Here) -> Result<(), Refusal> {
        let origin = PointOrigin::Procedure(ProcedureKind::Approach);
        let first = self
            .first_with(|p| p.origin == origin)
            .ok_or(Refusal::NoApproach)?;
        let at = here.at.ok_or(Refusal::NoPosition)?;
        let to = self.plan.points.get(first).ok_or(Refusal::NoApproach)?;
        self.fly_direct(to.clone(), Some(first), at);
        Ok(())
    }

    /// The final course is flown to the final approach fix from thirty miles out.
    fn vectors_to_final(&mut self) -> Result<(), Refusal> {
        let index = self
            .first_with(|p| p.role == FixRole::Final)
            .ok_or(Refusal::NoApproach)?;
        let to = self.plan.points.get(index).cloned();
        let to = to.ok_or(Refusal::NoApproach)?;
        let inbound = self
            .plan
            .points
            .get(index + 1)
            .map(|next| to.point.at.course_deg(next.point.at))
            .or(self.final_path.map(|path| path.course_deg))
            .ok_or(Refusal::NoFinalCourse)?;
        let from = to.point.at.moved(wrap_360(inbound + 180.0), 30.0);
        self.fly_direct(to, Some(index), from);
        Ok(())
    }

    /// Flies the missed approach of the approach in the plan.
    pub(in crate::suite) fn fly_missed(&mut self, here: Option<LatLon>) -> Result<(), Refusal> {
        let index = self
            .first_with(|p| p.role == FixRole::Missed)
            .ok_or(Refusal::NoMissedApproach)?;
        self.fly_leg(index, here);
        Ok(())
    }

    fn memory(&mut self, command: PlanCommand, here: Here, db: &dyn NavDb) -> Result<(), Refusal> {
        match command {
            PlanCommand::Store(name) => {
                if self.stored.len() >= MAX_STORED {
                    return Err(Refusal::MemoryFull);
                }
                let mut copy = self.plan.clone();
                copy.name = name.or(copy.name);
                self.stored.push(copy);
            }
            PlanCommand::Recall(index) => {
                let plan = self.stored.get(index).cloned();
                self.plan = plan.ok_or(Refusal::NoSuchPlan)?;
                self.leg = None;
                self.settle(None, None, here, db);
            }
            PlanCommand::DeleteStored(index) if index < self.stored.len() => {
                self.stored.remove(index);
            }
            PlanCommand::RenameStored(index, name) => {
                let plan = self.stored.get_mut(index).ok_or(Refusal::NoSuchPlan)?;
                plan.name = (!name.is_empty()).then_some(name);
            }
            PlanCommand::StoreUser(point) => {
                self.user_points.retain(|kept| kept.ident != point.ident);
                self.user_points.push(*point);
            }
            PlanCommand::DeleteUser(ident) => {
                self.user_points.retain(|kept| kept.ident != ident);
            }
            _ => return Err(Refusal::NoSuchPlan),
        }
        Ok(())
    }
}
