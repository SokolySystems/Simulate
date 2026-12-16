//! Canonical data models, traits, and error types for Leidos briefings and guided tours.

mod tour_types;

pub use tour_types::{
    BriefingAirportBadge, BriefingAirportInfo, BriefingAssistantFallbackReply,
    BriefingCameraPreset, BriefingDigest, BriefingFlightPhase, BriefingFlightTour,
    BriefingGeoLookup, BriefingPlanPromptBundle, BriefingProjectedItem, BriefingRouteWaypoint,
    BriefingRunwayClosureLine, BriefingRunwaySegment, BriefingShortKeyMapping, BriefingStopAnchor,
    BriefingToolRequest, BriefingToolResponse, BriefingTourProvenance, BriefingTourStop,
    EmptyGeoLookup, RawTourStopDraft,
};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Errors returned by briefing parsing, validation, or tool execution.
#[derive(Debug, Error)]
pub enum BriefingError {
    /// Failed to decode JSON input.
    #[error("invalid briefing JSON: {0}")]
    InvalidJson(#[from] serde_json::Error),
    /// Missing or invalid field in briefing request.
    #[error("invalid briefing request: {0}")]
    InvalidRequest(String),
}

/// Flight rules supported for Leidos briefings (`VFR` vs `IFR`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BriefingFlightRules {
    /// Visual flight rules.
    #[serde(rename = "VFR")]
    Vfr,
    /// Instrument flight rules.
    #[serde(rename = "IFR")]
    Ifr,
}

/// Kind of briefing requested from Leidos.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum BriefingKind {
    /// Route corridor briefing.
    #[serde(rename_all = "camelCase")]
    Route {
        /// Departure airport identifier.
        departure: String,
        /// Destination airport identifier.
        destination: String,
        /// Enroute string.
        route_string: String,
        /// Corridor half-width in nautical miles.
        corridor_width_nm: i32,
    },
    /// Area briefing centered on a fix or airport.
    #[serde(rename_all = "camelCase")]
    Area {
        /// Center fix or airport identifier.
        fix_name: String,
        /// Area radius in nautical miles.
        radius_nm: i32,
    },
}

impl BriefingKind {
    /// Departure/destination or area fix used to grade NOTAMs (`design-briefing-map §5.7`).
    #[must_use]
    pub fn key_airports(&self) -> Vec<String> {
        match self {
            Self::Route {
                departure,
                destination,
                ..
            } => vec![departure.clone(), destination.clone()],
            Self::Area { fix_name, .. } => vec![fix_name.clone()],
        }
    }

    /// Human-readable title for this briefing kind.
    #[must_use]
    pub fn display_title(&self) -> String {
        match self {
            Self::Route {
                departure,
                destination,
                ..
            } => format!("{departure} \u{2192} {destination}"),
            Self::Area {
                fix_name,
                radius_nm,
            } => format!("{fix_name} ({radius_nm} NM Area)"),
        }
    }
}

/// Category of an actionable item extracted from Leidos `ngbweatherBriefing`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BriefingHazardCategory {
    /// Temporary Flight Restriction.
    Tfr,
    /// Closed / unsafe NOTAM exclusively from Leidos `ddntm`.
    ClosedUnsafeNotam,
    /// Standard NOTAM.
    Notam,
    /// SIGMET / AIRMET / G-AIRMET / CWA / Flow Control.
    WeatherAdvisory,
    /// Surface observation.
    Metar,
    /// Terminal aerodrome forecast.
    Taf,
    /// Urgent or routine pilot report.
    Pirep,
    /// Non-empty unrecognized NGB section (`§5.7` caution fallback).
    Unclassified,
}

impl BriefingHazardCategory {
    /// Concise uppercase badge text.
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Tfr => "TFR",
            Self::ClosedUnsafeNotam => "CLOSED/UNSAFE",
            Self::Notam => "NOTAM",
            Self::WeatherAdvisory => "WX ADV",
            Self::Metar => "METAR",
            Self::Taf => "TAF",
            Self::Pirep => "PIREP",
            Self::Unclassified => "UNCLASSIFIED",
        }
    }

    /// High-level filter group used by map overlays.
    #[must_use]
    pub const fn filter_group(self) -> BriefingFilterGroup {
        match self {
            Self::Tfr => BriefingFilterGroup::Tfr,
            Self::ClosedUnsafeNotam | Self::Notam | Self::Unclassified => {
                BriefingFilterGroup::Notam
            }
            Self::WeatherAdvisory | Self::Pirep => BriefingFilterGroup::Weather,
            Self::Metar | Self::Taf => BriefingFilterGroup::Metar,
        }
    }
}

/// High-level filter groups for map overlays.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BriefingFilterGroup {
    /// TFR layer.
    #[serde(rename = "TFR")]
    Tfr,
    /// NOTAM layer.
    #[serde(rename = "NOTAM")]
    Notam,
    /// Weather advisories & PIREPs.
    #[serde(rename = "WX")]
    Weather,
    /// METAR & TAF stations.
    #[serde(rename = "METAR")]
    Metar,
}

/// Panel & map filter chips (`design-briefing-map §5.3`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BriefingItemFilter {
    /// Closed/unsafe NOTAMs (`ddntm`).
    #[serde(rename = "Closed")]
    Closed,
    /// Temporary flight restrictions.
    #[serde(rename = "TFR")]
    Tfr,
    /// Airspace, UAS, and area-polygon NOTAMs.
    #[serde(rename = "Areas")]
    Areas,
    /// Airport/runway/service/procedure NOTAMs.
    #[serde(rename = "Airport")]
    Airport,
    /// Obstacles (`OBST`).
    #[serde(rename = "Obstacles")]
    Obstacles,
    /// Weather advisories, METARs, TAFs, PIREPs.
    #[serde(rename = "Weather")]
    Weather,
}

/// Operational severity of an attention item (`warning < caution < advisory < info`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BriefingSeverity {
    /// Immediate hazard (TFR, `ddntm`, SIGMET, IFR/LIFR METAR, UUA).
    Warning,
    /// Operational caution (key-airport RWY/fuel/IAP, airspace, NAV, G-AIRMET, MVFR).
    Caution,
    /// Advisory item.
    Advisory,
    /// Informational only (never drawn on map).
    Info,
}

impl BriefingSeverity {
    /// Lowercase wire string.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Warning => "warning",
            Self::Caution => "caution",
            Self::Advisory => "advisory",
            Self::Info => "info",
        }
    }

    /// `design-briefing-map §5.7`: warnings & cautions must always be shown individually.
    #[must_use]
    pub const fn must_show_individually(self) -> bool {
        matches!(self, Self::Warning | Self::Caution)
    }
}

/// Spatial footprint parsed from Leidos `GeodeticGeometryWS`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BriefingGeometry {
    /// Single coordinate.
    Point {
        /// Latitude in degrees.
        #[serde(rename = "latitudeDeg")]
        latitude_deg: f64,
        /// Longitude in degrees.
        #[serde(rename = "longitudeDeg")]
        longitude_deg: f64,
    },
    /// Closed polygon ring in `[lon, lat]` pairs.
    Polygon {
        /// Coordinate pairs `[lon, lat]`.
        #[serde(rename = "ringLonLat")]
        ring_lon_lat: Vec<[f64; 2]>,
    },
    /// Circular footprint in nautical miles.
    Circle {
        /// Center latitude in degrees.
        #[serde(rename = "centerLatitudeDeg")]
        center_latitude_deg: f64,
        /// Center longitude in degrees.
        #[serde(rename = "centerLongitudeDeg")]
        center_longitude_deg: f64,
        /// Radius in nautical miles.
        #[serde(rename = "radiusNm")]
        radius_nm: f64,
    },
}

impl BriefingGeometry {
    /// Returns a closed `[lon, lat]` polygon ring, approximating circles with `circle_segments` vertices.
    #[must_use]
    pub fn closed_polygon_ring_lon_lat(&self, circle_segments: usize) -> Option<Vec<[f64; 2]>> {
        crate::ngb::geometry::closed_polygon_ring_lon_lat(self, circle_segments)
    }
}

/// Altitude datum (`AGL` vs `MSL`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BriefingAltitudeDatum {
    /// Above ground level.
    Agl,
    /// Mean sea level.
    Msl,
}

/// Vertical extent of a briefing item in feet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingAltitudeRange {
    /// Lower bound (`0` = surface).
    pub lower_ft: Option<i32>,
    /// Upper bound.
    pub upper_ft: Option<i32>,
    /// Vertical datum.
    pub datum: BriefingAltitudeDatum,
    /// Top of a freezing-level base range (e.g. `050-090`).
    pub lower_upper_ft: Option<i32>,
}

impl BriefingAltitudeRange {
    /// Formats `SFC–200 ft AGL`, `5,000 ft…9,000 ft–FL190`, `FL300–FL420`.
    #[must_use]
    pub fn label(&self) -> String {
        let fmt_ft = |v: i32| -> String {
            if v == 0 {
                return "SFC".to_owned();
            }
            if self.datum == BriefingAltitudeDatum::Msl && v >= 18_000 {
                return format!("FL{:03}", v / 100);
            }
            format!("{} ft", format_grouped_int(v))
        };
        let mut lower = self.lower_ft.map_or_else(|| "?".to_owned(), fmt_ft);
        if let (Some(lo_hi), Some(lo)) = (self.lower_upper_ft, self.lower_ft)
            && lo_hi > lo
        {
            lower = format!("{lower}\u{2026}{}", fmt_ft(lo_hi));
        }
        let upper = self.upper_ft.map_or_else(|| "?".to_owned(), fmt_ft);
        let suffix = if self.datum == BriefingAltitudeDatum::Agl {
            " AGL"
        } else {
            ""
        };
        format!("{lower}\u{2013}{upper}{suffix}")
    }
}

fn format_grouped_int(value: i32) -> String {
    let neg = value < 0;
    let digits = value.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + 4);
    let len = digits.len();
    for (idx, ch) in digits.chars().enumerate() {
        if idx > 0 && (len - idx).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if neg { format!("-{out}") } else { out }
}

/// When and where the planned flight traverses an area hazard (`passingInformation`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingPassing {
    /// Earliest crossing time (Unix seconds).
    pub earliest: f64,
    /// Latest crossing time (Unix seconds).
    pub latest: f64,
    /// Earliest crossing latitude.
    pub earliest_latitude_deg: Option<f64>,
    /// Earliest crossing longitude.
    pub earliest_longitude_deg: Option<f64>,
    /// Latest crossing latitude.
    pub latest_latitude_deg: Option<f64>,
    /// Latest crossing longitude.
    pub latest_longitude_deg: Option<f64>,
    /// Leidos human-readable traversal summary.
    pub summary: Option<String>,
}

/// Effective time window for a NOTAM or advisory (Unix seconds).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingEffectiveTime {
    /// Start timestamp (Unix seconds).
    pub start: Option<f64>,
    /// End timestamp (Unix seconds).
    pub end: Option<f64>,
}

/// Single parsed TFR, NOTAM, METAR/TAF, PIREP, or weather advisory.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingAttentionItem {
    /// Stable identifier (e.g. `!EWR 12/069`, `tfr-0-4/1234`, `metar-KEWR`).
    pub id: String,
    /// Hazard category.
    pub category: BriefingHazardCategory,
    /// Graded operational severity.
    pub severity: BriefingSeverity,
    /// Airport/station/NOTAM series code.
    pub code: String,
    /// Short display title.
    pub title: String,
    /// Truncated summary text.
    pub summary: String,
    /// Encoded NOTAM/weather text.
    pub encoded_text: String,
    /// Decoded plain text.
    pub plain_text: String,
    /// METAR/TAF flight category (`VFR`, `MVFR`, `IFR`, `LIFR`).
    pub flight_category: Option<String>,
    /// Centroid or station latitude in degrees.
    pub latitude_deg: Option<f64>,
    /// Centroid or station longitude in degrees.
    pub longitude_deg: Option<f64>,
    /// Spatial footprint geometry.
    pub geometry: Option<BriefingGeometry>,
    /// Human-readable vertical extent label.
    pub altitude_label: Option<String>,
    /// NOTAM keyword without `_NOTAM_KEYWORD` suffix (`RWY`, `OBST`, ...).
    pub notam_keyword: Option<String>,
    /// All NGB sections where this item appeared.
    pub sections: Vec<String>,
    /// Structured vertical extent.
    pub altitude: Option<BriefingAltitudeRange>,
    /// Area traversal information.
    pub passing: Option<BriefingPassing>,
    /// Effective time window.
    pub effective: Option<BriefingEffectiveTime>,
}

impl BriefingAttentionItem {
    /// Classifies this item into one `BriefingItemFilter` chip (`§5.3`).
    #[must_use]
    pub fn item_filter(&self) -> BriefingItemFilter {
        match self.category {
            BriefingHazardCategory::ClosedUnsafeNotam => BriefingItemFilter::Closed,
            BriefingHazardCategory::Tfr => BriefingItemFilter::Tfr,
            BriefingHazardCategory::WeatherAdvisory
            | BriefingHazardCategory::Metar
            | BriefingHazardCategory::Taf
            | BriefingHazardCategory::Pirep => BriefingItemFilter::Weather,
            BriefingHazardCategory::Notam | BriefingHazardCategory::Unclassified => {
                if self.notam_keyword.as_deref() == Some("OBST") {
                    return BriefingItemFilter::Obstacles;
                }
                if self.notam_keyword.as_deref() == Some("AIRSPACE")
                    || self.sections.iter().any(|s| s == "uoa")
                    || self
                        .geometry
                        .as_ref()
                        .and_then(|g| g.closed_polygon_ring_lon_lat(36))
                        .is_some()
                {
                    return BriefingItemFilter::Areas;
                }
                BriefingItemFilter::Airport
            }
        }
    }

    /// True when `(latitude_deg, longitude_deg)` are both populated.
    #[must_use]
    pub const fn has_location(&self) -> bool {
        self.latitude_deg.is_some() && self.longitude_deg.is_some()
    }
}

/// Flight context used to grade NOTAMs (`design-briefing-map §5.7`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NgbParseContext {
    /// Departure, destination, and alternate airport codes.
    pub key_airports: Vec<String>,
    /// Flight rules (`None` treated as IFR).
    pub flight_rules: Option<BriefingFlightRules>,
}
