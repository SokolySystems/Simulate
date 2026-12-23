//! What a chart tells of the places of a waypoint pack beyond what the table of places has:
//! who may land at an airport and on what, and what a navaid sends.

use std::collections::BTreeMap;

use flightbag_core::waypoints::{FLAG_APT_HARD_SURFACE, FLAG_APT_HAS_FUEL, FLAG_APT_PRIVATE};
use flightbag_core::{NavPointKind, NavPointRecord};
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{
    AirportMark, LandingPlace, NavPoint, NavaidKind, NavaidMark, Surface,
};

use crate::grid::{Bounds, Grid};

/// Things with a place, found by it.
#[derive(Debug, Clone)]
struct Placed<T> {
    items: Vec<T>,
    grid: Grid,
}

impl<T: Clone> Placed<T> {
    fn new(items: Vec<T>, at: impl Fn(&T) -> LatLon) -> Self {
        let places = (0_u32..).zip(items.iter().map(at));
        Self {
            grid: Grid::new(places),
            items,
        }
    }

    /// Up to `limit` of those in `bounds`, those of the lowest `rank` first.
    fn within(
        &self,
        bounds: &Bounds,
        limit: usize,
        at: impl Fn(&T) -> LatLon,
        rank: impl Fn(&T) -> u8,
    ) -> Vec<T> {
        let mut found: Vec<(u8, u32, &T)> = self
            .grid
            .about(bounds)
            .filter_map(|item| Some((item, self.items.get(item as usize)?)))
            .filter(|(_, found)| bounds.contains(at(found)))
            .map(|(item, found)| (rank(found), item, found))
            .collect();
        found.sort_unstable_by_key(|(rank, item, _)| (*rank, *item));
        found.truncate(limit);
        found
            .into_iter()
            .map(|(_, _, found)| found.clone())
            .collect()
    }
}

/// What a waypoint pack tells a chart, as it is read.
#[derive(Debug, Default)]
pub(crate) struct Reading {
    /// The flags of the airports, by the identifiers they go by here.
    airports: BTreeMap<String, u32>,
    /// Landing places no aeroplane with wheels can use.
    others: Vec<AirportMark>,
    navaids: Vec<NavaidMark>,
}

impl Reading {
    /// Takes the airport `ident`.
    pub(crate) fn airport(&mut self, ident: String, record: &NavPointRecord) {
        self.airports.insert(ident, record.flags);
    }

    /// Takes a heliport or a seaplane base.
    pub(crate) fn landing_place(&mut self, point: NavPoint, record: &NavPointRecord) {
        let place = match record.kind {
            NavPointKind::Heliport => LandingPlace::Heliport,
            NavPointKind::SeaplaneBase => LandingPlace::SeaplaneBase,
            _ => return,
        };
        self.others.push(AirportMark {
            place,
            surface: Surface::Unknown,
            serviced: record.flags & FLAG_APT_HAS_FUEL != 0,
            private: record.flags & FLAG_APT_PRIVATE != 0,
            instrument: false,
            point,
        });
    }

    /// Takes a navaid.
    pub(crate) fn navaid(&mut self, point: &NavPoint, record: &NavPointRecord) {
        let kind = match record.kind {
            NavPointKind::Vor => NavaidKind::Vor,
            NavPointKind::VorDme => NavaidKind::VorDme,
            NavPointKind::Vortac => NavaidKind::Vortac,
            NavPointKind::Dme => NavaidKind::Dme,
            NavPointKind::Tacan => NavaidKind::Tacan,
            NavPointKind::Ndb | NavPointKind::NdbDme => NavaidKind::Ndb,
            _ => return,
        };
        let point = point.clone();
        self.navaids.push(NavaidMark { point, kind });
    }
}

/// What a chart tells of the places of a waypoint pack.
#[derive(Debug, Clone)]
pub(crate) struct Marks {
    airports: BTreeMap<String, u32>,
    others: Placed<AirportMark>,
    navaids: Placed<NavaidMark>,
}

impl From<Reading> for Marks {
    fn from(read: Reading) -> Self {
        Self {
            airports: read.airports,
            others: Placed::new(read.others, |mark| mark.point.at),
            navaids: Placed::new(read.navaids, |mark| mark.point.at),
        }
    }
}

impl Marks {
    /// Adds what the pack tells of an airport to what else is known of it.
    pub(crate) fn complete(&self, mark: &mut AirportMark) {
        let Some(flags) = self.airports.get(&mark.point.ident) else {
            return;
        };
        mark.serviced |= flags & FLAG_APT_HAS_FUEL != 0;
        mark.private = flags & FLAG_APT_PRIVATE != 0;
        if mark.surface == Surface::Unknown && mark.point.longest_runway_ft.is_some() {
            mark.surface = if flags & FLAG_APT_HARD_SURFACE != 0 {
                Surface::Hard
            } else {
                Surface::Soft
            };
        }
    }

    /// Up to `limit` heliports and seaplane bases in `bounds`, the public ones first.
    pub(crate) fn others(&self, bounds: &Bounds, limit: usize) -> Vec<AirportMark> {
        let rank = |mark: &AirportMark| u8::from(mark.private);
        self.others
            .within(bounds, limit, |mark| mark.point.at, rank)
    }

    /// Up to `limit` navaids in `bounds`, those that send radials first.
    pub(crate) fn navaids(&self, bounds: &Bounds, limit: usize) -> Vec<NavaidMark> {
        let rank = |mark: &NavaidMark| match mark.kind {
            NavaidKind::Vortac | NavaidKind::VorDme | NavaidKind::Vor => 0,
            NavaidKind::Dme | NavaidKind::Tacan => 1,
            NavaidKind::Ndb => 2,
        };
        self.navaids
            .within(bounds, limit, |mark| mark.point.at, rank)
    }
}
