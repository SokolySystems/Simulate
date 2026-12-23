//! Changes to a plan, and how the leg being flown follows them.

use alloc::borrow::ToOwned;
use alloc::vec;

use crate::navdata::{FixRole, NavDb, ProcedureKind};
use crate::refusal::{PlanRefusal, Refusal};

use super::command::{Here, PlanEdit};
use super::{ActiveLeg, FlightPlan, Fms, LegKind, PlanPoint, PointOrigin};

/// Waypoints a plan holds.
pub(super) const MAX_POINTS: usize = 300;

impl FlightPlan {
    /// Itself, unless it is longer than a plan can be.
    pub(super) fn checked(&self) -> Result<(), Refusal> {
        if self.points.len() > MAX_POINTS {
            return Err(PlanRefusal::PlanFull.into());
        }
        Ok(())
    }

    /// Makes a change to the plan.
    ///
    /// # Errors
    ///
    /// Why it cannot be made. The plan may be changed in part by then: keep a copy.
    pub fn edit(&mut self, edit: PlanEdit, db: &dyn NavDb) -> Result<(), Refusal> {
        match edit {
            PlanEdit::Insert(index, point) => {
                self.keep_approach_whole(index)?;
                self.insert(index, vec![PlanPoint::new(*point)]);
            }
            PlanEdit::InsertAirway { index, route, exit } => {
                self.insert_airway(index, &route, &exit, db)?;
            }
            PlanEdit::Remove(index) => {
                self.points.get(index).ok_or(Refusal::NoSuchWaypoint)?;
                if self.is_fixed(index) {
                    return Err(PlanRefusal::PartOfApproach.into());
                }
                self.points.remove(index);
            }
            PlanEdit::Move(from, to) => {
                let point = self.points.get(from).ok_or(Refusal::NoSuchWaypoint)?;
                if point.origin == PointOrigin::Procedure(ProcedureKind::Approach) {
                    return Err(PlanRefusal::PartOfApproach.into());
                }
                let point = self.points.remove(from);
                let to = to.min(self.points.len());
                self.keep_approach_whole(to)?;
                self.points.insert(to, point);
            }
            PlanEdit::Limit(index, limit) => {
                let point = self.points.get_mut(index);
                point.ok_or(Refusal::NoSuchWaypoint)?.limit = limit;
            }
            PlanEdit::RemoveProcedure(kind) => self.remove_procedure(kind),
            PlanEdit::Invert if self.procedure(ProcedureKind::Approach).is_some() => {
                return Err(PlanRefusal::HasApproach.into());
            }
            PlanEdit::Invert => *self = self.inverted(),
            PlanEdit::Name(name) => self.name = name.filter(|name| !name.trim().is_empty()),
            PlanEdit::Fuel(gph) => self.fuel_gph = gph,
            PlanEdit::Speed(kt) => self.speed_kt = kt,
        }
        self.checked()
    }

    /// Refuses a point between two of the approach.
    fn keep_approach_whole(&self, index: usize) -> Result<(), Refusal> {
        let ours = |at: usize| {
            let origin = self.points.get(at).map(|p| &p.origin);
            origin == Some(&PointOrigin::Procedure(ProcedureKind::Approach))
        };
        if ours(index) && index.checked_sub(1).is_some_and(ours) {
            return Err(PlanRefusal::PartOfApproach.into());
        }
        Ok(())
    }

    /// The point at `index` is of the final segment of an approach, whose points cannot be
    /// taken out one by one.
    #[must_use]
    pub fn is_fixed(&self, index: usize) -> bool {
        self.final_segment().contains(&index)
    }

    /// The places from the final approach fix to the missed approach point.
    fn final_segment(&self) -> core::ops::Range<usize> {
        let place = |role| self.points.iter().position(|p| p.role == role);
        match (place(FixRole::Final), place(FixRole::MissedApproachPoint)) {
            (Some(first), Some(last)) => first..last + 1,
            (Some(only), None) | (None, Some(only)) => only..only + 1,
            (None, None) => 0..0,
        }
    }

    fn insert_airway(
        &mut self,
        index: usize,
        route: &str,
        exit: &str,
        db: &dyn NavDb,
    ) -> Result<(), Refusal> {
        let entry = self.points.get(index).ok_or(Refusal::NoSuchWaypoint)?;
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
        self.keep_approach_whole(index + 1)?;
        self.insert(index + 1, points);
        Ok(())
    }
}

impl Fms {
    /// Itself with no plan and nothing to fly to.
    pub(super) fn without_plan(&self) -> Self {
        Self {
            plan: FlightPlan::default(),
            leg: None,
            obs_deg: None,
            suspended: false,
            final_path: None,
            guidance: None,
            glidepath: None,
            ..self.clone()
        }
    }

    /// Does `change` to the active plan and goes on flying it.
    pub(super) fn change(
        &mut self,
        here: Here,
        db: &dyn NavDb,
        change: impl FnOnce(&mut FlightPlan) -> Result<(), Refusal>,
    ) -> Result<(), Refusal> {
        let was_flying = self.active_index();
        let flown = was_flying.and_then(|index| self.plan.points.get(index).cloned());
        change(&mut self.plan)?;
        self.settle(flown.as_ref(), was_flying, here, db);
        Ok(())
    }

    /// After an edit: finds the active point again, and starts a plan that can be flown
    /// and was not being flown.
    pub(super) fn settle(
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
        match (found, was_flying) {
            (Some(index), _) => self.follow_edit(index, here),
            // The point that was flown to is gone: the plan goes on with what took its place.
            (None, Some(next)) if next < self.plan.points.len() => self.fly_leg(next, here.at),
            (None, Some(_)) => self.leg = None,
            (None, None) => {}
        }
        if self.leg.is_none() && self.plan.points.len() > 1 {
            self.fly_leg(1, here.at);
        }
        self.final_path = self.final_path_from(db);
    }

    /// The active leg ends at the plan's point `index` after an edit.
    fn follow_edit(&mut self, index: usize, here: Here) {
        let (Some(leg), Some(to)) = (&self.leg, self.plan.points.get(index)) else {
            return;
        };
        let kind = match leg.kind {
            LegKind::Plan(_) => {
                let (obs, suspended) = (self.obs_deg, self.suspended);
                self.fly_leg(index, here.at);
                self.obs_deg = obs;
                self.suspended = suspended;
                return;
            }
            LegKind::DirectToPlan(_) => LegKind::DirectToPlan(index),
            LegKind::Vectors(_) => LegKind::Vectors(index),
            LegKind::DirectTo => return,
        };
        self.leg = Some(ActiveLeg {
            kind,
            to: to.clone(),
            ..leg.clone()
        });
    }
}
