//! The waypoints in memory.

use alloc::collections::BTreeSet;
use alloc::string::String;

use crate::navdata::{NavPoint, PointKind};
use crate::refusal::{PlanRefusal, Refusal};

use super::Fms;
use super::command::UserCommand;

/// Waypoints the memory holds.
pub const MAX_USER: usize = 3_000;
/// Letters in a waypoint's name.
pub(super) const LONGEST_IDENT: usize = 10;

impl Fms {
    pub(super) fn user_command(&mut self, command: UserCommand) -> Result<(), Refusal> {
        match command {
            UserCommand::Store(point) => {
                let point = named(*point)?;
                self.user_points.retain(|kept| kept.ident != point.ident);
                if self.user_points.len() >= MAX_USER {
                    return Err(Refusal::MemoryFull);
                }
                self.user_points.push(point);
            }
            UserCommand::Change(ident, point) => self.change_user(&ident, named(*point)?)?,
            UserCommand::Delete(ident) => {
                self.user(&ident)?;
                self.user_points.retain(|kept| kept.ident != ident);
            }
        }
        Ok(())
    }

    fn user(&self, ident: &str) -> Result<usize, Refusal> {
        let place = self.user_points.iter().position(|p| p.ident == ident);
        place.ok_or(Refusal::NoSuchWaypoint)
    }

    /// Changes a waypoint where it is stored, and in every plan.
    fn change_user(&mut self, ident: &str, point: NavPoint) -> Result<(), Refusal> {
        let place = self.user(ident)?;
        if point.ident != ident && self.user(&point.ident).is_ok() {
            return Err(PlanRefusal::WaypointExists.into());
        }
        let plans = core::iter::once(&mut self.plan).chain(&mut self.stored);
        let planned = plans
            .flat_map(|plan| &mut plan.points)
            .map(|p| &mut p.point);
        let flown = self.leg.iter_mut().map(|leg| &mut leg.to.point);
        planned
            .chain(flown)
            .chain(&mut self.recent)
            .filter(|p| is_user(p, ident))
            .for_each(|p| *p = point.clone());
        if let Some(kept) = self.user_points.get_mut(place) {
            *kept = point;
        }
        Ok(())
    }

    /// The first automatic name no stored waypoint has: `USR001`.
    #[must_use]
    pub fn free_name(&self) -> String {
        let number = |ident: &str| ident.strip_prefix("USR")?.parse::<usize>().ok();
        let points = self.user_points.iter();
        let taken: BTreeSet<usize> = points.filter_map(|p| number(&p.ident)).collect();
        let free = (1..)
            .zip(taken.range(1..))
            .find(|(free, taken)| free != *taken);
        let next = free.map_or(taken.range(1..).count() + 1, |(free, _)| free);
        alloc::format!("USR{next:03}")
    }
}

fn is_user(point: &NavPoint, ident: &str) -> bool {
    point.kind == PointKind::User && point.ident == ident
}

/// `point` as a stored waypoint, if it has a name.
fn named(point: NavPoint) -> Result<NavPoint, Refusal> {
    let length = point.ident.trim().chars().count();
    if !(1..=LONGEST_IDENT).contains(&length) {
        return Err(Refusal::ValueOutOfRange);
    }
    Ok(NavPoint {
        kind: PointKind::User,
        ..point
    })
}
