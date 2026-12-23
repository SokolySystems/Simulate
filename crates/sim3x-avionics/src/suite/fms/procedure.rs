//! Loading and flying departures, arrivals and approaches.
//!
//! They are the instrument navigator's: the display's own receiver flies none of them.

use alloc::string::String;
use alloc::vec::Vec;

use crate::earth::{LatLon, wrap_360};
use crate::navdata::{FixRole, NavDb, ProcedureFix, ProcedureKind};
use crate::refusal::{PlanRefusal, Refusal};

use super::approach::{FinalPath, runway_end};
use super::command::Here;
use super::{
    ActiveLeg, FlightPlan, Fms, LegKind, LoadedProcedure, PlanPoint, PlanSource, PointOrigin,
};

/// Distance before the final approach fix the final course is drawn and flown from.
const EXTENSION_NM: f64 = 30.0;

/// A procedure's airport, the database's name for it, and the transition.
pub(super) type Chosen = (String, String, Option<String>);

impl FlightPlan {
    /// Loads a procedure where one of its kind belongs. Returns its kind.
    pub(super) fn load_chosen(
        &mut self,
        (airport, key, transition): Chosen,
        db: &dyn NavDb,
    ) -> Result<ProcedureKind, Refusal> {
        let heads = db.procedures(&airport);
        let head = heads
            .iter()
            .find(|head| head.key == key)
            .ok_or(Refusal::NoSuchProcedure)?;
        let fixes: Vec<ProcedureFix> = db.procedure(&airport, &key, transition.as_deref());
        if fixes.is_empty() {
            return Err(Refusal::ProcedureNotFlyable);
        }
        self.load(LoadedProcedure::of(&airport, head, transition), fixes);
        self.checked()?;
        Ok(head.kind)
    }
}

impl Fms {
    fn on_navigator(&self) -> Result<(), Refusal> {
        match self.source {
            PlanSource::Navigator => Ok(()),
            PlanSource::Internal => Err(PlanRefusal::NavigatorOnly.into()),
        }
    }

    pub(super) fn load(
        &mut self,
        chosen: Chosen,
        activate: bool,
        here: Here,
        db: &dyn NavDb,
    ) -> Result<(), Refusal> {
        self.on_navigator()?;
        let vectors = chosen.2.is_none();
        let mut kind = ProcedureKind::Approach;
        self.change(here, db, |plan| {
            kind = plan.load_chosen(chosen, db)?;
            Ok(())
        })?;
        if kind != ProcedureKind::Approach {
            return Ok(());
        }
        if activate {
            return if vectors {
                self.vectors_to_final()
            } else {
                self.activate_approach(here)
            };
        }
        // Loading an approach ends a direct-to outside the plan and leads to the approach.
        let astray = self
            .leg
            .as_ref()
            .is_some_and(|leg| leg.kind == LegKind::DirectTo);
        if astray && here.at.is_some() {
            return self.activate_approach(here);
        }
        Ok(())
    }

    pub(super) fn final_path_from(&self, db: &dyn NavDb) -> Option<FinalPath> {
        let approach = self.approach()?;
        let airport = db.airport(&approach.airport)?;
        runway_end(&airport, approach.runway.as_deref()?).map(FinalPath::to_runway)
    }

    fn first_with(&self, role: impl Fn(&PlanPoint) -> bool) -> Option<usize> {
        self.plan.points.iter().position(role)
    }

    /// Direct to the first fix, which also ends vectors to the final course.
    pub(super) fn activate_approach(&mut self, here: Here) -> Result<(), Refusal> {
        self.on_navigator()?;
        let origin = PointOrigin::Procedure(ProcedureKind::Approach);
        let first = self
            .first_with(|p| p.origin == origin)
            .ok_or(Refusal::NoApproach)?;
        let at = here.at.ok_or(Refusal::NoPosition)?;
        let to = self.plan.points.get(first).ok_or(Refusal::NoApproach)?;
        self.fly_direct(to.clone(), Some(first), at);
        Ok(())
    }

    /// The final course is flown to the final approach fix from far out.
    pub(super) fn vectors_to_final(&mut self) -> Result<(), Refusal> {
        self.on_navigator()?;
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
        let back = wrap_360(inbound + 180.0);
        self.remember(&to.point);
        self.obs_deg = None;
        self.suspended = false;
        self.leg = Some(ActiveLeg {
            kind: LegKind::Vectors(index),
            from: to.point.at.moved(back, EXTENSION_NM),
            from_ident: String::new(),
            to,
        });
        Ok(())
    }

    /// Flies the missed approach of the approach in the plan.
    pub(in crate::suite) fn fly_missed(&mut self, here: Option<LatLon>) -> Result<(), Refusal> {
        self.on_navigator()?;
        let index = self
            .first_with(|p| p.role == FixRole::Missed)
            .ok_or(Refusal::NoMissedApproach)?;
        self.fly_leg(index, here);
        Ok(())
    }
}
