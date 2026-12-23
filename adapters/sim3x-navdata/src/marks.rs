//! What the navaids of a waypoint pack send, for a chart that marks each kind in its way.

use flightbag_core::{NavPointKind, NavPointRecord};
use sim3x_avionics::navdata::{NavPoint, NavaidKind, NavaidMark};

use crate::grid::{Bounds, Grid};

/// The navaid at `point`, if `record` is one.
pub(crate) fn navaid(point: &NavPoint, record: &NavPointRecord) -> Option<NavaidMark> {
    let kind = match record.kind {
        NavPointKind::Vor => NavaidKind::Vor,
        NavPointKind::VorDme => NavaidKind::VorDme,
        NavPointKind::Vortac => NavaidKind::Vortac,
        NavPointKind::Dme => NavaidKind::Dme,
        NavPointKind::Tacan => NavaidKind::Tacan,
        NavPointKind::Ndb | NavPointKind::NdbDme => NavaidKind::Ndb,
        _ => return None,
    };
    let point = point.clone();
    Some(NavaidMark { point, kind })
}

/// The navaids, found by their places.
#[derive(Debug, Clone)]
pub(crate) struct Navaids {
    marks: Vec<NavaidMark>,
    grid: Grid,
}

impl From<Vec<NavaidMark>> for Navaids {
    fn from(marks: Vec<NavaidMark>) -> Self {
        let places = (0_u32..).zip(marks.iter().map(|mark| mark.point.at));
        Self {
            grid: Grid::new(places),
            marks,
        }
    }
}

impl Navaids {
    /// Up to `limit` navaids in `bounds`, those that send radials first.
    pub(crate) fn within(&self, bounds: &Bounds, limit: usize) -> Vec<NavaidMark> {
        let rank = |mark: &NavaidMark| match mark.kind {
            NavaidKind::Vortac | NavaidKind::VorDme | NavaidKind::Vor => 0_u8,
            NavaidKind::Dme | NavaidKind::Tacan => 1,
            NavaidKind::Ndb => 2,
        };
        let about = self.grid.about(bounds);
        let mut found: Vec<(u8, u32, &NavaidMark)> = about
            .filter_map(|item| Some((item, self.marks.get(item as usize)?)))
            .filter(|(_, mark)| bounds.contains(mark.point.at))
            .map(|(item, mark)| (rank(mark), item, mark))
            .collect();
        found.sort_unstable_by_key(|(rank, item, _)| (*rank, *item));
        found.truncate(limit);
        found.into_iter().map(|(_, _, mark)| mark.clone()).collect()
    }
}
