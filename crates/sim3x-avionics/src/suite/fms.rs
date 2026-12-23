//! The flight plan, the leg being flown and its satellite guidance.

use alloc::string::String;
use alloc::vec::Vec;

mod approach;
mod command;
mod guidance;
mod plan;
#[cfg(test)]
mod tests;

pub use approach::{FinalPath, GlidepathSignal};
pub(super) use command::Here;
pub use command::PlanCommand;
pub use guidance::{CdiScale, FlightPhase, GpsGuidance, Transition};
pub use plan::{FlightPlan, LoadedProcedure, PlanPoint, PointOrigin};

use serde::{Deserialize, Serialize};

use crate::earth::LatLon;
use crate::navdata::{ApproachGuidance, FixRole, NavPoint, ProcedureKind};

/// What defines the leg being flown.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum LegKind {
    /// The plan's leg that ends at this index.
    Plan(usize),
    /// A course direct to a point of the plan, after which the plan goes on.
    DirectToPlan(usize),
    /// A course direct to a point outside the plan.
    DirectTo,
}

/// The leg being flown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ActiveLeg {
    /// What defines it.
    pub kind: LegKind,
    /// Where it starts.
    pub from: LatLon,
    /// Identifier of the point it starts at, empty for a course from where the pilot
    /// was.
    pub from_ident: String,
    /// The point it ends at.
    pub to: PlanPoint,
}

/// Which navigator's plan steers the aircraft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PlanSource {
    /// The panel's instrument navigator.
    #[default]
    Navigator,
    /// The display's own visual-flight receiver, chosen by the pilot.
    Internal,
}

/// The flight management state.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Fms {
    /// The active flight plan.
    pub plan: FlightPlan,
    /// The leg being flown.
    pub leg: Option<ActiveLeg>,
    /// The course held through the active point instead of sequencing past it, degrees
    /// magnetic.
    pub obs_deg: Option<f64>,
    /// Sequencing waits at the missed approach point.
    pub suspended: bool,
    /// The final path of the loaded approach.
    pub final_path: Option<FinalPath>,
    /// Stored plans.
    pub stored: Vec<FlightPlan>,
    /// Waypoints the pilot stored.
    pub user_points: Vec<NavPoint>,
    /// Points used lately, latest first.
    pub recent: Vec<NavPoint>,
    /// Which navigator steers.
    pub source: PlanSource,
    /// The pilot's choice of deviation scale.
    pub scale: CdiScale,
    /// When a leg gives way to the next.
    pub transition: Transition,
    /// Guidance along the leg, while there is a position.
    pub guidance: Option<GpsGuidance>,
    /// Vertical guidance of a satellite approach.
    pub glidepath: Option<GlidepathSignal>,
    /// The receiver has not the corrections the approach's glidepath needs, which leaves
    /// lateral guidance alone.
    pub downgraded: bool,
}

/// Points the recent list holds.
const RECENT: usize = 20;

impl Fms {
    /// Index in the plan of the point the active leg ends at.
    #[must_use]
    pub fn active_index(&self) -> Option<usize> {
        match self.leg.as_ref()?.kind {
            LegKind::Plan(index) | LegKind::DirectToPlan(index) => Some(index),
            LegKind::DirectTo => None,
        }
    }

    /// The approach in the plan.
    #[must_use]
    pub fn approach(&self) -> Option<&LoadedProcedure> {
        self.plan.procedure(ProcedureKind::Approach)
    }

    /// The guidance the approach gives now, once its final segment is being flown to.
    #[must_use]
    pub fn approach_guidance(&self) -> Option<ApproachGuidance> {
        let role = self.leg.as_ref()?.to.role;
        matches!(role, FixRole::Final | FixRole::MissedApproachPoint)
            .then(|| self.approach().map(|loaded| loaded.guidance))
            .flatten()
    }

    /// The points still to be flown, from the one the active leg ends at.
    #[must_use]
    pub fn ahead(&self) -> &[PlanPoint] {
        self.active_index()
            .and_then(|index| self.plan.points.get(index..))
            .unwrap_or_default()
    }

    pub(super) fn remember(&mut self, point: &NavPoint) {
        self.recent
            .retain(|kept| kept.ident != point.ident || kept.kind != point.kind);
        self.recent.insert(0, point.clone());
        self.recent.truncate(RECENT);
    }

    /// Makes the plan's leg ending at `index` active.
    pub(super) fn fly_leg(&mut self, index: usize, here: Option<LatLon>) {
        let Some(to) = self.plan.points.get(index).cloned() else {
            self.leg = None;
            return;
        };
        let before = index
            .checked_sub(1)
            .and_then(|before| self.plan.points.get(before));
        let from = before.map(|p| (p.point.at, p.point.ident.clone()));
        let start = from.or_else(|| here.map(|at| (at, String::new())));
        let (from, from_ident) = start.unwrap_or((to.point.at, String::new()));
        self.obs_deg = None;
        self.suspended = false;
        self.leg = Some(ActiveLeg {
            kind: LegKind::Plan(index),
            from,
            from_ident,
            to,
        });
    }

    /// Flies direct to `to` from `here`; a point of the plan is rejoined there.
    pub(super) fn fly_direct(&mut self, to: PlanPoint, plan_index: Option<usize>, here: LatLon) {
        self.remember(&to.point);
        self.obs_deg = None;
        self.suspended = false;
        self.leg = Some(ActiveLeg {
            kind: plan_index.map_or(LegKind::DirectTo, LegKind::DirectToPlan),
            from: here,
            from_ident: String::new(),
            to,
        });
    }

    /// Sets the active leg right after the plan changed: the point it ends at is found
    /// again in the changed plan, and a leg whose point has gone ends.
    pub(super) fn follow_edit(&mut self, moved_to: Option<usize>, here: Option<LatLon>) {
        let Some(leg) = self.leg.clone() else {
            return;
        };
        match (leg.kind, moved_to) {
            (LegKind::DirectTo, _) => {}
            (LegKind::Plan(_), Some(index)) => {
                let (obs, suspended) = (self.obs_deg, self.suspended);
                self.fly_leg(index, here);
                self.obs_deg = obs;
                self.suspended = suspended;
            }
            (LegKind::DirectToPlan(_), Some(index)) => {
                self.leg = Some(ActiveLeg {
                    kind: LegKind::DirectToPlan(index),
                    ..leg
                });
            }
            (_, None) => self.leg = None,
        }
    }
}
