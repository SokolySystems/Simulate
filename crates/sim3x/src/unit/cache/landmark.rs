//! The landmark the information page gives the present position from.

use sim3x_avionics::Suite;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavDb, NavPoint, PointKind};

use super::{Cache, NEAR_S, NEAREST};

/// The runway of a large airport is at least this long, feet.
const LARGE_FT: f64 = 6_000.0;

/// The nearest place of a kind, or the best there is: a large airport, an en route beacon,
/// a city, in that order.
fn nearest(
    kind: Option<PointKind>,
    here: LatLon,
    suite: &Suite,
    db: &dyn NavDb,
) -> Option<NavPoint> {
    let first = |kind| db.nearest(kind, here, 1).into_iter().next();
    match kind {
        Some(PointKind::User) => {
            let far = |point: &&NavPoint| here.distance_nm(point.at);
            let stored = suite.fms.user_points.iter();
            stored.min_by(|a, b| far(a).total_cmp(&far(b))).cloned()
        }
        Some(kind) => first(kind),
        None => {
            let airports = db.nearest(PointKind::Airport, here, NEAREST);
            let long = |point: &NavPoint| point.longest_runway_ft.is_some_and(|ft| ft >= LARGE_FT);
            let large = airports
                .into_iter()
                .find(|point| point.towered && long(point));
            large
                .or_else(|| first(PointKind::Vor))
                .or_else(|| first(PointKind::City))
        }
    }
}

impl Cache {
    /// Looks for the landmark again when another kind is asked for or time has passed.
    pub(super) fn refresh_landmark(
        &mut self,
        kind: Option<PointKind>,
        here: LatLon,
        (suite, db): (&Suite, &dyn NavDb),
        now_s: f64,
    ) {
        let holds = self
            .landmark_of
            .is_some_and(|(of, at)| of == kind && now_s - at < NEAR_S);
        if !holds {
            self.landmark_of = Some((kind, now_s));
            self.landmark = nearest(kind, here, suite, db);
        }
    }
}
