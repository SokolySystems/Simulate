//! Navaids, fixes, small airfields and radio sites from a waypoint pack.

#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use flightbag_core::waypoints::{FLAG_APT_HAS_FUEL, FLAG_FIX_CNF};
use flightbag_core::{
    AgencyFreqSite, AirportDatabase, CommFrequencyRole, CommIndex, NavPointKind, NavPointRecord,
    SimWptIndex,
};
use sim3x_avionics::earth::LatLon;
use sim3x_avionics::navdata::{NavPoint, PointKind};

use crate::airports::by_code_at;
use crate::marks::Reading;
use crate::places::Place;

const FEET_PER_RUNWAY_UNIT: f64 = 100.0;

/// What a waypoint pack adds to the embedded airports.
#[derive(Debug, Default)]
pub(crate) struct Supplement {
    pub(crate) places: Vec<Place>,
    /// Embedded airports that sell fuel.
    pub(crate) fuelled: BTreeSet<String>,
    /// What a chart tells of its airports and navaids.
    pub(crate) marks: Reading,
}

/// What `pack` adds to `airports`.
pub(crate) fn supplement(pack: &SimWptIndex, airports: &AirportDatabase) -> Supplement {
    let mut added = Supplement::default();
    for record in pack.records() {
        let at = LatLon::new(record.lat_deg, record.lon_deg);
        if record.kind == NavPointKind::Airport
            && let Some(known) = by_code_at(airports, &record.ident, at)
        {
            if record.flags & FLAG_APT_HAS_FUEL != 0 {
                added.fuelled.insert(known.ids.primary.to_string());
            }
            let ident = known.ids.primary.to_string();
            added.marks.airport(ident, record);
            continue;
        }
        let Some(place) = place(record, at) else {
            continue;
        };
        // The avionics would offer the others to an aeroplane as airports.
        match record.kind {
            NavPointKind::Heliport | NavPointKind::SeaplaneBase => {
                added.marks.landing_place(place.point, record);
                continue;
            }
            NavPointKind::Airport => added.marks.airport(record.ident.clone(), record),
            _ => added.marks.navaid(&place.point, record),
        }
        added.places.push(place);
    }
    if let Some(comms) = pack.comms() {
        added.places.extend(radio_sites(comms));
    }
    added
}

fn place(record: &NavPointRecord, at: LatLon) -> Option<Place> {
    let kind = match record.kind {
        NavPointKind::Airport | NavPointKind::Heliport | NavPointKind::SeaplaneBase => {
            PointKind::Airport
        }
        NavPointKind::Vor | NavPointKind::VorDme | NavPointKind::Vortac => PointKind::Vor,
        NavPointKind::Ndb | NavPointKind::NdbDme => PointKind::Ndb,
        // A station that gives distance but no radial is no range a pilot can fly, yet
        // airways and procedures still use its place.
        NavPointKind::Dme | NavPointKind::Tacan | NavPointKind::Fix => PointKind::Fix,
        NavPointKind::VfrWaypoint => PointKind::VisualPoint,
        NavPointKind::PlanetarySite => return None,
    };
    let (name, city, khz) = describe(record);
    Some(Place {
        point: NavPoint {
            ident: record.ident.clone(),
            name,
            region: record.state.clone(),
            kind,
            at,
            elevation_ft: None,
            khz,
            longest_runway_ft: (kind == PointKind::Airport && record.aux1 > 0)
                .then(|| f64::from(record.aux1) * FEET_PER_RUNWAY_UNIT),
            towered: false,
        },
        city,
        unlisted: kind == PointKind::Airport || record.flags & FLAG_FIX_CNF != 0,
    })
}

/// The name, the city and the frequency a record's one line of description holds.
fn describe(record: &NavPointRecord) -> (String, String, Option<u32>) {
    match record.kind {
        NavPointKind::Airport | NavPointKind::Heliport | NavPointKind::SeaplaneBase => {
            match record.name.rsplit_once(" - ") {
                Some((name, city)) => (name.to_owned(), city.to_owned(), None),
                None => (record.name.clone(), String::new(), None),
            }
        }
        // A fix is described by the centre that controls it, which is no name.
        NavPointKind::Fix | NavPointKind::VfrWaypoint => (String::new(), String::new(), None),
        _ => match station(&record.name) {
            Some((name, khz)) => (name.to_owned(), String::new(), Some(khz)),
            None => (record.name.clone(), String::new(), None),
        },
    }
}

/// Splits `Dupont (114 MHz)` into its name and its frequency in kilohertz.
fn station(described: &str) -> Option<(&str, u32)> {
    let (name, tuned) = described.strip_suffix(')')?.rsplit_once(" (")?;
    let (number, unit) = tuned.split_once(' ')?;
    let khz_per_unit = match unit {
        "MHz" => 1_000.0,
        "kHz" => 1.0,
        _ => return None,
    };
    let khz = (number.parse::<f64>().ok()? * khz_per_unit).round();
    (khz > 0.0 && khz < 1e6).then_some((name, khz as u32))
}

/// The remote radios of the en route centres and of the flight service stations.
fn radio_sites(comms: &CommIndex) -> impl Iterator<Item = Place> + '_ {
    let kinds = [
        (CommFrequencyRole::Center, PointKind::Centre),
        (CommFrequencyRole::Fss, PointKind::FlightService),
    ];
    comms.agency_sites.iter().flat_map(move |site| {
        kinds
            .into_iter()
            .filter_map(|(role, kind)| radio_site(site, role, kind))
    })
}

fn radio_site(site: &AgencyFreqSite, role: CommFrequencyRole, kind: PointKind) -> Option<Place> {
    let civil = || {
        site.frequencies
            .iter()
            .filter(|record| record.role == role && record.freq_khz > 0 && record.is_vhf())
    };
    // A centre works low and high sectors from one site; this flight deck flies low ones.
    let tuned = civil()
        .find(|record| record.sector.to_uppercase().contains("LOW"))
        .or_else(|| civil().next())?;
    Some(Place {
        point: NavPoint {
            ident: site.agency_id.clone(),
            name: site.agency_name.clone(),
            region: String::new(),
            kind,
            at: LatLon::new(site.lat_deg, site.lon_deg),
            elevation_ft: None,
            khz: Some(tuned.freq_khz),
            longest_runway_ft: None,
            towered: false,
        },
        city: String::new(),
        unlisted: false,
    })
}
