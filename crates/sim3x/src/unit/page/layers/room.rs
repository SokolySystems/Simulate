//! The room on a map that its symbols leave.

use sim_glass::{MapProjection, Rect, pt};

use super::super::super::View;

/// The room that the symbols of a map and their names leave for other lettering.
#[derive(Debug, Clone)]
pub(crate) struct Room {
    inside: Rect,
    taken: Vec<Rect>,
}

impl Room {
    /// What the points on `map` leave.
    pub(crate) fn on(view: &View<'_>, map: &MapProjection) -> Self {
        let fms = &view.suite.fms;
        let planned = fms.plan.points.iter().map(|planned| &planned.point);
        let direct = fms.leg.iter().map(|leg| &leg.to.point);
        let points = view.cache.around.with_symbols();
        let points = points.chain(&fms.user_points).chain(planned).chain(direct);
        let places = points.map(|point| map.project(point.at.lat_deg, point.at.lon_deg));
        let shown = places.filter(|at| map.rect.contains(*at));
        // A symbol, with its name above it.
        let taken = shown.map(|at| Rect::centred(pt(at.x, at.y - 8.0), 34.0, 38.0));
        Self {
            inside: map.rect.inset(4.0),
            taken: taken.collect(),
        }
    }

    /// Takes `plate`, unless something stands there.
    pub(crate) fn take(&mut self, plate: Rect) -> bool {
        let corners = [pt(plate.x, plate.y), pt(plate.right(), plate.bottom())];
        let whole = corners.iter().all(|at| self.inside.contains(*at));
        let apart = |other: &Rect| {
            other.right() <= plate.x
                || plate.right() <= other.x
                || other.bottom() <= plate.y
                || plate.bottom() <= other.y
        };
        let free = whole && self.taken.iter().all(apart);
        if free {
            self.taken.push(plate);
        }
        free
    }
}
