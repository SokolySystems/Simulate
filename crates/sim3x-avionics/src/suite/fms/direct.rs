//! Flying direct to a point, and going back to the plan.

use crate::earth::{LatLon, wrap_360};
use crate::navdata::NavPoint;
use crate::refusal::Refusal;

use super::command::Here;
use super::{Fms, LegKind, PlanPoint};

impl Fms {
    pub(super) fn direct_to(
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

    pub(super) fn cancel_direct(&mut self, here: Here) {
        let resume = match self.leg.as_ref().map(|leg| leg.kind) {
            Some(LegKind::DirectToPlan(index) | LegKind::Vectors(index)) => Some(index),
            Some(LegKind::DirectTo | LegKind::Plan(_)) => self.nearest_leg(here.at),
            None => return,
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
}
