//! What the demonstration's database knows.

use alloc::borrow::ToOwned;
use alloc::format;
use alloc::vec;
use alloc::vec::Vec;

mod charted;
mod country;

pub(super) use country::ring;

use super::{FIELD, FIELD_FT, VARIATION_DEG, VOR_KHZ};
use crate::earth::LatLon;
use crate::navdata::{
    Airport, AirportFrequency, AirportMark, Airspace, AirwayLeg, AirwayLevel, ApproachGuidance,
    Edition, FixRole, NavDb, NavPoint, NavaidMark, Obstacle, PointKind, ProcedureFix,
    ProcedureHead, ProcedureKind, UserSymbol,
};

/// A point of the world, by its true bearing and distance from the airport.
#[must_use]
pub fn point(ident: &str, kind: PointKind, course_deg: f64, nm: f64) -> NavPoint {
    NavPoint {
        ident: ident.to_owned(),
        name: format!("{ident} POINT"),
        region: "XX".to_owned(),
        kind,
        at: FIELD.moved(course_deg, nm),
        elevation_ft: (kind == PointKind::Airport).then_some(FIELD_FT),
        khz: (kind == PointKind::Vor).then_some(VOR_KHZ),
        longest_runway_ft: (kind == PointKind::Airport).then_some(6_000.0),
        towered: false,
        symbol: UserSymbol::Waypoint,
    }
}

/// The database of the demonstration, which is current in its year.
fn edition() -> Edition {
    Edition {
        coverage: "Demonstration Country".to_owned(),
        cycle: "2701".to_owned(),
        effective: "01-JAN-2027".to_owned(),
        expires: "31-DEC-2027".to_owned(),
        expires_utc_s: Some(1_830_211_200),
    }
}

/// One airport with a runway toward the east, its approaches, a station and an airway.
#[derive(Debug)]
pub struct World {
    /// The databases it stands for.
    pub editions: Vec<Edition>,
    /// Height of the ground from ten miles east on, feet.
    pub ridge_ft: f64,
    /// Obstacles.
    pub obstacles: Vec<Obstacle>,
    /// Airspaces.
    pub airspaces: Vec<Airspace>,
    /// Points besides the airport and what its procedures need.
    pub more: Vec<NavPoint>,
    /// Legs of airways.
    pub airways: Vec<AirwayLeg>,
    /// The ground rolls, and rises to hills in the west.
    pub hilly: bool,
}

impl Default for World {
    fn default() -> Self {
        Self {
            editions: vec![edition()],
            ridge_ft: 0.0,
            obstacles: Vec::new(),
            airspaces: Vec::new(),
            more: Vec::new(),
            airways: Vec::new(),
            hilly: false,
        }
    }
}

impl World {
    fn points(&self) -> Vec<NavPoint> {
        let mut points = vec![
            point("KTST", PointKind::Airport, 0.0, 0.0),
            point("KFAR", PointKind::Airport, 0.0, 60.0),
            point("TSV", PointKind::Vor, 180.0, 10.0),
            point("ALPHA", PointKind::Fix, 270.0, 30.0),
            point("BRAVO", PointKind::Fix, 270.0, 20.0),
            point("CHARL", PointKind::Fix, 315.0, 25.0),
        ];
        points.extend(self.more.iter().cloned());
        points
    }

    /// A country with towns, other airports, airways, airspaces and hills.
    #[must_use]
    pub fn country() -> Self {
        let mut world = Self {
            obstacles: country::obstacles(),
            airspaces: country::airspaces(),
            more: country::points(),
            hilly: true,
            ..Self::default()
        };
        world.airways = charted::airways(&world.points());
        world
    }
}

impl NavDb for World {
    fn editions(&self) -> Vec<Edition> {
        self.editions.clone()
    }
    fn airport(&self, ident: &str) -> Option<Airport> {
        let point = self
            .points()
            .into_iter()
            .find(|p| p.ident == ident && p.kind == PointKind::Airport)?;
        Some(country::airport(point))
    }
    fn named(&self, ident: &str, _near: LatLon) -> Vec<NavPoint> {
        let named = |p: &NavPoint| p.ident == ident;
        self.points().into_iter().filter(named).collect()
    }
    fn starting_with(&self, prefix: &str, _near: LatLon, limit: usize) -> Vec<NavPoint> {
        let starts = |p: &NavPoint| p.ident.starts_with(prefix);
        self.points()
            .into_iter()
            .filter(starts)
            .take(limit)
            .collect()
    }
    fn searching(&self, text: &str, _city: bool, _near: LatLon, limit: usize) -> Vec<NavPoint> {
        let named = |p: &NavPoint| p.name.contains(text);
        let points = self.points().into_iter().filter(named);
        points.take(limit).collect()
    }
    fn nearest(&self, kind: PointKind, near: LatLon, limit: usize) -> Vec<NavPoint> {
        let mut found: Vec<_> = self
            .points()
            .into_iter()
            .filter(|p| p.kind == kind)
            .collect();
        found.sort_by(|a, b| a.at.distance_nm(near).total_cmp(&b.at.distance_nm(near)));
        found.truncate(limit);
        found
    }
    fn within(&self, corners: [LatLon; 2], kinds: &[PointKind], limit: usize) -> Vec<NavPoint> {
        let [low, high] = corners;
        let inside = |p: &NavPoint| {
            (low.lat_deg..=high.lat_deg).contains(&p.at.lat_deg)
                && (low.lon_deg..=high.lon_deg).contains(&p.at.lon_deg)
                && kinds.contains(&p.kind)
        };
        let points = self.points().into_iter().filter(inside);
        points.take(limit).collect()
    }
    fn airport_marks(&self, corners: [LatLon; 2], limit: usize) -> Vec<AirportMark> {
        let points = self.within(corners, &[PointKind::Airport], limit);
        let airports = points.into_iter().map(country::airport);
        let known = airports.map(|airport| {
            let instrument = airport.point.towered;
            AirportMark::of(&airport, instrument)
        });
        known
            .chain(charted::others().filter(|_| self.hilly))
            .collect()
    }
    fn navaid_marks(&self, corners: [LatLon; 2], limit: usize) -> Vec<NavaidMark> {
        let points = self.within(corners, &[PointKind::Vor, PointKind::Ndb], limit);
        let stations = charted::stations().filter(|_| self.hilly);
        let ranges = points.into_iter().map(charted::navaid);
        ranges.chain(stations).collect()
    }
    fn procedures(&self, _ident: &str) -> Vec<ProcedureHead> {
        let head = |key: &str, title: &str, guidance| ProcedureHead {
            key: key.to_owned(),
            title: title.to_owned(),
            kind: ProcedureKind::Approach,
            runway: Some("09".to_owned()),
            guidance,
            transitions: vec!["ALPHA".to_owned()],
        };
        vec![
            head("I09", "ILS 09", ApproachGuidance::Ils),
            head("R09", "RNAV 09", ApproachGuidance::Lpv),
        ]
    }
    fn procedure(&self, _: &str, _: &str, transition: Option<&str>) -> Vec<ProcedureFix> {
        let fix = |ident: &str, course, nm, role| ProcedureFix {
            point: point(ident, PointKind::Fix, course, nm),
            limit: None,
            role,
        };
        let mut fixes = vec![
            fix("INTER", 270.0, 12.0, FixRole::Enroute),
            fix("FINAL", 270.0, 6.5, FixRole::Final),
            fix("RW09", 270.0, 0.5, FixRole::MissedApproachPoint),
            fix("MISSD", 90.0, 8.0, FixRole::Missed),
        ];
        if transition.is_some() {
            fixes.insert(0, fix("ALPHA", 270.0, 30.0, FixRole::Initial));
        }
        fixes
    }
    fn airway_through(&self, route: &str, _through: &str) -> Vec<NavPoint> {
        self.airway(route, "CHARL", "TSV")
    }
    fn airway_legs(&self, _: LatLon, _: f64, level: AirwayLevel, _: usize) -> Vec<AirwayLeg> {
        let of_level = |leg: &&AirwayLeg| leg.level == level;
        self.airways.iter().filter(of_level).cloned().collect()
    }
    fn airway(&self, route: &str, from: &str, to: &str) -> Vec<NavPoint> {
        if route != "V1" || from != "CHARL" || to != "TSV" {
            return Vec::new();
        }
        ["CHARL", "BRAVO", "TSV"]
            .iter()
            .flat_map(|ident| self.named(ident, FIELD))
            .collect()
    }
    fn airspaces(&self, _near: LatLon, _radius_nm: f64) -> Vec<Airspace> {
        self.airspaces.clone()
    }
    fn airspace_frequencies(&self, space: &Airspace) -> Vec<AirportFrequency> {
        let agency = space.agency.as_deref();
        agency.map_or_else(Vec::new, country::controllers)
    }
    fn obstacles(&self, _near: LatLon, _radius_nm: f64) -> Vec<Obstacle> {
        self.obstacles.clone()
    }
    fn terrain_ft(&self, at: LatLon) -> Option<f64> {
        if self.hilly {
            return Some(country::ground_ft(at));
        }
        let east = at.lon_deg > FIELD.moved(90.0, 10.0).lon_deg;
        Some(if east { self.ridge_ft } else { FIELD_FT })
    }
    fn variation_deg(&self, _at: LatLon) -> f64 {
        VARIATION_DEG
    }
}
