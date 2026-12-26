//! Every weather request the app makes, named in one place.
//!
//! The relay passes government responses through unchanged, so a request differs between the two
//! origins only in its address and in whether it carries the session token.

use great_circle::{LatLon, METRES_PER_NM, Sphere};
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::advisories::snapshot_hours;
use crate::civil_time::unix_to_date;
use crate::desk::PlanningProduct;
use crate::outlook::{FORECAST_RANGE_NM, OBSERVATION_RANGE_NM};

#[cfg(test)]
mod tests;

const AWC: &str = "https://aviationweather.gov/api/data";
const NOMADS: &str = "https://nomads.ncep.noaa.gov/cgi-bin/filter_gfs_0p25.pl";
const RADAR: &str = "https://mapservices.weather.noaa.gov/eventdriven/rest/services/radar/radar_base_reflectivity_time/ImageServer";
const HOUR_S: i64 = 3_600;
const CYCLE_S: i64 = 6 * HOUR_S;
const AWC_SOURCE: &str = "NOAA AWC";
/// The first day of a GFS cycle is published within about four hours of its nominal time.
const CYCLE_DELAY_S: i64 = 4 * HOUR_S;
/// Cycles tried before giving up on a valid time.
const CYCLE_ATTEMPTS: i64 = 3;
/// Last forecast hour published hourly.
const MAX_FORECAST_HOUR: i64 = 120;
/// Forecast hours requested for one flight.
const MAX_FRAMES: i64 = 6;
/// Reaches the winds and pilot reports about 50 NM from the route.
const AREA_MARGIN_DEG: f64 = 0.85;
const LEVELS_HPA: [u16; 9] = [1000, 925, 850, 700, 600, 500, 400, 300, 250];
const VARIABLES: [&str; 5] = ["UGRD", "VGRD", "TMP", "HGT", "RH"];
const WEB_MERCATOR_HALF_M: f64 = 20_037_508.342_789_244;

/// Where a request goes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum WxOrigin {
    /// The government host itself.
    Government,
    /// The Sokoly relay at `base_url`.
    #[serde(rename_all = "camelCase")]
    Relay {
        /// Scheme and host without a trailing slash.
        base_url: String,
    },
}

/// One HTTP GET.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WxRequest {
    /// Absolute URL.
    pub url: String,
    /// Source shown to the pilot next to the data.
    pub source: String,
    /// True when the request must carry the session token.
    pub needs_session: bool,
}

/// Station and advisory products of the Aviation Weather Center.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AwcProduct {
    /// Surface observations.
    Metar,
    /// Terminal forecasts.
    Taf,
    /// Pilot reports.
    Pirep,
    /// Convective and non-convective SIGMETs.
    Airsigmet,
}

impl AwcProduct {
    const fn path(self) -> &'static str {
        match self {
            Self::Metar => "metar",
            Self::Taf => "taf",
            Self::Pirep => "pirep",
            Self::Airsigmet => "airsigmet",
        }
    }
}

/// Geographic area in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WxArea {
    /// Western edge, `-180..180`.
    pub west: f64,
    /// Southern edge.
    pub south: f64,
    /// Eastern edge.
    pub east: f64,
    /// Northern edge.
    pub north: f64,
}

impl WxArea {
    /// Smallest whole-degree area holding every point with at least `margin_deg` around it.
    ///
    /// Returns `None` without points, or when they span the antimeridian or an area too large
    /// for one request.
    #[must_use]
    pub fn around(points: &[(f64, f64)], margin_deg: f64) -> Option<Self> {
        let fold = |pick: fn(&(f64, f64)) -> f64, better: fn(f64, f64) -> f64| {
            points.iter().map(pick).reduce(better)
        };
        let area = Self {
            west: (fold(|p| p.1, f64::min)? - margin_deg).floor().max(-180.0),
            south: (fold(|p| p.0, f64::min)? - margin_deg).floor().max(-90.0),
            east: (fold(|p| p.1, f64::max)? + margin_deg).ceil().min(180.0),
            north: (fold(|p| p.0, f64::max)? + margin_deg).ceil().min(90.0),
        };
        (area.east - area.west <= 40.0 && area.north - area.south <= 30.0).then_some(area)
    }

    /// Whole-degree areas one degree high that together hold everything within `range_nm` of the
    /// airports.
    ///
    /// The Aviation Weather Center leaves smaller stations out of taller areas and does not say so:
    /// an area ten degrees high around New York has JFK but not Newark.
    #[must_use]
    pub fn station_rows(airports: &[(f64, f64)], range_nm: f64) -> Vec<Self> {
        let mut rows: BTreeMap<i32, Vec<(f64, f64)>> = BTreeMap::new();
        for (lat, lon) in airports {
            let within = Sphere::EARTH.bounds(LatLon::new(*lat, *lon), range_nm * METRES_PER_NM);
            let west = within.west_deg.floor().max(-180.0);
            let east = within.east_deg.ceil().min(180.0);
            let mut south = within.south_deg.floor();
            while south < within.north_deg {
                rows.entry(south as i32).or_default().push((west, east));
                south += 1.0;
            }
        }
        rows.into_iter()
            .flat_map(|(south, spans)| {
                joined(spans).into_iter().map(move |(west, east)| Self {
                    west,
                    south: f64::from(south),
                    east,
                    north: f64::from(south) + 1.0,
                })
            })
            .collect()
    }
}

/// Joins spans that touch or overlap.
fn joined(mut spans: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, f64)> = Vec::new();
    for (west, east) in spans {
        match out.last_mut() {
            Some(last) if west <= last.1 => last.1 = last.1.max(east),
            _ => out.push((west, east)),
        }
    }
    out
}

/// The requests for one forecast hour, newest model cycle first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AloftFrame {
    /// Time the forecast is valid at in Unix seconds.
    pub valid_unix: i64,
    /// Requests to try in order until one returns a forecast.
    pub attempts: Vec<WxRequest>,
}

/// A flight to request weather for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightWeatherQuery {
    /// Where to ask.
    pub origin: WxOrigin,
    /// Latitude and longitude of every route point and alternate, in degrees.
    pub points: Vec<(f64, f64)>,
    /// Latitude and longitude of the airports whose weather decides the flight, in degrees.
    pub airports: Vec<(f64, f64)>,
    /// Planned take-off in Unix seconds.
    pub departure_unix: i64,
    /// Expected arrival in Unix seconds.
    pub arrival_unix: i64,
    /// Present time in Unix seconds.
    pub now_unix: i64,
}

/// One product to download.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WxDownload {
    /// What the response is, for [`crate::desk::PlanningDesk::ingest`].
    pub product: PlanningProduct,
    /// Requests to try in order until one succeeds.
    pub attempts: Vec<WxRequest>,
}

/// Everything to download for a flight. Empty when the route is too large for one request.
#[must_use]
pub fn flight_weather(query: &FlightWeatherQuery) -> Vec<WxDownload> {
    let origin = &query.origin;
    let (departure, arrival, now) = (query.departure_unix, query.arrival_unix, query.now_unix);
    let Some(area) = WxArea::around(&query.points, AREA_MARGIN_DEG) else {
        return Vec::new();
    };
    let single = |product, request| WxDownload {
        product,
        attempts: vec![request],
    };
    let around_airports = |product, wire, range_nm| {
        WxArea::station_rows(&query.airports, range_nm)
            .into_iter()
            .map(move |row| single(product, awc_request(origin, wire, row)))
    };
    let mut downloads: Vec<WxDownload> = Vec::new();
    downloads.extend(around_airports(
        PlanningProduct::Observations,
        AwcProduct::Metar,
        OBSERVATION_RANGE_NM,
    ));
    downloads.extend(around_airports(
        PlanningProduct::Forecasts,
        AwcProduct::Taf,
        FORECAST_RANGE_NM,
    ));
    downloads.extend(
        [
            (PlanningProduct::PilotReports, AwcProduct::Pirep),
            (PlanningProduct::Sigmets, AwcProduct::Airsigmet),
        ]
        .map(|(product, wire)| single(product, awc_request(origin, wire, area))),
    );
    downloads.extend(
        gairmet_requests(origin, departure, arrival, now)
            .into_iter()
            .map(|request| single(PlanningProduct::Gairmets, request)),
    );
    downloads.extend(
        aloft_frames(origin, area, departure, arrival, now)
            .into_iter()
            .map(|frame| WxDownload {
                product: PlanningProduct::WindsAloft,
                attempts: frame.attempts,
            }),
    );
    downloads
}

/// METARs, TAFs, PIREPs or advisories for an area.
#[must_use]
pub fn awc_request(origin: &WxOrigin, product: AwcProduct, area: WxArea) -> WxRequest {
    let path = product.path();
    let bbox = format!("{},{},{},{}", area.south, area.west, area.north, area.east);
    let url = match origin {
        WxOrigin::Relay { base_url } => format!("{base_url}/v1/wx/awc/{path}?bbox={bbox}"),
        WxOrigin::Government => {
            let query = match product {
                // Without `hours`, which returns every report of that time and so reaches the
                // 400-row limit of the service, dropping stations without a sign.
                AwcProduct::Metar | AwcProduct::Taf => format!("&bbox={bbox}"),
                AwcProduct::Pirep => format!("&bbox={bbox}&age=3"),
                AwcProduct::Airsigmet => String::new(),
            };
            format!("{AWC}/{path}?format=json{query}")
        }
    };
    request(origin, url, AWC_SOURCE)
}

/// The three-hourly G-AIRMET snapshots that apply between departure and arrival, soonest first.
///
/// Empty when the flight is after the last snapshot issued.
#[must_use]
pub fn gairmet_requests(
    origin: &WxOrigin,
    departure_unix: i64,
    arrival_unix: i64,
    now_unix: i64,
) -> Vec<WxRequest> {
    snapshot_hours(departure_unix, arrival_unix, now_unix)
        .into_iter()
        .map(|hour| {
            let url = match origin {
                WxOrigin::Relay { base_url } => format!("{base_url}/v1/wx/awc/gairmet?fore={hour}"),
                WxOrigin::Government => format!("{AWC}/gairmet?format=json&fore={hour}"),
            };
            request(origin, url, AWC_SOURCE)
        })
        .collect()
}

/// The forecast hours that bracket a flight, each with the model cycles to try.
#[must_use]
pub fn aloft_frames(
    origin: &WxOrigin,
    area: WxArea,
    departure_unix: i64,
    arrival_unix: i64,
    now_unix: i64,
) -> Vec<AloftFrame> {
    let first = departure_unix.div_euclid(HOUR_S);
    let last = (arrival_unix.max(departure_unix) + HOUR_S - 1).div_euclid(HOUR_S);
    let hours = (last - first).max(1);
    // Long flights widen the step instead of adding requests; six hours still interpolates.
    let step = hours.div_euclid(MAX_FRAMES).clamp(1, 6)
        + i64::from(hours.rem_euclid(MAX_FRAMES) != 0 && hours > MAX_FRAMES);
    let mut frames = Vec::new();
    let mut hour = first;
    loop {
        let valid_unix = hour * HOUR_S;
        frames.push(AloftFrame {
            valid_unix,
            attempts: cycles_for(valid_unix, now_unix)
                .map(|(cycle, forecast_hour)| aloft_request(origin, area, cycle, forecast_hour))
                .collect(),
        });
        if hour >= last {
            break;
        }
        hour = (hour + step).min(last);
    }
    frames.retain(|frame| !frame.attempts.is_empty());
    frames
}

/// The list of radar frames available.
#[must_use]
pub fn radar_frames_request(origin: &WxOrigin) -> WxRequest {
    let url = match origin {
        WxOrigin::Relay { base_url } => format!("{base_url}/v1/wx/radar/frames"),
        WxOrigin::Government => format!(
            "{RADAR}/query?where=1%3D1&outFields=idp_validtime&returnGeometry=false\
             &returnDistinctValues=true&orderByFields=idp_validtime&f=json"
        ),
    };
    request(origin, url, "NOAA/NWS MRMS")
}

/// One 256-pixel radar tile.
#[must_use]
pub fn radar_tile_request(
    origin: &WxOrigin,
    valid_unix_ms: i64,
    z: u8,
    x: u32,
    y: u32,
) -> WxRequest {
    let url = match origin {
        WxOrigin::Relay { base_url } => {
            format!("{base_url}/v1/wx/radar/{valid_unix_ms}/{z}/{x}/{y}.png")
        }
        WxOrigin::Government => {
            let span = 2.0 * WEB_MERCATOR_HALF_M / 2_f64.powi(i32::from(z));
            let west = f64::from(x).mul_add(span, -WEB_MERCATOR_HALF_M);
            let north = f64::from(y).mul_add(-span, WEB_MERCATOR_HALF_M);
            format!(
                "{RADAR}/exportImage?bbox={west:.2},{:.2},{:.2},{north:.2}&bboxSR=3857\
                 &imageSR=3857&size=256,256&format=png32&transparent=true\
                 &time={valid_unix_ms}&f=image",
                north - span,
                west + span,
            )
        }
    };
    request(origin, url, "NOAA/NWS MRMS")
}

/// Reads the frame times from either origin's list, oldest first. `None` when the bytes are not a
/// frame list, which is different from a list with no frames.
#[must_use]
pub fn parse_radar_frames(bytes: &[u8]) -> Option<Vec<i64>> {
    #[derive(Deserialize)]
    struct Listing {
        frames: Option<Vec<Frame>>,
        features: Option<Vec<Feature>>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Frame {
        valid_unix_ms: i64,
    }
    #[derive(Deserialize)]
    struct Feature {
        attributes: Attributes,
    }
    #[derive(Deserialize)]
    struct Attributes {
        idp_validtime: Option<i64>,
    }
    let listing: Listing = serde_json::from_slice(bytes).ok()?;
    let mut times: Vec<i64> = match (listing.frames, listing.features) {
        (Some(frames), _) => frames.into_iter().map(|f| f.valid_unix_ms).collect(),
        (None, Some(features)) => features
            .into_iter()
            .filter_map(|f| f.attributes.idp_validtime)
            .collect(),
        (None, None) => return None,
    };
    times.sort_unstable();
    times.dedup();
    Some(times)
}

fn aloft_request(
    origin: &WxOrigin,
    area: WxArea,
    cycle_unix: i64,
    forecast_hour: i64,
) -> WxRequest {
    let (date, hour) = cycle_name(cycle_unix);
    let WxArea {
        west,
        south,
        east,
        north,
    } = area;
    let url = match origin {
        WxOrigin::Relay { base_url } => format!(
            "{base_url}/v1/wx/aloft/gfs/{date}/{hour:02}/{forecast_hour:03}\
             ?west={west}&south={south}&east={east}&north={north}"
        ),
        WxOrigin::Government => {
            let levels: String = LEVELS_HPA
                .iter()
                .map(|hpa| format!("&lev_{hpa}_mb=on"))
                .collect();
            let variables: String = VARIABLES
                .iter()
                .map(|name| format!("&var_{name}=on"))
                .collect();
            format!(
                "{NOMADS}?dir=%2Fgfs.{date}%2F{hour:02}%2Fatmos\
                 &file=gfs.t{hour:02}z.pgrb2.0p25.f{forecast_hour:03}{levels}\
                 &lev_0C_isotherm=on{variables}&subregion=\
                 &leftlon={west}&rightlon={east}&toplat={north}&bottomlat={south}"
            )
        }
    };
    request(origin, url, "NOAA GFS 0.25°")
}

fn request(origin: &WxOrigin, url: String, source: &str) -> WxRequest {
    WxRequest {
        url,
        source: source.to_owned(),
        needs_session: matches!(origin, WxOrigin::Relay { .. }),
    }
}

/// Published cycles that forecast `valid_unix`, newest first.
fn cycles_for(valid_unix: i64, now_unix: i64) -> impl Iterator<Item = (i64, i64)> {
    let newest = (now_unix - CYCLE_DELAY_S)
        .min(valid_unix)
        .div_euclid(CYCLE_S)
        * CYCLE_S;
    (0..CYCLE_ATTEMPTS)
        .map(move |back| newest - back * CYCLE_S)
        .map(move |cycle| (cycle, (valid_unix - cycle).div_euclid(HOUR_S)))
        .filter(|(_, hour)| (0..=MAX_FORECAST_HOUR).contains(hour))
}

/// `("20261223", 0)` for the cycle at that Unix time.
fn cycle_name(cycle_unix: i64) -> (String, i64) {
    let (year, month, day) = unix_to_date(cycle_unix);
    (
        format!("{year:04}{month:02}{day:02}"),
        cycle_unix.rem_euclid(86_400) / HOUR_S,
    )
}
