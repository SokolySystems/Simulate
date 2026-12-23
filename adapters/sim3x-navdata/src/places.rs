//! Every point of the database in one table, found by identifier, by name or by place.

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavPoint, PointKind};

use crate::grid::{Bounds, Grid, keep_nearest};

/// A runway this long takes most aircraft, so its airport matters beside a towered one.
const LONG_RUNWAY_FT: f64 = 5_000.0;
/// Two databases put the same fix no farther apart than this, nautical miles.
const SAME_PLACE_NM: f64 = 0.5;

/// A point, with what the table needs to know beyond it.
#[derive(Debug, Clone)]
pub(crate) struct Place {
    pub(crate) point: NavPoint,
    /// The city an airport serves.
    pub(crate) city: String,
    /// Found by its identifier but never offered as one of the nearest: an airport of whose
    /// runways nothing is known, or a fix that only databases use.
    pub(crate) unlisted: bool,
}

impl Place {
    /// How much it matters on a map: a smaller number, more. Airports a transport can use
    /// come first, then ranges, other airports, beacons and radio sites, fixes, and last
    /// what is never offered as the nearest.
    fn weight(&self) -> u32 {
        let runway_ft = self.point.longest_runway_ft.unwrap_or(0.0);
        let major = self.point.towered || runway_ft >= LONG_RUNWAY_FT;
        let group = match self.point.kind {
            _ if self.unlisted => 6,
            PointKind::Airport if major => 0,
            PointKind::Vor => 1,
            PointKind::Airport => 2,
            PointKind::Ndb | PointKind::Centre | PointKind::FlightService => 3,
            PointKind::City | PointKind::User | PointKind::Runway => 4,
            PointKind::Fix | PointKind::VisualPoint => 5,
        };
        let length = runway_ft.clamp(0.0, 50_000.0) as u32;
        let tower = if self.point.towered { 10_000 } else { 0 };
        group * 100_000 + (60_000 - length - tower)
    }

    /// Whether a pilot can name it. A radio site carries the identifier of its whole
    /// facility, so an identifier would find a dozen of them.
    const fn is_named(&self) -> bool {
        !matches!(
            self.point.kind,
            PointKind::Centre | PointKind::FlightService
        )
    }
}

/// The names of a place in capitals, for a search that ignores case.
#[derive(Debug, Clone)]
struct Names {
    place: u32,
    name: String,
    city: String,
}

/// The table.
#[derive(Debug, Clone, Default)]
pub(crate) struct Places {
    places: Vec<Place>,
    weights: Vec<u32>,
    /// Places a pilot can name, by identifier.
    by_ident: Vec<u32>,
    names: Vec<Names>,
    by_kind: BTreeMap<PointKind, Grid>,
}

impl Places {
    /// The table of `places`.
    pub(crate) fn new(mut places: Vec<Place>) -> Self {
        places.sort_by(|a, b| a.point.ident.cmp(&b.point.ident));
        let numbered = || (0_u32..).zip(&places);
        let mut kinds: Vec<PointKind> = places.iter().map(|place| place.point.kind).collect();
        kinds.sort_unstable();
        kinds.dedup();
        let grid_of = |kind| {
            let of_kind = numbered().filter(|(_, place)| place.point.kind == kind);
            Grid::new(of_kind.map(|(item, place)| (item, place.point.at)))
        };
        Self {
            weights: places.iter().map(Place::weight).collect(),
            by_ident: numbered()
                .filter(|(_, place)| place.is_named())
                .map(|(item, _)| item)
                .collect(),
            names: numbered()
                .filter(|(_, place)| place.is_named())
                .filter(|(_, place)| !(place.point.name.is_empty() && place.city.is_empty()))
                .map(|(item, place)| Names {
                    place: item,
                    name: place.point.name.to_uppercase(),
                    city: place.city.to_uppercase(),
                })
                .collect(),
            by_kind: kinds
                .into_iter()
                .map(|kind| (kind, grid_of(kind)))
                .collect(),
            places,
        }
    }

    fn get(&self, item: u32) -> Option<&Place> {
        self.places.get(item as usize)
    }

    /// The places called exactly `ident`.
    pub(crate) fn called(&self, ident: &str) -> impl Iterator<Item = &Place> + use<'_> {
        self.run(ident, |own| own == ident)
            .iter()
            .filter_map(|item| self.get(*item))
    }

    /// The place called `ident` at `at`, if the table has it there.
    pub(crate) fn called_at(&self, ident: &str, at: LatLon) -> Option<&Place> {
        self.called(ident)
            .map(|place| (place.point.at.distance_nm(at), place))
            .filter(|(distance, _)| *distance <= SAME_PLACE_NM)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, place)| place)
    }

    /// The points called exactly `ident`, nearest first.
    pub(crate) fn named(&self, ident: &str, near: LatLon) -> Vec<NavPoint> {
        let found = self.run(ident, |own| own == ident);
        self.nearest_of(found.iter().copied(), near, usize::MAX)
    }

    /// Up to `limit` points whose identifier starts with `prefix`, nearest first.
    pub(crate) fn starting_with(&self, prefix: &str, near: LatLon, limit: usize) -> Vec<NavPoint> {
        if prefix.is_empty() {
            return Vec::new();
        }
        let found = self.run(prefix, |own| own.starts_with(prefix));
        self.nearest_of(found.iter().copied(), near, limit)
    }

    /// Up to `limit` points whose name, or city, contains `text`, nearest first.
    pub(crate) fn searching(
        &self,
        text: &str,
        city: bool,
        near: LatLon,
        limit: usize,
    ) -> Vec<NavPoint> {
        let text = text.trim().to_uppercase();
        if text.is_empty() {
            return Vec::new();
        }
        let found = self
            .names
            .iter()
            .filter(|names| if city { &names.city } else { &names.name }.contains(&text))
            .map(|names| names.place);
        self.nearest_of(found, near, limit)
    }

    /// Up to `limit` points of `kind`, nearest first.
    pub(crate) fn nearest(&self, kind: PointKind, near: LatLon, limit: usize) -> Vec<NavPoint> {
        self.nearest_that(kind, near, limit, |place| !place.unlisted)
    }

    /// Up to `limit` airports of which at least the longest runway is known, nearest first.
    pub(crate) fn nearest_measured(&self, near: LatLon, limit: usize) -> Vec<NavPoint> {
        self.nearest_that(PointKind::Airport, near, limit, |place| {
            !place.unlisted || place.point.longest_runway_ft.is_some()
        })
    }

    fn nearest_that(
        &self,
        kind: PointKind,
        near: LatLon,
        limit: usize,
        wanted: impl Fn(&Place) -> bool,
    ) -> Vec<NavPoint> {
        let Some(grid) = self.by_kind.get(&kind) else {
            return Vec::new();
        };
        let place = |item| {
            let place = self.get(item)?;
            wanted(place).then_some(place.point.at)
        };
        self.points(&grid.nearest(near, limit, place))
    }

    /// Up to `limit` points of `kinds` in `bounds`, the most important first.
    pub(crate) fn within(
        &self,
        bounds: &Bounds,
        kinds: &[PointKind],
        limit: usize,
    ) -> Vec<NavPoint> {
        let mut kinds = kinds.to_vec();
        kinds.sort_unstable();
        kinds.dedup();
        let mut found: Vec<(u32, u32)> = kinds
            .iter()
            .filter_map(|kind| self.by_kind.get(kind))
            .flat_map(|grid| grid.about(bounds))
            .filter(|item| {
                self.get(*item)
                    .is_some_and(|place| bounds.contains(place.point.at))
            })
            .filter_map(|item| Some((*self.weights.get(item as usize)?, item)))
            .collect();
        if limit < found.len() {
            found.select_nth_unstable(limit);
            found.truncate(limit);
        }
        found.sort_unstable();
        found
            .iter()
            .filter_map(|(_, item)| Some(self.get(*item)?.point.clone()))
            .collect()
    }

    /// The run of places, in the order of their identifiers, that starts at `first` and
    /// goes on while an identifier `belongs`.
    fn run(&self, first: &str, belongs: impl Fn(&str) -> bool) -> &[u32] {
        let ident = |item: &u32| self.get(*item).map_or("", |place| &place.point.ident);
        let start = self.by_ident.partition_point(|item| ident(item) < first);
        let rest = self.by_ident.get(start..).unwrap_or_default();
        let length = rest.partition_point(|item| belongs(ident(item)));
        rest.get(..length).unwrap_or_default()
    }

    fn nearest_of(
        &self,
        found: impl Iterator<Item = u32>,
        near: LatLon,
        limit: usize,
    ) -> Vec<NavPoint> {
        let mut found: Vec<(f64, u32)> = found
            .filter_map(|item| Some((self.get(item)?.point.at.distance_nm(near), item)))
            .collect();
        keep_nearest(&mut found, limit);
        self.points(&found)
    }

    fn points(&self, found: &[(f64, u32)]) -> Vec<NavPoint> {
        found
            .iter()
            .filter_map(|(_, item)| Some(self.get(*item)?.point.clone()))
            .collect()
    }
}
