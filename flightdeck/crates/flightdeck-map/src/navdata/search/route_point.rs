//! Finds the one point that a word of a route names.

use flightbag::AirportRecord;
use flightdeck_ownship::planet::PlanetaryReference;
use great_circle::{LatLon, Sphere};
use serde::{Deserialize, Serialize};

use crate::flight_plan::{FlightPlanWaypoint, WaypointKind};
use crate::navdata::NavdataStore;
use crate::navdata::simwpt::{NavPointKind, SimWptIndex};
use crate::navdata::symbology::{
    AeroChartStyle, ClassifiedNavFeature, classify_record, is_legacy_vot_record, planetary_sites,
};

use super::{airport_record_feature, parse_coordinate_or_pbd};

/// Records of one identifier that are compared.
const MAX_NAMESAKES: usize = 200;
/// Aids of one place share a name, such as the VOR and the beacon of an airport.
const ONE_PLACE_NM: f64 = 25.0;
/// Two records this close together are the same airport.
const SAME_AIRPORT_NM: f64 = 10.0;

/// A point that the pilot has saved.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UserPoint {
    /// Stable key of the point.
    pub key: String,
    /// Identifier that the pilot gave it.
    pub ident: String,
    /// Name that the pilot gave it.
    pub name: String,
    /// Latitude in degrees.
    pub latitude_deg: f64,
    /// East-positive longitude in degrees.
    pub longitude_deg: f64,
    /// Elevation in metres above the datum of the body.
    pub altitude_datum_m: f64,
}

/// How the words of a route are looked up.
#[derive(Clone, Copy, Debug)]
pub struct RoutePointSearch<'a> {
    /// Whether only the published designator names a point. The text of a flight plan has no other
    /// names. A pilot may type an airline code or leave out the `K` of an airport.
    pub is_exact: bool,
    /// Points that the pilot has saved on this body.
    pub user_points: &'a [UserPoint],
    /// Whether airports, navaids and fixes may be looked up.
    pub can_use_navdata: bool,
    /// Unix time that the navigation data has to be valid at.
    pub now_utc_s: f64,
}

impl NavdataStore {
    /// The point that `word` names: a position, a point on a radial, an airport, a navaid, a fix or a
    /// saved point. The one nearest to `near` when several have that name.
    #[must_use]
    pub fn route_point(
        &self,
        planet: &PlanetaryReference,
        word: &str,
        near: Option<(f64, f64)>,
        search: &RoutePointSearch<'_>,
    ) -> Option<FlightPlanWaypoint> {
        let word = word.trim().to_ascii_uppercase();
        if word.is_empty() {
            return None;
        }
        let is_earth = planet.is_earth_wgs84();
        let index = self
            .index
            .as_ref()
            .filter(|_| is_earth && search.can_use_navdata && self.is_valid_at(search.now_utc_s));
        let db = flightbag_airports::builtin();
        if let Some(position) = parse_coordinate_or_pbd(&word, index, db, planet, near)
            .filter(|found| found.region == "COORD" || search.can_use_navdata)
        {
            return Some(waypoint(position));
        }
        let saved = || {
            let mut points = search.user_points.iter();
            points
                .find(|point| point.ident.eq_ignore_ascii_case(&word))
                .map(saved_waypoint)
        };
        let published = || {
            if !is_earth {
                let mut sites = planetary_sites(planet).into_iter();
                return sites.find(|site| site.ident == word).map(waypoint);
            }
            search.can_use_navdata.then_some(())?;
            published_point(index, planet, &word, near, search.is_exact)
        };
        if search.is_exact {
            published().or_else(saved)
        } else {
            saved().or_else(published)
        }
    }
}

/// The published point of that name, or for a pilot's word also the airport that is meant.
fn published_point(
    index: Option<&SimWptIndex>,
    planet: &PlanetaryReference,
    word: &str,
    near: Option<(f64, f64)>,
    is_exact: bool,
) -> Option<FlightPlanWaypoint> {
    let db = flightbag_airports::builtin();
    let airport = |code: &str| {
        db.by_code(code)
            .map(|(_, record)| record)
            .filter(|record| has_designator(record, code))
            .map(|record| airport_waypoint(record, planet))
    };
    let of_index = |code: &str| {
        nearest_of_name(index?, code, planet.sphere(), near)
            .map(|found| with_surveyed_airport(found, planet))
    };
    if let Some(found) = of_index(word).or_else(|| airport(word)) {
        return Some(found);
    }
    if is_exact {
        return None;
    }
    let with_k = (word.len() == 3).then(|| format!("K{word}"));
    with_k
        .as_deref()
        .and_then(|code| of_index(code).filter(|found| found.kind == WaypointKind::Airport))
        .or_else(|| {
            db.by_code(word)
                .or_else(|| db.by_code(with_k.as_deref()?))
                .map(|(_, record)| airport_waypoint(record, planet))
        })
}

pub(super) fn has_designator(record: &AirportRecord, code: &str) -> bool {
    record.ids.primary.as_str().eq_ignore_ascii_case(code)
        || record
            .ids
            .icao
            .is_some_and(|icao| icao.as_str().eq_ignore_ascii_case(code))
}

/// The nearest record of that name, or the most prominent one of its place.
fn nearest_of_name(
    index: &SimWptIndex,
    word: &str,
    sphere: Sphere,
    near: Option<(f64, f64)>,
) -> Option<ClassifiedNavFeature> {
    let db = flightbag_airports::builtin();
    let apart_nm = |found: &ClassifiedNavFeature, (lat, lon): (f64, f64)| {
        sphere.distance_nm(LatLon::new(lat, lon), found.position())
    };
    let namesakes: Vec<ClassifiedNavFeature> = index
        .search_prefix(word, MAX_NAMESAKES)
        .into_iter()
        .filter(|record| record.ident.eq_ignore_ascii_case(word) && !is_legacy_vot_record(record))
        .map(|record| classify_record(record, db, AeroChartStyle::Base))
        .collect();
    let place = near.and_then(|near| {
        let nearest = namesakes
            .iter()
            .min_by(|a, b| apart_nm(a, near).total_cmp(&apart_nm(b, near)))?;
        Some((nearest.lat_deg, nearest.lon_deg))
    });
    namesakes
        .into_iter()
        .filter(|found| place.is_none_or(|place| apart_nm(found, place) <= ONE_PLACE_NM))
        .min_by_key(|found| found.kind.prominence_rank())
}

/// An airport with its surveyed position, elevation and runways, if they are known.
fn with_surveyed_airport(
    found: ClassifiedNavFeature,
    planet: &PlanetaryReference,
) -> FlightPlanWaypoint {
    let point = waypoint(found);
    if point.kind != WaypointKind::Airport {
        return point;
    }
    let db = flightbag_airports::builtin();
    let surveyed = db.by_code(&point.ident).filter(|(_, record)| {
        let place = LatLon::new(record.lat_deg, record.lon_deg);
        planet.sphere().distance_nm(place, point.position()) <= SAME_AIRPORT_NM
    });
    match surveyed {
        Some((_, record)) => FlightPlanWaypoint {
            region: point.region,
            ..airport_waypoint(record, planet)
        },
        None => point,
    }
}

fn airport_waypoint(record: &AirportRecord, planet: &PlanetaryReference) -> FlightPlanWaypoint {
    let above_sea = PlanetaryReference::earth_wgs84_egm96().geodetic_from_datum(
        record.lat_deg,
        record.lon_deg,
        f64::from(record.elevation_msl_m),
    );
    let point = waypoint(airport_record_feature(record));
    FlightPlanWaypoint {
        point_key: format!("apt:{}", point.ident),
        altitude_datum_m: planet.height_above_datum_m(&above_sea),
        ..point
    }
}

fn saved_waypoint(point: &UserPoint) -> FlightPlanWaypoint {
    FlightPlanWaypoint {
        point_key: point.key.clone(),
        ident: point.ident.clone(),
        kind: WaypointKind::Coordinate,
        name: point.name.clone(),
        region: "USER".to_owned(),
        latitude_deg: point.latitude_deg,
        longitude_deg: point.longitude_deg,
        altitude_datum_m: point.altitude_datum_m,
        ..FlightPlanWaypoint::default()
    }
}

fn waypoint(found: ClassifiedNavFeature) -> FlightPlanWaypoint {
    let is_position = found.tag_palette == "coord";
    FlightPlanWaypoint {
        point_key: if is_position {
            format!("coord:{}", found.ident)
        } else {
            crate::navdata::geojson::feature_key(&found)
        },
        kind: if is_position {
            WaypointKind::Coordinate
        } else {
            waypoint_kind(found.kind)
        },
        ident: found.ident,
        name: found.name,
        region: found.region,
        latitude_deg: found.lat_deg,
        longitude_deg: found.lon_deg,
        altitude_datum_m: f64::from(found.elev_ft) * 0.3048,
        runways: found.runways,
        ..FlightPlanWaypoint::default()
    }
}

const fn waypoint_kind(kind: NavPointKind) -> WaypointKind {
    match kind {
        NavPointKind::Airport | NavPointKind::Heliport | NavPointKind::SeaplaneBase => {
            WaypointKind::Airport
        }
        NavPointKind::Vortac => WaypointKind::Vortac,
        NavPointKind::VorDme => WaypointKind::VorDme,
        NavPointKind::Vor => WaypointKind::Vor,
        NavPointKind::Tacan | NavPointKind::Dme => WaypointKind::Tacan,
        NavPointKind::Ndb | NavPointKind::NdbDme => WaypointKind::Ndb,
        NavPointKind::Fix => WaypointKind::Fix,
        NavPointKind::VfrWaypoint => WaypointKind::VfrWaypoint,
        NavPointKind::PlanetarySite => WaypointKind::PlanetarySite,
    }
}
