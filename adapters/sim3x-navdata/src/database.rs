//! The database itself: one value over all the parts.

#[cfg(test)]
mod real_files;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::sync::Arc;

use flightbag_core::{AirportDatabase, CommIndex, SimWptIndex};
use flightdeck_map::cifp::CifpDatabase;
use sim3x_avionics::earth::{FEET_PER_METRE, LatLon};
use sim3x_avionics::navdata::{
    AIRPORTS_JUDGED, Airport, AirportCriteria, AirportFrequency, AirportMark, Airspace, AirwayLeg,
    AirwayLevel, Database, Edition, NavDb, NavPoint, NavaidMark, Obstacle, PointKind, ProcedureFix,
    ProcedureHead, Surface, UserSymbol,
};
use world_core::{DecimalYear, GeodeticPosition};

use crate::airports;
use crate::airspace::Airspaces;
use crate::airways::{AirwayFix, Airways};
use crate::editions;
use crate::error::NavDataError;
use crate::grid::Bounds;
use crate::landings::Landings;
use crate::marks::Navaids;
use crate::navaids::{self, Supplement};
use crate::obstacles::Obstacles;
use crate::parts::Parts;
use crate::places::Places;
use crate::procedures::{Procedures, ServiceLevels, Step};
use crate::terrain::TerrainHeights;

/// The years the magnetic model holds for. Outside them its nearest year is used.
const MAGNETIC_YEARS: [f64; 2] = [2025.0, 2029.99];

/// The navigation database of the Sim3X flight deck. See the crate for what it holds.
///
/// ```no_run
/// use sim3x_avionics::earth::LatLon;
/// use sim3x_avionics::navdata::NavDb;
/// use sim3x_navdata::Sim3xNavDb;
///
/// let db = Sim3xNavDb::open(&["target/ipad-bundle-resources".into()]);
/// let approaches = db.procedures("KILG");
/// let near = db.nearest(sim3x_avionics::navdata::PointKind::Airport, LatLon::new(39.7, -75.6), 5);
/// ```
#[derive(Clone)]
pub struct Sim3xNavDb {
    airports: Arc<AirportDatabase>,
    places: Places,
    landings: Landings,
    navaids: Navaids,
    comms: Option<CommIndex>,
    procedures: Option<Procedures>,
    airways: Airways,
    airspaces: Airspaces,
    obstacles: Obstacles,
    terrain: Option<Arc<dyn TerrainHeights>>,
    year: DecimalYear,
    editions: Vec<Edition>,
    missing: Vec<Database>,
}

impl std::fmt::Debug for Sim3xNavDb {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sim3xNavDb")
            .field("airports", &self.airports.len())
            .field("airspaces", &self.airspaces.len())
            .field("obstacles", &self.obstacles.len())
            .field("terrain", &self.terrain.is_some())
            .field("editions", &self.editions)
            .finish_non_exhaustive()
    }
}

impl Default for Sim3xNavDb {
    /// The database of the embedded airports alone.
    fn default() -> Self {
        Self::build(Parts::default()).0
    }
}

impl Sim3xNavDb {
    /// Builds a database from `parts`.
    ///
    /// # Errors
    ///
    /// A part that is given is damaged, or the service levels are of another cycle than
    /// the procedures. The error is that of the first such part.
    pub fn new(parts: Parts) -> Result<Self, NavDataError> {
        let (db, problems) = Self::build(parts);
        problems.into_iter().next().map_or(Ok(db), Err)
    }

    /// Builds a database from the files in `directories`, each taken from the first that
    /// has it: `nasr_waypoints.bin`, `cifp_procedures.bin`, `airspace.pmtiles`, and the
    /// FAA's own `FAACIFP18` and `DOF.DAT`. What is missing or damaged is logged, and the
    /// database does without it.
    #[must_use]
    pub fn open(directories: &[PathBuf]) -> Self {
        Self::from_parts_that_read(Parts::find(directories))
    }

    /// Builds a database from those of `parts` that are sound, and logs the others.
    #[must_use]
    pub fn from_parts_that_read(parts: Parts) -> Self {
        let (db, problems) = Self::build(parts);
        for problem in &problems {
            tracing::warn!(
                error = problem as &dyn std::error::Error,
                "navigation data left out"
            );
        }
        db
    }

    /// The database of the parts that can be read, and what is wrong with the others.
    fn build(parts: Parts) -> (Self, Vec<NavDataError>) {
        let mut problems = Vec::new();
        let mut editions: Vec<Edition> =
            editions::of_airports(&parts.airports).into_iter().collect();

        let pack = parts.waypoints.and_then(|bytes| {
            let read = SimWptIndex::from_bytes(&bytes);
            let read = read.ok_or(NavDataError::Waypoints { bytes: bytes.len() });
            sound(read, &mut problems)
        });
        let supplement = pack.as_ref().map_or_else(Supplement::default, |pack| {
            let cycle = parts.waypoint_cycle.unwrap_or_default();
            editions.push(editions::of_cycle("Navaids and Fixes", &cycle));
            navaids::supplement(pack, &parts.airports)
        });
        let landings = pack.as_ref().map_or_else(Landings::default, |pack| {
            Landings::read(pack, &parts.airports)
        });
        let mut places: Vec<_> = airports::places(&parts.airports).collect();
        places.extend(supplement.places);

        let levels = parts
            .service_levels
            .and_then(|text| sound(ServiceLevels::read(&text), &mut problems));
        let (procedures, airways) = parts
            .procedures
            .and_then(|bytes| sound(read_procedures(bytes), &mut problems))
            .map_or_else(Default::default, |(pack, airways)| {
                let cycle = pack.metadata().airac_code;
                let levels = levels.and_then(|read| sound(read.of_cycle(&cycle), &mut problems));
                editions.push(editions::of_cycle("Procedures and Airways", &cycle));
                (Some(Procedures::new(pack, levels)), airways)
            });

        let airspaces = parts
            .airspace
            .and_then(|bytes| sound(Airspaces::read(&bytes), &mut problems))
            .inspect(|read| editions.push(editions::of_cycle("Airspace", read.cycle())))
            .unwrap_or_default();
        let obstacles = parts
            .obstacles
            .and_then(|text| sound(Obstacles::read(&text), &mut problems))
            .inspect(|read| editions.push(read.edition()));

        let installed = [
            (Database::Navigation, pack.is_some()),
            (Database::Terrain, parts.terrain.is_some()),
            (Database::Obstacle, obstacles.is_some()),
        ];
        let absent = installed.into_iter().filter(|(_, there)| !there);

        let date = parts
            .date_unix_s
            .or_else(|| editions::airports_effective(&parts.airports));
        let year = date.map_or(MAGNETIC_YEARS[0], |date| {
            let [first, last] = MAGNETIC_YEARS;
            DecimalYear::from_unix_seconds(date).0.clamp(first, last)
        });
        let db = Self {
            places: Places::new(places),
            landings,
            navaids: supplement.marks.into(),
            comms: pack.and_then(|pack| pack.comms().cloned()),
            procedures,
            airways,
            airspaces,
            obstacles: obstacles.unwrap_or_default(),
            terrain: parts.terrain,
            year: DecimalYear(year),
            editions,
            missing: absent.map(|(database, _)| database).collect(),
            airports: parts.airports,
        };
        (db, problems)
    }

    /// The fix of a procedure or an airway, with all the database has on it.
    fn describe(&self, ident: &str, kind: PointKind, at: LatLon) -> NavPoint {
        match self.places.called_at(ident, at) {
            // The place stays the one the route is coded with.
            Some(place) => NavPoint {
                at,
                ..place.point.clone()
            },
            None => NavPoint {
                ident: ident.to_owned(),
                name: String::new(),
                region: String::new(),
                kind,
                at,
                elevation_ft: None,
                khz: None,
                longest_runway_ft: None,
                towered: false,
                symbol: UserSymbol::Waypoint,
            },
        }
    }

    fn airway_point(&self, fix: &AirwayFix) -> NavPoint {
        self.describe(&fix.ident, PointKind::Fix, fix.at)
    }

    fn procedure_fix(&self, airport: &str, step: Step) -> ProcedureFix {
        let mut point = self.describe(&step.ident, step.kind, step.at);
        if step.kind == PointKind::Runway {
            point.elevation_ft = self.threshold_ft(airport, &step.ident);
        }
        ProcedureFix {
            point,
            limit: step.limit,
            role: step.role,
        }
    }

    /// The height of the threshold of the runway a fix such as `RW27` stands on.
    fn threshold_ft(&self, airport: &str, fix: &str) -> Option<f64> {
        let runway = fix.strip_prefix("RW")?;
        let ends = &airports::by_code(&self.airports, airport)?.runways;
        ends.iter()
            .flat_map(|runway| &runway.ends)
            .find(|end| end.designator.as_str() == runway)
            .map(|end| f64::from(end.elevation_msl_m) * FEET_PER_METRE)
    }

    /// The code an airport goes by here, from any code it answers to.
    fn airport_ident(&self, code: &str) -> String {
        airports::by_code(&self.airports, code)
            .map_or_else(|| code.to_owned(), |record| record.ids.primary.to_string())
    }

    /// The nearest embedded airport, however far.
    fn nearest_record(&self, at: LatLon) -> Option<&flightbag_core::AirportRecord> {
        let nearest = self.places.nearest(PointKind::Airport, at, 1);
        airports::by_code(&self.airports, &nearest.first()?.ident)
    }

    /// The height of the ground, or as near to it as an airport can tell.
    fn ground_ft(&self, at: LatLon) -> f64 {
        self.terrain_ft(at)
            .or_else(|| Some(f64::from(self.nearest_record(at)?.elevation_msl_m) * FEET_PER_METRE))
            .unwrap_or_default()
    }
}

/// Keeps what was read, or sets aside why it was not.
fn sound<T>(read: Result<T, NavDataError>, problems: &mut Vec<NavDataError>) -> Option<T> {
    read.map_err(|problem| problems.push(problem)).ok()
}

fn read_procedures(bytes: Vec<u8>) -> Result<(CifpDatabase, Airways), NavDataError> {
    let size = bytes.len();
    let airways = Airways::read(&bytes);
    CifpDatabase::from_bytes(bytes)
        .zip(airways)
        .ok_or(NavDataError::Procedures { bytes: size })
}

impl NavDb for Sim3xNavDb {
    fn editions(&self) -> Vec<Edition> {
        self.editions.clone()
    }

    fn missing(&self) -> Vec<Database> {
        self.missing.clone()
    }

    fn airport(&self, ident: &str) -> Option<Airport> {
        let ident = ident.trim().to_ascii_uppercase();
        let comms = self.comms.as_ref();
        let mut airport = if let Some(record) = airports::by_code(&self.airports, &ident) {
            airports::airport(record, comms)
        } else {
            let mut called = self.places.called(&ident);
            let place = called
                .find(|place| place.point.kind == PointKind::Airport)
                .or_else(|| self.landings.others().called(&ident).next())?;
            airports::unsurveyed(place, comms)
        };
        self.landings.complete(&mut airport);
        Some(airport)
    }

    fn named(&self, ident: &str, near: LatLon) -> Vec<NavPoint> {
        let ident = ident.trim().to_ascii_uppercase();
        let mut found = self.places.named(&ident, near);
        found.extend(self.landings.others().named(&ident, near));
        found
    }

    fn starting_with(&self, prefix: &str, near: LatLon, limit: usize) -> Vec<NavPoint> {
        let prefix = prefix.trim().to_ascii_uppercase();
        self.places.starting_with(&prefix, near, limit)
    }

    fn searching(&self, text: &str, city: bool, near: LatLon, limit: usize) -> Vec<NavPoint> {
        self.places.searching(text, city, near, limit)
    }

    fn nearest(&self, kind: PointKind, near: LatLon, limit: usize) -> Vec<NavPoint> {
        self.places.nearest(kind, near, limit)
    }

    fn nearest_airports(
        &self,
        near: LatLon,
        criteria: &AirportCriteria,
        limit: usize,
    ) -> Vec<Airport> {
        let mut points = self.places.nearest_measured(near, AIRPORTS_JUDGED);
        let others = self.landings.others();
        points.extend(others.nearest(PointKind::Airport, near, AIRPORTS_JUDGED));
        points.sort_by(|a, b| a.at.distance_nm(near).total_cmp(&b.at.distance_nm(near)));
        let airports = points.iter().filter_map(|point| self.airport(&point.ident));
        let admitted = airports.filter(|airport| criteria.admit(airport));
        admitted.take(limit).collect()
    }

    fn within(&self, corners: [LatLon; 2], kinds: &[PointKind], limit: usize) -> Vec<NavPoint> {
        let [sw, ne] = corners;
        self.places.within(&Bounds::between(sw, ne), kinds, limit)
    }

    fn airport_marks(&self, corners: [LatLon; 2], limit: usize) -> Vec<AirportMark> {
        let points = self.within(corners, &[PointKind::Airport], limit);
        let mut marks: Vec<AirportMark> = points
            .iter()
            .filter_map(|point| {
                let airport = self.airport(&point.ident)?;
                let approaches = self.procedures.as_ref();
                let instrument = approaches.is_some_and(|all| all.has_approach(&point.ident));
                let mut mark = AirportMark::of(&airport, instrument);
                if mark.surface == Surface::Unknown && point.longest_runway_ft.is_some() {
                    mark.surface = self.landings.surface(&point.ident);
                }
                Some(mark)
            })
            .collect();
        let [sw, ne] = corners;
        let room = limit.saturating_sub(marks.len());
        marks.extend(self.landings.marks(&Bounds::between(sw, ne), room));
        marks
    }

    fn navaid_marks(&self, corners: [LatLon; 2], limit: usize) -> Vec<NavaidMark> {
        let [sw, ne] = corners;
        self.navaids.within(&Bounds::between(sw, ne), limit)
    }

    fn procedures(&self, ident: &str) -> Vec<ProcedureHead> {
        let ident = self.airport_ident(ident);
        self.procedures
            .as_ref()
            .map(|procedures| procedures.heads(&ident))
            .unwrap_or_default()
    }

    fn procedure(&self, ident: &str, key: &str, transition: Option<&str>) -> Vec<ProcedureFix> {
        let ident = self.airport_ident(ident);
        let steps = self
            .procedures
            .as_ref()
            .map(|procedures| procedures.steps(&ident, key, transition))
            .unwrap_or_default();
        steps
            .into_iter()
            .map(|step| self.procedure_fix(&ident, step))
            .collect()
    }

    fn airway_through(&self, route: &str, through: &str) -> Vec<NavPoint> {
        let fixes = self.airways.through(route, through);
        fixes.iter().map(|fix| self.airway_point(fix)).collect()
    }

    fn airway_legs(
        &self,
        near: LatLon,
        radius_nm: f64,
        level: AirwayLevel,
        limit: usize,
    ) -> Vec<AirwayLeg> {
        let legs = self.airways.legs_near(near, radius_nm, level, limit);
        legs.into_iter()
            .map(|leg| AirwayLeg {
                level,
                ends: leg.ends.each_ref().map(|fix| self.airway_point(fix)),
                minimum_ft: leg.ends.first().and_then(|from| from.minimum_ft),
                route: leg.route,
            })
            .collect()
    }

    fn airway(&self, route: &str, from: &str, to: &str) -> Vec<NavPoint> {
        let fixes = self.airways.between(route, from, to);
        fixes.iter().map(|fix| self.airway_point(fix)).collect()
    }

    fn airspaces(&self, near: LatLon, radius_nm: f64) -> Vec<Airspace> {
        self.airspaces
            .near(near, radius_nm, |at| self.ground_ft(at))
    }

    fn airspace_frequencies(&self, space: &Airspace) -> Vec<AirportFrequency> {
        self.airspaces.frequencies(space)
    }

    fn obstacles(&self, near: LatLon, radius_nm: f64) -> Vec<Obstacle> {
        self.obstacles.near(near, radius_nm)
    }

    fn terrain_ft(&self, at: LatLon) -> Option<f64> {
        self.terrain.as_ref()?.height_msl_ft(at)
    }

    fn variation_deg(&self, at: LatLon) -> f64 {
        let position = GeodeticPosition::wgs84(at.lat_deg, at.lon_deg, 0.0);
        match world_geomag::wmm2025(position, self.year) {
            Ok(field) => field.declination_deg,
            Err(error) => {
                tracing::debug!(%error, at.lat_deg, at.lon_deg, "no magnetic field");
                self.nearest_record(at)
                    .map_or(0.0, |record| f64::from(record.mag_var_deg))
            }
        }
    }
}
