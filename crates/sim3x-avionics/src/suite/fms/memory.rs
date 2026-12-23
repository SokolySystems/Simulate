//! What is kept of the flight plans and the waypoints while the power is off.

use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use super::{
    ActiveLeg, CdiScale, FlightPlan, Fms, Here, MAX_STORED, MAX_USER, PlanSource, RECENT,
    Transition,
};
use crate::navdata::{NavDb, NavPoint};

/// The flight plans and the waypoints of a unit without power.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PlanMemory {
    /// The active flight plan.
    pub plan: FlightPlan,
    /// The leg that was being flown.
    pub leg: Option<ActiveLeg>,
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
}

impl FlightPlan {
    /// The figures in it can be navigated by.
    fn is_sound(&self) -> bool {
        let known = |value: Option<f64>| value.is_none_or(f64::is_finite);
        self.checked().is_ok()
            && self.points.iter().all(|p| p.point.at.is_on_earth())
            && known(self.fuel_gph)
            && known(self.speed_kt)
    }
}

impl PlanMemory {
    /// Without what no unit has written: the memory is a file that anything may have
    /// happened to.
    fn sound(mut self) -> Self {
        let on_earth = |point: &NavPoint| point.at.is_on_earth();
        self.user_points.retain(on_earth);
        self.user_points.truncate(MAX_USER);
        self.recent.retain(on_earth);
        self.recent.truncate(RECENT);
        self.stored.retain(FlightPlan::is_sound);
        self.stored.truncate(MAX_STORED);
        if !self.plan.is_sound() {
            self.plan = FlightPlan::default();
            self.leg = None;
        }
        self.leg = self
            .leg
            .filter(|leg| leg.from.is_on_earth() && leg.to.point.at.is_on_earth());
        self
    }
}

impl Fms {
    /// What is kept when the power goes. A plan that has been flown to its end is not.
    pub(in crate::suite) fn memory(&self, arrived: bool) -> PlanMemory {
        let (plan, leg) = if arrived {
            Default::default()
        } else {
            (self.plan.clone(), self.leg.clone())
        };
        PlanMemory {
            plan,
            leg,
            stored: self.stored.clone(),
            user_points: self.user_points.clone(),
            recent: self.recent.clone(),
            source: self.source,
            scale: self.scale,
            transition: self.transition,
        }
    }

    /// Goes on from what was kept, with the procedures as the present database has them.
    /// Tells whether one is no longer in it: it is no longer in the plans either.
    pub(in crate::suite) fn remembering(memory: PlanMemory, db: &dyn NavDb) -> (Self, bool) {
        let memory = memory.sound();
        let mut fms = Self {
            plan: memory.plan,
            leg: memory.leg,
            stored: memory.stored,
            user_points: memory.user_points,
            recent: memory.recent,
            source: memory.source,
            scale: memory.scale,
            transition: memory.transition,
            ..Self::default()
        };
        let was_flying = fms.active_index();
        let flown = was_flying.and_then(|index| fms.plan.points.get(index).cloned());
        let points = fms.plan.points.clone();
        let plans = core::iter::once(&mut fms.plan).chain(&mut fms.stored);
        let mut lost = false;
        for plan in plans {
            lost |= plan.look_up_again(db);
        }
        let nowhere = Here {
            at: None,
            variation_deg: 0.0,
        };
        if fms.plan.points == points {
            // The leg stands as it was flown, from where it was begun.
            fms.final_path = fms.final_path_from(db);
        } else {
            fms.settle(flown.as_ref(), was_flying, nowhere, db);
        }
        (fms, lost)
    }
}
