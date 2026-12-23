//! What is on the map.

use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{
    Airport, AirportMark, Airspace, AirwayLeg, AirwayLevel, NavDb, NavPoint, NavaidMark, Obstacle,
    PointKind,
};

use super::super::detail::Shows;
use super::super::state::Sight;

/// Seconds what is on the map holds.
const MAP_S: f64 = 10.0;
/// The most of each kind on the map.
const AIRPORTS: usize = 90;
const NAVAIDS: usize = 40;
const FIXES: usize = 80;
const VISUAL_POINTS: usize = 30;
const AIRWAY_LEGS: usize = 300;
/// The part of half the map's width an airspace must span to be seen.
const VISIBLE: f64 = 0.03;

/// What is on the map.
#[derive(Debug, Clone, Default)]
pub(crate) struct Around {
    key: Option<([i64; 2], f64, Shows)>,
    at_s: f64,
    /// The airports by what a chart marks them with.
    pub(crate) marks: Vec<AirportMark>,
    /// The same airports whole, where the map shows their runways.
    pub(crate) airports: Vec<Airport>,
    pub(crate) navaids: Vec<NavaidMark>,
    /// Intersections and visual reporting points.
    pub(crate) fixes: Vec<NavPoint>,
    /// The low ones first.
    pub(crate) airways: Vec<AirwayLeg>,
    pub(crate) airspaces: Vec<Airspace>,
    pub(crate) obstacles: Vec<Obstacle>,
}

impl Around {
    /// All the points with a symbol of their own.
    pub(crate) fn with_symbols(&self) -> impl Iterator<Item = &NavPoint> {
        let airports = self.marks.iter().map(|mark| &mark.point);
        let navaids = self.navaids.iter().map(|mark| &mark.point);
        airports.chain(navaids).chain(&self.fixes)
    }

    /// Asks again for what `shows` lets the map show, when it is no longer known.
    pub(super) fn refresh(&mut self, sight: Sight, shows: Shows, db: &dyn NavDb, now_s: f64) {
        let Sight {
            centre, reach_nm, ..
        } = sight;
        // The place in tenths of the range, so small moves ask nothing.
        let step_deg = (reach_nm / 60.0 / 4.0).max(1e-4);
        let place = [
            (centre.lat_deg / step_deg).round() as i64,
            (centre.lon_deg / step_deg).round() as i64,
        ];
        let key = Some((place, reach_nm, shows));
        if key == self.key && now_s - self.at_s < MAP_S {
            return;
        }
        self.key = key;
        self.at_s = now_s;
        // Past the corners, so a turn of the map uncovers nothing empty.
        let reach = reach_nm * 1.8;
        let corners =
            [225.0, 45.0].map(|course| centre.moved(course, reach * std::f64::consts::SQRT_2));
        self.airways = [AirwayLevel::Low, AirwayLevel::High]
            .into_iter()
            .filter(|level| shows.airways(*level))
            .flat_map(|level| db.airway_legs(centre, reach, level, AIRWAY_LEGS))
            .collect();
        self.points(corners, &shows, db);
        self.airspaces = db.airspaces(centre, reach);
        self.airspaces.retain(|space| {
            shows.airspace(space.class) && spans(&space.outline) > reach_nm * VISIBLE
        });
        self.obstacles = if shows.obstacles() {
            db.obstacles(centre, reach)
        } else {
            Vec::new()
        };
    }

    fn points(&mut self, corners: [LatLon; 2], shows: &Shows, db: &dyn NavDb) {
        self.marks = if shows.airports() {
            db.airport_marks(corners, AIRPORTS)
        } else {
            Vec::new()
        };
        self.marks.retain(|mark| shows.airport(mark));
        self.airports = if shows.runways() {
            let idents = self.marks.iter().map(|mark| &mark.point.ident);
            idents.filter_map(|ident| db.airport(ident)).collect()
        } else {
            Vec::new()
        };
        // A map of airways shows the points they lead through.
        let mut through: Vec<&NavPoint> = self.airways.iter().flat_map(|leg| &leg.ends).collect();
        through.sort_unstable_by_key(|point| &point.ident);
        through.dedup_by_key(|point| &point.ident);
        let is_through = |ident: &String| {
            let found = through.binary_search_by_key(&ident, |point| &point.ident);
            found.is_ok()
        };
        self.navaids = if shows.navaids() || !through.is_empty() {
            db.navaid_marks(corners, NAVAIDS)
        } else {
            Vec::new()
        };
        self.navaids
            .retain(|mark| shows.navaid(mark) || is_through(&mark.point.ident));
        let kinds = [
            (PointKind::VisualPoint, VISUAL_POINTS),
            (PointKind::Fix, FIXES),
        ];
        self.fixes = kinds
            .into_iter()
            .filter(|(kind, _)| shows.place(*kind))
            .flat_map(|(kind, limit)| db.within(corners, &[kind], limit))
            .filter(|point| !is_through(&point.ident))
            .collect();
        let fixes = through.iter().filter(|point| point.kind == PointKind::Fix);
        self.fixes.extend(fixes.map(|point| (*point).clone()));
    }

    /// Every point on the map.
    pub(crate) fn points_shown(&self) -> impl Iterator<Item = &NavPoint> {
        let airports = self.marks.iter().map(|mark| &mark.point);
        let navaids = self.navaids.iter().map(|mark| &mark.point);
        airports.chain(navaids).chain(&self.fixes)
    }
}

/// About how far an outline spans, nautical miles.
fn spans(outline: &[LatLon]) -> f64 {
    let Some(first) = outline.first() else {
        return 0.0;
    };
    let far = |at: &LatLon| {
        let east = (at.lon_deg - first.lon_deg) * first.lat_deg.to_radians().cos();
        (at.lat_deg - first.lat_deg).hypot(east) * 60.0
    };
    outline.iter().map(far).fold(0.0, f64::max)
}
