//! Airports, their runways and their frequencies, as the embedded database has them.

use std::collections::BTreeSet;

use flightbag_core::{
    AirportDatabase, AirportRecord, CommFrequencyRecord, CommFrequencyRole, CommIndex,
    FrequencyRole, RunwayEndRecord, RunwayRecord, RunwaySurfaceKind, VgsiSystem,
};
use sim3x_avionics::earth::{FEET_PER_METRE, LatLon, METRES_PER_NM};
use sim3x_avionics::navdata::{Airport, AirportFrequency, NavPoint, PointKind, Runway, RunwayEnd};

use crate::places::Place;

/// An airport of another database is the embedded one of that code when it is no farther
/// away than this, nautical miles. Elsewhere the code means another airport.
const SAME_AIRPORT_NM: f64 = 5.0;

/// The embedded airport that answers to `code`.
pub(crate) fn by_code<'a>(airports: &'a AirportDatabase, code: &str) -> Option<&'a AirportRecord> {
    airports.by_code(code).map(|(_, record)| record)
}

/// The embedded airport that answers to `code` and lies at `at`.
pub(crate) fn by_code_at<'a>(
    airports: &'a AirportDatabase,
    code: &str,
    at: LatLon,
) -> Option<&'a AirportRecord> {
    by_code(airports, code).filter(|record| position(record).distance_nm(at) <= SAME_AIRPORT_NM)
}

/// Every embedded airport as a place.
pub(crate) fn places(airports: &AirportDatabase) -> impl Iterator<Item = Place> + '_ {
    airports.records().iter().map(|record| Place {
        point: point(record),
        city: record.municipality.to_string(),
        unlisted: record.runways.is_empty(),
    })
}

/// Everything the database has on an airport.
pub(crate) fn airport(
    record: &AirportRecord,
    comms: Option<&CommIndex>,
    fuelled: &BTreeSet<String>,
) -> Airport {
    let mut runways: Vec<Runway> = record.runways.iter().map(runway).collect();
    runways.sort_by(|a, b| b.length_ft.total_cmp(&a.length_ft));
    let point = point(record);
    let published = comms.map_or_else(Vec::new, |comms| frequencies(comms, &point.ident));
    Airport {
        city: record.municipality.to_string(),
        fuel: fuelled.contains(&point.ident),
        runways,
        frequencies: if published.is_empty() {
            embedded_frequencies(record)
        } else {
            published
        },
        point,
    }
}

/// The civil frequencies a waypoint pack publishes for the airport `ident`.
pub(crate) fn frequencies(comms: &CommIndex, ident: &str) -> Vec<AirportFrequency> {
    let mut records: Vec<&CommFrequencyRecord> = comms
        .airport_frequencies(ident)
        .iter()
        .filter(|record| record.freq_khz > 0 && record.is_vhf())
        .collect();
    records.sort_by_key(|record| record.role.sort_rank());
    distinct(records.into_iter().map(|record| AirportFrequency {
        service: record.role.code().to_owned(),
        khz: record.freq_khz,
        receive_only: matches!(
            record.role,
            CommFrequencyRole::Atis | CommFrequencyRole::Awos
        ),
    }))
}

fn embedded_frequencies(record: &AirportRecord) -> Vec<AirportFrequency> {
    distinct(record.frequencies.iter().map(|frequency| {
        // The words the waypoint pack uses, so a service reads the same from either.
        let (service, receive_only) = match frequency.role {
            FrequencyRole::Ctaf => ("CTAF", false),
            FrequencyRole::Unicom => ("UNICOM", false),
            FrequencyRole::Atis => ("ATIS", true),
            FrequencyRole::Awos => ("AWOS", true),
            FrequencyRole::Ground => ("GND", false),
            FrequencyRole::Tower => ("TWR", false),
            FrequencyRole::Approach => ("APCH", false),
            FrequencyRole::Departure => ("DEP", false),
        };
        AirportFrequency {
            service: service.to_owned(),
            khz: frequency.khz,
            receive_only,
        }
    }))
}

fn distinct(frequencies: impl Iterator<Item = AirportFrequency>) -> Vec<AirportFrequency> {
    let mut kept: Vec<AirportFrequency> = Vec::new();
    for frequency in frequencies {
        if !kept.contains(&frequency) {
            kept.push(frequency);
        }
    }
    kept
}

fn position(record: &AirportRecord) -> LatLon {
    LatLon::new(record.lat_deg, record.lon_deg)
}

fn feet(metres: f32) -> f64 {
    f64::from(metres) * FEET_PER_METRE
}

fn point(record: &AirportRecord) -> NavPoint {
    NavPoint {
        ident: record.ids.primary.to_string(),
        name: record.name.to_string(),
        region: region(record),
        kind: PointKind::Airport,
        at: position(record),
        elevation_ft: Some(feet(record.elevation_msl_m)),
        khz: None,
        longest_runway_ft: (!record.runways.is_empty()).then(|| feet(record.longest_runway_m)),
        towered: record.towered,
    }
}

/// The state of an airport in the United States, `DE`; the country of any other.
fn region(record: &AirportRecord) -> String {
    let code = record.region_code.to_string();
    match code.strip_prefix("US-") {
        Some(state) => state.to_owned(),
        None => String::from_utf8_lossy(&record.country_iso2).into_owned(),
    }
}

fn runway(record: &RunwayRecord) -> Runway {
    Runway {
        length_ft: feet(record.length_m),
        width_ft: feet(record.width_m),
        surface: surface(record.surface).to_owned(),
        lighted: record.is_lighted(),
        ends: [end(&record.ends[0]), end(&record.ends[1])],
    }
}

fn end(record: &RunwayEndRecord) -> RunwayEnd {
    let course_deg = f64::from(record.true_heading_deg);
    let displaced_nm = f64::from(record.displaced_threshold_m) / METRES_PER_NM;
    // The record has an angle for every end, a nominal one where nothing is published.
    let published = record.has_ils || record.vgsi != VgsiSystem::None;
    RunwayEnd {
        ident: record.designator.to_string(),
        threshold: LatLon::new(record.lat_deg, record.lon_deg).moved(course_deg, displaced_nm),
        course_deg,
        elevation_ft: feet(record.elevation_msl_m),
        glidepath_deg: published.then(|| f64::from(record.glidepath_deg)),
        displaced_ft: feet(record.displaced_threshold_m),
    }
}

const fn surface(kind: RunwaySurfaceKind) -> &'static str {
    match kind {
        RunwaySurfaceKind::Asphalt => "Asphalt",
        RunwaySurfaceKind::Concrete => "Concrete",
        RunwaySurfaceKind::Paved => "Paved",
        RunwaySurfaceKind::Turf => "Turf",
        RunwaySurfaceKind::Gravel => "Gravel",
        RunwaySurfaceKind::Dirt => "Dirt",
        RunwaySurfaceKind::Water => "Water",
        RunwaySurfaceKind::Unknown => "Unknown",
        RunwaySurfaceKind::PavedTurf => "Paved and turf",
    }
}
