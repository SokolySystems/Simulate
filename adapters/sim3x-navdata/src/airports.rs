//! Airports, their runways and their frequencies, as the embedded database has them.

use flightbag_core::airport::{AirportLightingPolicy, LightingSchedule};
use flightbag_core::{
    AirportDatabase, AirportRecord, CommFrequencyRecord, CommFrequencyRole, CommIndex,
    FrequencyRole, RunwayEndRecord, RunwayRecord, RunwaySurfaceKind, VgsiSystem,
};
use sim3x_avionics::earth::{FEET_PER_METRE, LatLon, METRES_PER_NM};
use sim3x_avionics::navdata::{
    Airport, AirportFrequency, NavPoint, PointKind, Runway, RunwayEnd, RunwayLights, RunwaySurface,
    Site, Usage, UserSymbol,
};

use crate::places::Place;

/// An airport of another database is the embedded one of that code when it is no farther
/// away than this, nautical miles. Elsewhere the code means another airport.
const SAME_AIRPORT_NM: f64 = 5.0;
/// The hours of a service that never closes, as the waypoint pack writes them.
const CONTINUOUS: &str = "24";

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
pub(crate) fn airport(record: &AirportRecord, comms: Option<&CommIndex>) -> Airport {
    let policy = &record.lighting;
    let runways = record.runways.iter();
    let mut runways: Vec<Runway> = runways.map(|record| runway(record, policy)).collect();
    runways.sort_by(|a, b| b.length_ft.total_cmp(&a.length_ft));
    let point = point(record);
    let published = comms.map_or_else(Vec::new, |comms| frequencies(comms, &point.ident));
    Airport {
        city: record.municipality.to_string(),
        usage: Usage::Unknown,
        site: Site::Land,
        fuel: None,
        runways,
        frequencies: if published.is_empty() {
            embedded_frequencies(record)
        } else {
            published
        },
        point,
    }
}

/// An airport of which only the waypoint pack knows.
pub(crate) fn unsurveyed(place: &Place, comms: Option<&CommIndex>) -> Airport {
    let ident = &place.point.ident;
    Airport {
        point: place.point.clone(),
        city: place.city.clone(),
        usage: Usage::Unknown,
        site: Site::Land,
        fuel: None,
        runways: Vec::new(),
        frequencies: comms.map_or_else(Vec::new, |comms| frequencies(comms, ident)),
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
    distinct(records.into_iter().map(offered))
}

/// A frequency as the avionics show it.
pub(crate) fn offered(record: &CommFrequencyRecord) -> AirportFrequency {
    AirportFrequency {
        service: service(record.role).to_owned(),
        khz: record.freq_khz,
        receive_only: matches!(
            record.role,
            CommFrequencyRole::Atis | CommFrequencyRole::Awos
        ),
        part_time: !record.hours.is_empty() && record.hours != CONTINUOUS,
        notes: notes(record),
    }
}

/// What a service is called on the frequency list of an airport.
const fn service(role: CommFrequencyRole) -> &'static str {
    match role {
        CommFrequencyRole::Atis => "ATIS",
        CommFrequencyRole::Awos => "AWOS",
        CommFrequencyRole::Clearance => "Clearance",
        CommFrequencyRole::Ground => "Ground",
        CommFrequencyRole::Tower => "Tower",
        CommFrequencyRole::Ctaf => "CTAF",
        CommFrequencyRole::Unicom => "Unicom",
        CommFrequencyRole::Multicom => "Multicom",
        CommFrequencyRole::Approach => "Approach",
        CommFrequencyRole::Departure => "Departure",
        CommFrequencyRole::Center => "Center",
        CommFrequencyRole::Fss => "FSS",
        CommFrequencyRole::Emergency => "Emergency",
        CommFrequencyRole::Other => "Other",
    }
}

/// What a frequency's record says beyond its service.
fn notes(record: &CommFrequencyRecord) -> Vec<String> {
    let hours = if record.hours == CONTINUOUS {
        "Continuous"
    } else {
        record.hours.as_str()
    };
    let told = [
        ("Call Sign", record.callsign.as_str()),
        ("Sector", record.sector.as_str()),
        ("Hours", hours),
        ("Remarks", record.remark.as_str()),
    ];
    let known = told.into_iter().filter(|(_, words)| !words.is_empty());
    known
        .map(|(what, words)| format!("{what}: {words}"))
        .collect()
}

fn embedded_frequencies(record: &AirportRecord) -> Vec<AirportFrequency> {
    distinct(record.frequencies.iter().map(|frequency| {
        let role = match frequency.role {
            FrequencyRole::Ctaf => CommFrequencyRole::Ctaf,
            FrequencyRole::Unicom => CommFrequencyRole::Unicom,
            FrequencyRole::Atis => CommFrequencyRole::Atis,
            FrequencyRole::Awos => CommFrequencyRole::Awos,
            FrequencyRole::Ground => CommFrequencyRole::Ground,
            FrequencyRole::Tower => CommFrequencyRole::Tower,
            FrequencyRole::Approach => CommFrequencyRole::Approach,
            FrequencyRole::Departure => CommFrequencyRole::Departure,
        };
        AirportFrequency {
            service: service(role).to_owned(),
            khz: frequency.khz,
            receive_only: matches!(role, CommFrequencyRole::Atis | CommFrequencyRole::Awos),
            part_time: false,
            notes: Vec::new(),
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
        symbol: UserSymbol::Waypoint,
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

fn runway(record: &RunwayRecord, policy: &AirportLightingPolicy) -> Runway {
    Runway {
        length_ft: feet(record.length_m),
        width_ft: feet(record.width_m),
        surface: surface(record.surface),
        lights: lights(record, policy),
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

const fn lights(record: &RunwayRecord, policy: &AirportLightingPolicy) -> RunwayLights {
    if !record.is_lighted() {
        return RunwayLights::None;
    }
    if let Some(khz) = policy.pcl_freq_khz {
        return RunwayLights::Piloted(khz);
    }
    match policy.schedule {
        LightingSchedule::Continuous | LightingSchedule::DuskToDawn => RunwayLights::FullTime,
        LightingSchedule::SeeRemarks => RunwayLights::PartTime,
        LightingSchedule::Unknown | LightingSchedule::None => RunwayLights::Unknown,
    }
}

const fn surface(kind: RunwaySurfaceKind) -> RunwaySurface {
    match kind {
        RunwaySurfaceKind::Asphalt | RunwaySurfaceKind::Concrete | RunwaySurfaceKind::Paved => {
            RunwaySurface::Hard
        }
        RunwaySurfaceKind::Turf => RunwaySurface::Turf,
        RunwaySurfaceKind::Gravel => RunwaySurface::Gravel,
        RunwaySurfaceKind::Dirt => RunwaySurface::Dirt,
        RunwaySurfaceKind::Water => RunwaySurface::Water,
        // Paved in part: a pilot who wants pavement alone is not to be sent there.
        RunwaySurfaceKind::PavedTurf => RunwaySurface::Soft,
        RunwaySurfaceKind::Unknown => RunwaySurface::Unknown,
    }
}
