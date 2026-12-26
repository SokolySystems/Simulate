//! Guided tour, spatial anchor, tool-calling, and navdata lookup models.

use crate::models::{BriefingAttentionItem, BriefingSeverity};
use great_circle::LatLon;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Deterministic summary & prompt context digest for a briefing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingDigest {
    /// Compact headline string.
    pub headline: String,
    /// Spoken English summary.
    pub spoken_summary: String,
    /// Count of TFR items.
    pub tfr_count: usize,
    /// Count of `ddntm` closed/unsafe NOTAMs.
    pub closed_unsafe_notam_count: usize,
    /// Count of weather advisories & PIREPs.
    pub weather_hazard_count: usize,
    /// Count of non-info general NOTAMs.
    pub notam_count: usize,
    /// Station flight categories keyed by ICAO station.
    pub station_categories: BTreeMap<String, String>,
    /// Top alert summaries.
    pub top_attention_summaries: Vec<String>,
    /// Prompt context for LLMs.
    pub ai_prompt_context: String,
}

/// One airport's map badge summary.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingAirportBadge {
    /// Airport code.
    pub airport: String,
    /// Worst item ID for selection.
    pub item_id: String,
    /// Latitude in degrees.
    pub latitude_deg: f64,
    /// Longitude in degrees.
    pub longitude_deg: f64,
    /// Worst severity at this airport.
    pub severity: BriefingSeverity,
    /// Count of warning + caution items.
    pub attention_count: usize,
    /// Count of advisory items.
    pub other_count: usize,
    /// True if any item came from `ddntm`.
    pub has_ddntm: bool,
    /// Short readable line for warning/caution badges.
    pub label: Option<String>,
    /// Sprite ID in the `brief` namespace.
    pub sprite_id: String,
}

/// A runway closure line rendered on the map.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingRunwayClosureLine {
    /// Source NOTAM item ID.
    pub item_id: String,
    /// End A longitude.
    pub lon_a: f64,
    /// End A latitude.
    pub lat_a: f64,
    /// End B longitude.
    pub lon_b: f64,
    /// End B latitude.
    pub lat_b: f64,
    /// Draw X markers at both ends.
    pub mark_ends: bool,
    /// True when scheduled outside departure window (amber dashed).
    pub scheduled: bool,
}

/// Chronological flight phase for guided tour stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BriefingFlightPhase {
    /// Departure airport & taxi/takeoff.
    Departure,
    /// Initial climb.
    Climb,
    /// Enroute corridor.
    Enroute,
    /// Descent.
    Descent,
    /// Terminal approach.
    Approach,
    /// Destination airport & landing.
    Destination,
}

impl BriefingFlightPhase {
    /// Parses a case-insensitive phase string.
    #[must_use]
    pub fn from_str_loose(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "departure" | "dep" => Some(Self::Departure),
            "climb" | "clb" => Some(Self::Climb),
            "enroute" | "enr" => Some(Self::Enroute),
            "descent" | "des" => Some(Self::Descent),
            "approach" | "app" => Some(Self::Approach),
            "destination" | "dest" => Some(Self::Destination),
            _ => None,
        }
    }

    /// Uppercase tag string (`DEP`, `ENR`, ...).
    #[must_use]
    pub const fn short_tag(self) -> &'static str {
        match self {
            Self::Departure => "DEP",
            Self::Climb => "CLB",
            Self::Enroute => "ENR",
            Self::Descent => "DES",
            Self::Approach => "APP",
            Self::Destination => "DEST",
        }
    }

    /// Chronological sort key.
    #[must_use]
    pub const fn sort_order(self) -> u8 {
        match self {
            Self::Departure => 0,
            Self::Climb => 1,
            Self::Enroute => 2,
            Self::Descent => 3,
            Self::Approach => 4,
            Self::Destination => 5,
        }
    }
}

/// Semantic 3D camera framing preset solved deterministically by the host viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BriefingCameraPreset {
    /// Close-up 3D runway view.
    RunwayDetail,
    /// Oblique 3D corridor view oriented along the leg bearing.
    Corridor3D,
    /// Terminal/airspace overview.
    AirspaceOverview,
    /// Wide top-down synoptic weather view.
    WeatherWide,
}

impl BriefingCameraPreset {
    /// Parses a camera preset identifier.
    #[must_use]
    pub fn from_str_loose(raw: &str) -> Option<Self> {
        match raw.trim() {
            "runwayDetail" => Some(Self::RunwayDetail),
            "corridor3D" => Some(Self::Corridor3D),
            "airspaceOverview" => Some(Self::AirspaceOverview),
            "weatherWide" => Some(Self::WeatherWide),
            _ => None,
        }
    }
}

/// Origin of a `BriefingFlightTour`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BriefingTourProvenance {
    /// Deterministic rule-based builder.
    Deterministic,
    /// Apple on-device Foundation Models.
    AppleFoundationModel,
    /// External OpenAI-compatible or local server model.
    ExternalLlm,
}

/// Spatial anchor resolved for a briefing item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingStopAnchor {
    /// Anchor latitude in degrees.
    pub latitude_deg: f64,
    /// Anchor longitude in degrees.
    pub longitude_deg: f64,
    /// Suggested framing radius in nautical miles.
    pub radius_nm: Option<f64>,
    /// True bearing along runway or route corridor.
    pub preferred_bearing_deg: Option<f64>,
    /// True when matched onto a surveyed runway segment.
    pub is_runway_anchor: bool,
    /// Matched runway label (e.g. `11/29`).
    pub matched_runway_label: Option<String>,
}

/// Single guided stop along the flight briefing tour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingTourStop {
    /// Stable stop ID.
    pub id: String,
    /// Chronological flight phase.
    pub phase: BriefingFlightPhase,
    /// Concise title.
    pub title: String,
    /// Plain-English aviation summary.
    pub pilot_takeaway: String,
    /// Canonical `BriefingAttentionItem.id`s bound to this stop.
    pub item_ids: Vec<String>,
    /// Highest authoritative severity among bound items.
    pub max_severity: BriefingSeverity,
    /// Structured fact badges extracted deterministically.
    pub factual_badges: Vec<String>,
    /// Focus latitude in degrees.
    pub focus_latitude_deg: Option<f64>,
    /// Focus longitude in degrees.
    pub focus_longitude_deg: Option<f64>,
    /// Framing radius in NM.
    pub focus_radius_nm: Option<f64>,
    /// Preferred camera bearing in degrees true.
    pub preferred_bearing_deg: Option<f64>,
    /// Camera framing preset.
    pub camera_preset: BriefingCameraPreset,
    /// Along-track distance from departure in NM.
    pub along_track_nm: Option<f64>,
    /// Bounding box `[min_lat, min_lon, max_lat, max_lon]` for North-Up regional/cluster framing.
    #[serde(default)]
    pub focus_bounds: Option<[f64; 4]>,
    /// True when the camera must hold North-Up (`0°` heading, `0°` pitch) instead of rotating.
    #[serde(default)]
    pub force_north_up: bool,
    /// Short pill labels aligned with `item_ids` for in-place pulsing inside clustered stops.
    #[serde(default)]
    pub sub_highlight_labels: Vec<String>,
}

/// Complete ordered flight briefing tour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingFlightTour {
    /// Briefing UUID string.
    pub briefing_id: String,
    /// Tour provenance.
    pub provenance: BriefingTourProvenance,
    /// Executive English summary.
    pub overall_briefing: String,
    /// Ordered tour stops.
    pub stops: Vec<BriefingTourStop>,
    /// Reason if deterministic fallback was used instead of an AI backend.
    pub fallback_reason: Option<String>,
}

/// Briefing item enriched with anchor, route projection, and deterministic badges.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingProjectedItem {
    /// Original parsed attention item.
    pub item: BriefingAttentionItem,
    /// Resolved spatial anchor.
    pub anchor: Option<BriefingStopAnchor>,
    /// Inferred flight phase.
    pub phase: BriefingFlightPhase,
    /// Distance along route from departure in NM.
    pub along_track_nm: Option<f64>,
    /// Cross-track distance from route centerline in NM.
    pub cross_track_nm: Option<f64>,
    /// Bearing of nearest route leg in degrees true.
    pub leg_bearing_deg: Option<f64>,
    /// True if item altitude overlaps planned cruise altitude (`±1000 ft`).
    pub altitude_conflict: bool,
    /// Authoritative structured fact badges.
    pub factual_badges: Vec<String>,
    /// Deterministic plain-English decoded summary.
    #[serde(default)]
    pub decoded_text: String,
    /// Structured decoded attribute fields (Wind, Visibility, Ceiling, Altimeter, ...).
    #[serde(default)]
    pub decoded_fields: Vec<crate::decode::BriefingDecodedField>,
}

/// Route waypoint input for corridor projection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingRouteWaypoint {
    /// Waypoint identifier (`KEWR`, `SBJ`, `N51`).
    pub ident: String,
    /// Latitude in degrees.
    pub latitude_deg: f64,
    /// Longitude in degrees.
    pub longitude_deg: f64,
}

impl BriefingRouteWaypoint {
    /// Where the point is.
    #[must_use]
    pub const fn position(&self) -> LatLon {
        LatLon::new(self.latitude_deg, self.longitude_deg)
    }
}

/// Bi-directional short key (`B1`, `B2`, ...) mapping to canonical `BriefingAttentionItem.id`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingShortKeyMapping {
    /// Short key (e.g. `B1`).
    pub short_key: String,
    /// Canonical `BriefingAttentionItem.id`.
    pub item_id: String,
}

/// Model-agnostic prompt + Draft 2020-12 JSON Schema + fallback tour prepared by Rust.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingPlanPromptBundle {
    /// Briefing UUID string.
    pub briefing_id: String,
    /// System instructions in standard English aviation phraseology.
    pub system_instructions: String,
    /// Compact token-budgeted user prompt referencing short keys `B1..Bn`.
    pub user_prompt: String,
    /// Allowed short keys for constrained decoding (`DynamicGenerationSchema` / JSON Schema enum).
    pub short_keys: Vec<String>,
    /// Short-key to canonical `item_id` lookup table.
    pub key_mappings: Vec<BriefingShortKeyMapping>,
    /// Standard Draft 2020-12 JSON Schema enforcing `short_keys`.
    pub json_schema: serde_json::Value,
    /// 0ms deterministic fallback tour.
    pub fallback_tour: BriefingFlightTour,
    /// Hard-capped (`<= 1,100 chars`) executive fact sheet injected into small-model context.
    #[serde(default)]
    pub fact_sheet: String,
    /// Deterministic key-airport runway closure & remaining length checks.
    #[serde(default)]
    pub runway_adequacy: Vec<crate::runway::BriefingRunwayAdequacy>,
}

/// Unvalidated tour stop draft returned by an LLM backend before Rust grounding.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawTourStopDraft {
    /// Flight phase string.
    pub phase: String,
    /// Concise headline.
    pub title: String,
    /// Plain-English pilot takeaway.
    pub pilot_takeaway: String,
    /// Referenced short keys (`B1`) or canonical item IDs.
    pub item_ids: Vec<String>,
    /// Camera preset string.
    pub camera_preset: String,
}

/// Surveyed runway segment passed through `BriefingGeoLookup`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingRunwaySegment {
    /// Designator at end A.
    pub end_a: String,
    /// End A longitude.
    pub lon_a: f64,
    /// End A latitude.
    pub lat_a: f64,
    /// Designator at end B.
    pub end_b: String,
    /// End B longitude.
    pub lon_b: f64,
    /// End B latitude.
    pub lat_b: f64,
    /// Runway length in metres.
    pub length_m: f64,
}

/// Airport metadata passed through `BriefingGeoLookup`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingAirportInfo {
    /// Primary ICAO/FAA code.
    pub code: String,
    /// Airport name.
    pub name: String,
    /// Reference latitude in degrees.
    pub latitude_deg: f64,
    /// Reference longitude in degrees.
    pub longitude_deg: f64,
    /// Elevation in metres.
    pub elevation_m: f64,
    /// True if towered.
    pub towered: bool,
    /// Runway labels.
    pub runways: Vec<String>,
    /// Surveyed runway centerline segments.
    pub runway_segments: Vec<BriefingRunwaySegment>,
}

/// Read-only navdata lookup trait implemented by `FlightDeckSession` or unit-test mocks.
pub trait BriefingGeoLookup {
    /// Resolves an airport and its surveyed runway segments.
    fn lookup_airport(&self, code: &str) -> Option<BriefingAirportInfo>;
    /// Resolves a non-airport navigation point (`VOR`, `NDB`, `FIX`).
    fn lookup_point(&self, code: &str) -> Option<(f64, f64)>;
}

/// Empty no-op lookup for contexts without loaded navdata.
#[derive(Clone, Copy, Debug, Default)]
pub struct EmptyGeoLookup;

impl BriefingGeoLookup for EmptyGeoLookup {
    fn lookup_airport(&self, _code: &str) -> Option<BriefingAirportInfo> {
        None
    }

    fn lookup_point(&self, _code: &str) -> Option<(f64, f64)> {
        None
    }
}

/// Tool call request routed to `BriefingToolExecutor`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "tool")]
pub enum BriefingToolRequest {
    /// Filter parsed briefing items.
    #[serde(rename = "query_briefing_items", rename_all = "camelCase")]
    QueryBriefingItems {
        /// Optional flight phase filter.
        phase: Option<String>,
        /// Optional category filter (`tfr`, `notam`, `weather`, `metar`).
        category: Option<String>,
        /// Optional minimum severity (`warning`, `caution`, `advisory`).
        #[serde(alias = "min_severity")]
        min_severity: Option<String>,
        /// Optional keyword or ICAO airport filter.
        keyword: Option<String>,
        /// Optional altitude filter in feet MSL.
        #[serde(alias = "altitude_ft")]
        altitude_ft: Option<i32>,
    },
    /// Verify and focus a specific briefing item (`short_key` or canonical `item_id`).
    #[serde(rename = "focus_briefing_item", rename_all = "camelCase")]
    FocusBriefingItem {
        /// Item ID or short key (`B1`).
        #[serde(alias = "item_id")]
        item_id: String,
        /// Optional camera preset override.
        #[serde(alias = "camera_preset")]
        camera_preset: Option<String>,
    },
    /// Inspect surveyed airport runways and airport NOTAMs.
    #[serde(rename = "inspect_airport_runways", rename_all = "camelCase")]
    InspectAirportRunways {
        /// Airport ICAO/FAA identifier.
        #[serde(alias = "airport_code")]
        airport_code: String,
    },
}

/// Output returned by `BriefingToolExecutor::execute_tool`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingToolResponse {
    /// Text returned to the calling LLM.
    pub output_text: String,
    /// Verified canonical item ID if `focus_briefing_item` succeeded.
    pub focused_item_id: Option<String>,
    /// Optional validated camera preset override.
    pub focused_preset: Option<BriefingCameraPreset>,
}

/// Deterministic Q&A reply produced when no LLM backend is active.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingAssistantFallbackReply {
    /// Plain-English aviation answer.
    pub text: String,
    /// Focused item ID if located.
    pub focused_item_id: Option<String>,
    /// All matching item IDs cited in the answer.
    pub referenced_item_ids: Vec<String>,
}
