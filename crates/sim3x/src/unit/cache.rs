//! What the pages last asked the database, kept while it still holds: a page is drawn
//! many times a second and what is around an aircraft changes slowly.

use std::collections::HashMap;

use sim3x_avionics::Suite;
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{
    Airport, AirportCriteria, Airspace, NavDb, NavPoint, PointKind, ProcedureHead,
};

use super::act::{Entry, Nearest, Page, Popup};
use super::detail::Shows;
use super::state::State;

mod ahead;
mod around;
mod landmark;
mod relief;

pub(crate) use ahead::Ahead;
pub(crate) use around::Around;
pub(crate) use relief::{Relief, SIDE as RELIEF_SIDE};

/// Seconds a list of what is near holds.
const NEAR_S: f64 = 5.0;
/// Entries of a list of what is nearest.
const NEAREST: usize = 15;
/// How far away the nearest may be, nautical miles.
pub(crate) const NEAREST_NM: f64 = 200.0;
/// Airports whose frequencies are named.
const NAMED: usize = 25;
/// How far round the aircraft the heights are looked at when it is warned of them,
/// nautical miles.
const WARNED_NM: f64 = 3.0;

/// The airport being looked at.
#[derive(Debug, Clone)]
pub(crate) struct Detail {
    pub(crate) airport: Airport,
    pub(crate) procedures: Vec<ProcedureHead>,
}

/// What the pages last asked the database.
#[derive(Debug, Clone, Default)]
pub(crate) struct Cache {
    near_of: Option<(AirportCriteria, f64)>,
    /// Name of the station on a frequency.
    pub(crate) stations: HashMap<u32, String>,
    /// The nearest airports, whole.
    pub(crate) airports: Vec<Airport>,
    /// What stands on the ground ahead.
    pub(crate) ahead: Ahead,
    nearest_of: Option<(Nearest, f64)>,
    /// What the information page gives the present position from.
    pub(crate) landmark: Option<NavPoint>,
    landmark_of: Option<(Option<PointKind>, f64)>,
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
            self.refresh_near(here, suite, db, now_s);
            if suite.hazards.terrain.is_some() {
                self.warned.refresh(here, WARNED_NM, db, now_s);
            }
            let fix = suite.sensed.gps;
            if let Some(fix) = fix.filter(|_| suite.settings.pfd.synthetic_vision) {
                self.ahead.refresh(&fix, db, now_s);
            }
            if let Page::Nearest(nearest) = state.page {
                self.refresh_nearest(nearest, suite, db, now_s);
            }
            if state.page == Page::Info {
                self.refresh_landmark(state.landmark, here, (suite, db), now_s);
            }
        }
        if let Some(sight) = state.sight(suite) {
            let shows = Shows::of(suite, state, sight.scale_nm);
            self.around.refresh(sight, shows, db, now_s);
            let shaded = matches!(state.page, Page::Terrain) || suite.settings.map.layers.terrain;
            if shaded && state.split {
                self.relief.refresh(sight.centre, sight.reach_nm, db, now_s);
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

    fn refresh_near(&mut self, here: LatLon, suite: &Suite, db: &dyn NavDb, now_s: f64) {
        let criteria = suite.settings.nearest.criteria;
        let holds = |(of, at): (AirportCriteria, f64)| of == criteria && now_s - at < NEAR_S;
        if self.near_of.is_some_and(holds) {
            return;
        }
        self.near_of = Some((criteria, now_s));
        self.airports = db.nearest_airports(here, &criteria, NEAREST);
        self.airports
            .retain(|airport| airport.point.at.distance_nm(here) <= NEAREST_NM);
        self.stations.clear();
        let named = db.nearest(PointKind::Airport, here, NAMED);
        let named: Vec<Airport> = named.iter().filter_map(|p| db.airport(&p.ident)).collect();
        // The nearest station of a frequency two share is the one heard.
        for airport in named.iter().rev() {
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

    fn refresh_nearest(&mut self, nearest: Nearest, suite: &Suite, db: &dyn NavDb, now_s: f64) {
        let Some(here) = suite.sensed.gps.map(|fix| fix.at) else {
            return;
        };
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
        self.nearest
            .retain(|point| point.at.distance_nm(here) <= NEAREST_NM);
        if nearest == Nearest::Airspace {
            // As far as ten minutes go, and what is flown before the next look.
            let speed_kt = suite.sensed.gps.map_or(0.0, |fix| fix.ground_speed_kt);
            self.airspaces = db.airspaces(here, speed_kt / 6.0 + 4.0);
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
