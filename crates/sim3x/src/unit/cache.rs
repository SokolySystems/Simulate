//! What the pages last asked the database, kept while it still holds: a page is drawn
//! many times a second and what is around an aircraft changes slowly.

use std::collections::HashMap;

use sim3x_avionics::Suite;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{
    Airport, Airspace, AirwayLeg, NavDb, NavPoint, Obstacle, PointKind, ProcedureHead,
};

use super::act::{Entry, Nearest, Page, Popup};
use super::state::State;

mod relief;

pub(crate) use relief::{Relief, SIDE as RELIEF_SIDE};

/// Seconds a list of what is near holds.
const NEAR_S: f64 = 5.0;
/// Seconds what is on the map holds.
const MAP_S: f64 = 10.0;
/// Entries of a list of what is nearest.
const NEAREST: usize = 25;
/// Points drawn on the map.
const MAP_POINTS: usize = 140;
/// How far round the aircraft the heights are looked at when it is warned of them,
/// nautical miles.
const WARNED_NM: f64 = 3.0;
/// Map ranges at which airport diagrams show, nautical miles.
const DIAGRAM_NM: f64 = 5.0;

/// What is on the map.
#[derive(Debug, Clone, Default)]
pub(crate) struct Around {
    key: Option<([i64; 2], u32)>,
    at_s: f64,
    pub(crate) points: Vec<NavPoint>,
    pub(crate) airspaces: Vec<Airspace>,
    pub(crate) obstacles: Vec<Obstacle>,
    pub(crate) airways: Vec<AirwayLeg>,
    /// Airports drawn with their runways.
    pub(crate) airports: Vec<Airport>,
}

/// The airport being looked at.
#[derive(Debug, Clone)]
pub(crate) struct Detail {
    pub(crate) airport: Airport,
    pub(crate) procedures: Vec<ProcedureHead>,
}

/// What the pages last asked the database.
#[derive(Debug, Clone, Default)]
pub(crate) struct Cache {
    near_at_s: Option<f64>,
    /// Name of the station on a frequency.
    pub(crate) stations: HashMap<u32, String>,
    /// The nearest airports, whole.
    pub(crate) airports: Vec<Airport>,
    nearest_of: Option<(Nearest, f64)>,
    /// The list of the page of what is nearest.
    pub(crate) nearest: Vec<NavPoint>,
    /// The airspaces near, for their page.
    pub(crate) airspaces: Vec<Airspace>,
    /// What is on the map.
    pub(crate) around: Around,
    /// The heights beneath it.
    pub(crate) relief: Relief,
    /// The heights round the aircraft, while it is warned of them.
    pub(crate) warned: Relief,
    details: HashMap<String, Option<Detail>>,
    matched: String,
    /// The points an identifier being typed may mean.
    pub(crate) matches: Vec<NavPoint>,
}

fn kind_of(nearest: Nearest) -> Option<PointKind> {
    Some(match nearest {
        Nearest::Airport | Nearest::Weather => PointKind::Airport,
        Nearest::Vor => PointKind::Vor,
        Nearest::Ndb => PointKind::Ndb,
        Nearest::Fix => PointKind::Fix,
        Nearest::VisualPoint => PointKind::VisualPoint,
        Nearest::City => PointKind::City,
        Nearest::Centre => PointKind::Centre,
        Nearest::FlightService => PointKind::FlightService,
        Nearest::User | Nearest::Airspace => return None,
    })
}

impl Cache {
    /// Asks again for whatever no longer holds.
    pub(crate) fn refresh(&mut self, suite: &Suite, db: &dyn NavDb, state: &State, now_s: f64) {
        let here = suite.sensed.gps.map(|fix| fix.at);
        if let Some(here) = here {
            self.refresh_near(here, db, now_s);
            if suite.hazards.terrain.is_some() {
                self.warned.refresh(here, WARNED_NM, db, now_s);
            }
            if let Page::Nearest(nearest) = state.page {
                self.refresh_nearest(nearest, here, db, now_s);
            }
        }
        if let Some((centre, reach)) = state.looks_at(suite) {
            self.around.refresh(centre, reach, suite, db, now_s);
            let shaded = matches!(state.page, Page::Terrain) || suite.settings.map.layers.terrain;
            if shaded && state.split {
                self.relief.refresh(centre, reach, db, now_s);
            }
        }
        self.look_up(suite, state, db);
        if let Some(Popup::Pad(pad)) = state.popups.last()
            && matches!(pad.entry, Entry::Point(_))
            && pad.typed != self.matched
        {
            self.matched.clone_from(&pad.typed);
            self.matches = super::pad::matches(&pad.typed, suite, db);
        }
    }

    fn refresh_near(&mut self, here: LatLon, db: &dyn NavDb, now_s: f64) {
        if self.near_at_s.is_some_and(|at| now_s - at < NEAR_S) {
            return;
        }
        self.near_at_s = Some(now_s);
        self.airports = db
            .nearest(PointKind::Airport, here, NEAREST)
            .iter()
            .filter_map(|point| db.airport(&point.ident))
            .collect();
        self.stations.clear();
        // The nearest station of a frequency two share is the one heard.
        for airport in self.airports.iter().rev() {
            for frequency in &airport.frequencies {
                let name = format!("{} {}", airport.point.ident, frequency.service);
                self.stations.insert(frequency.khz, name);
            }
        }
        for vor in db.nearest(PointKind::Vor, here, 10).into_iter().rev() {
            if let Some(khz) = vor.khz {
                self.stations.insert(khz, vor.ident);
            }
        }
        self.stations.insert(
            sim3x_avionics::suite::radios::GUARD_KHZ,
            "EMERGENCY".to_owned(),
        );
    }

    fn refresh_nearest(&mut self, nearest: Nearest, here: LatLon, db: &dyn NavDb, now_s: f64) {
        let holds = self
            .nearest_of
            .is_some_and(|(of, at)| of == nearest && now_s - at < NEAR_S);
        if holds {
            return;
        }
        self.nearest_of = Some((nearest, now_s));
        self.nearest = kind_of(nearest)
            .map(|kind| db.nearest(kind, here, NEAREST))
            .unwrap_or_default();
        if nearest == Nearest::Airspace {
            self.airspaces = db.airspaces(here, 30.0);
        }
    }

    /// The airport `ident` with its procedures, once a page has shown it.
    pub(crate) fn detail(&self, ident: &str) -> Option<&Detail> {
        self.details.get(ident).and_then(Option::as_ref)
    }

    /// Looks up the airports the open page and windows are about.
    fn look_up(&mut self, suite: &Suite, state: &State, db: &dyn NavDb) {
        let shown = state
            .subject(suite)
            .filter(|_| state.page == Page::Waypoint);
        let page = shown.map(|point| point.ident.as_str());
        let direct = state.direct.as_ref().map(|point| point.ident.as_str());
        let windows = state.popups.iter().filter_map(|popup| match popup {
            Popup::Procedure { airport, .. } | Popup::Procedures { airport, .. } => {
                Some(airport.as_str())
            }
            _ => None,
        });
        for ident in page.into_iter().chain(direct).chain(windows) {
            if !self.details.contains_key(ident) {
                let detail = db.airport(ident).map(|airport| Detail {
                    airport,
                    procedures: db.procedures(ident),
                });
                self.details.insert(ident.to_owned(), detail);
            }
        }
    }
}

impl Around {
    fn refresh(
        &mut self,
        centre: LatLon,
        range_nm: f64,
        suite: &Suite,
        db: &dyn NavDb,
        now_s: f64,
    ) {
        // The place in tenths of the range, so small moves ask nothing.
        let step_deg = (range_nm / 60.0 / 4.0).max(1e-4);
        let place = [
            (centre.lat_deg / step_deg).round() as i64,
            (centre.lon_deg / step_deg).round() as i64,
        ];
        let key = Some((place, (range_nm * 100.0) as u32));
        if key == self.key && now_s - self.at_s < MAP_S {
            return;
        }
        self.key = key;
        self.at_s = now_s;
        let layers = &suite.settings.map.layers;
        // Past the corners, so a turn of the map uncovers nothing empty.
        let reach = range_nm * 1.8;
        let corners = [
            centre.moved(225.0, reach * std::f64::consts::SQRT_2),
            centre.moved(45.0, reach * std::f64::consts::SQRT_2),
        ];
        let mut kinds = Vec::new();
        if layers.airports && range_nm <= 300.0 {
            kinds.push(PointKind::Airport);
        }
        if layers.navaids && range_nm <= 80.0 {
            kinds.extend([PointKind::Vor, PointKind::Ndb]);
        }
        if layers.fixes && range_nm <= 12.0 {
            kinds.extend([PointKind::Fix, PointKind::VisualPoint]);
        }
        self.points = db.within(corners, &kinds, MAP_POINTS);
        self.airspaces = if layers.airspace && range_nm <= 120.0 {
            db.airspaces(centre, reach)
        } else {
            Vec::new()
        };
        self.obstacles = if layers.obstacles && range_nm <= 12.0 {
            db.obstacles(centre, reach)
        } else {
            Vec::new()
        };
        self.airways = if layers.airways && range_nm <= 80.0 {
            db.airway_legs(centre, reach, 400)
        } else {
            Vec::new()
        };
        self.airports = if range_nm <= DIAGRAM_NM {
            let airports = self
                .points
                .iter()
                .filter(|point| point.kind == PointKind::Airport);
            airports
                .filter_map(|point| db.airport(&point.ident))
                .collect()
        } else {
            Vec::new()
        };
    }
}
