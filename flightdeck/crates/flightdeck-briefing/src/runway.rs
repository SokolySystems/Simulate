//! Deterministic runway closure parsing, remaining runway adequacy, and Tier-0 security airspace checks.

mod assess;
mod map_closure;
mod parser;

pub use map_closure::{
    BriefingMapRunwayClosure, MapClosureExtent, compute_runway_closure_lines, same_runway_end,
};
pub use parser::normalize_runway_end;

use crate::models::{
    BriefingAttentionItem, BriefingGeoLookup, BriefingHazardCategory, BriefingProjectedItem,
};
use crate::ngb::notam::same_airport;
use serde::{Deserialize, Serialize};

/// Per-runway-end operational availability and declared/effective distances in feet.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunwayEndAdequacy {
    /// Surveyed runway pair label (e.g. `"11/29"`).
    pub runway_label: String,
    /// Runway end designator (e.g. `"11"` or `"29"`).
    pub end: String,
    /// Effective takeoff length available in feet (`None` = unknown, `Some(0)` = closed/unavailable).
    pub effective_takeoff_ft: Option<i32>,
    /// Effective landing length available in feet (`None` = unknown, `Some(0)` = closed/unavailable).
    pub effective_landing_ft: Option<i32>,
    /// Declared TORA from NOTAMs, if explicitly published.
    #[serde(default)]
    pub tora_ft: Option<i32>,
    /// Declared TODA from NOTAMs, if explicitly published.
    #[serde(default)]
    pub toda_ft: Option<i32>,
    /// Declared ASDA from NOTAMs, if explicitly published.
    #[serde(default)]
    pub asda_ft: Option<i32>,
    /// Declared LDA from NOTAMs, if explicitly published.
    #[serde(default)]
    pub lda_ft: Option<i32>,
    /// Strictest wingspan limit in feet on this runway end, if published.
    #[serde(default)]
    pub max_wingspan_ft: Option<i32>,
    /// True when the aircraft wingspan exceeds `max_wingspan_ft`.
    #[serde(default)]
    pub wingspan_blocked: bool,
    /// True if usable for required takeoff distance (`None` = unknown length/unverified restriction).
    #[serde(default)]
    pub meets_takeoff: Option<bool>,
    /// True if usable for required landing distance (`None` = unknown length/unverified restriction).
    #[serde(default)]
    pub meets_landing: Option<bool>,
}

/// Aircraft performance & geometry requirements for deterministic runway evaluation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunwayOperationRequirements {
    /// Minimum required takeoff distance in feet.
    pub required_takeoff_ft: Option<i32>,
    /// Minimum required landing distance in feet.
    pub required_landing_ft: Option<i32>,
    /// Aircraft wingspan in feet (checked against NOTAM wingspan restrictions).
    pub aircraft_wingspan_ft: Option<i32>,
}

/// Deterministic runway availability & remaining length assessment for a single airport.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingRunwayAdequacy {
    /// Primary ICAO/FAA airport code.
    pub airport: String,
    /// Number of surveyed runways with at least one usable end/operation.
    pub open_runway_count: usize,
    /// Number of surveyed runways completely unusable/closed on both ends.
    pub closed_runway_count: usize,
    /// Longest open usable runway length across takeoff/landing in feet (`0` if all closed/unknown).
    pub longest_open_runway_ft: i32,
    /// Longest effective takeoff distance across open ends (`None` = unknown, `Some(0)` = unavailable).
    #[serde(default)]
    pub longest_takeoff_ft: Option<i32>,
    /// Longest effective landing distance across open ends (`None` = unknown, `Some(0)` = unavailable).
    #[serde(default)]
    pub longest_landing_ft: Option<i32>,
    /// Human-readable closed runway labels (e.g. `"15R/33L"` or `"11/29 (E 1090 ft CLSD)"`).
    pub closed_runway_labels: Vec<String>,
    /// Active operational/wingspan/zero-LDA restrictions summarized across NOTAMs.
    #[serde(default)]
    pub restrictions: Vec<String>,
    /// Overall adequacy (`Some(true)` only when all requested operations pass).
    pub meets_required_length: Option<bool>,
    /// True if at least one runway end satisfies `required_takeoff_ft`.
    #[serde(default)]
    pub meets_takeoff_length: Option<bool>,
    /// True if at least one runway end satisfies `required_landing_ft`.
    #[serde(default)]
    pub meets_landing_length: Option<bool>,
    /// Per-runway-end effective distances & check outcomes.
    #[serde(default)]
    pub runway_ends: Vec<RunwayEndAdequacy>,
    /// Concise deterministic English summary line.
    pub summary: String,
}

/// Parsed runway closure extent extracted without regex or LLM.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedClosureExtent {
    /// Entire runway closed (`CLSD`).
    Whole,
    /// Partial closure shortening the runway by `length_ft` feet.
    Partial {
        /// Closed end/side token (`N`, `SW`, etc.).
        side: String,
        /// Closed portion in feet.
        length_ft: i32,
    },
}

/// True when a NOTAM/AIRSPACE item represents TFR or critical special security airspace
/// (DC SFRA / FRZ, National Defense Airspace, Prohibited, VIP movement).
#[must_use]
pub fn is_special_security_airspace(item: &BriefingAttentionItem) -> bool {
    if item.category == BriefingHazardCategory::Tfr {
        return true;
    }
    let upper =
        format!("{} {} {}", item.id, item.encoded_text, item.plain_text).to_ascii_uppercase();
    let security_terms = [
        "SFRA",
        "FRZ",
        "FLIGHT RESTRICTED ZONE",
        "SPECIAL SECURITY",
        "NATIONAL DEFENSE AIRSPACE",
        "VIP MOVEMENT",
        "TFR",
        "PROHIBITED AREA",
        "99.7",
        "FDC 0/0367",
        "FDC 9/139",
        "DCA 09/139",
    ];
    if security_terms.iter().any(|t| upper.contains(t)) {
        return true;
    }
    (item.code.eq_ignore_ascii_case("DCA")
        || item.code.eq_ignore_ascii_case("KDCA")
        || item.id.starts_with("!DCA"))
        && (upper.contains("AIRSPACE") || upper.contains("FLIGHT RESTRICTIONS"))
}

/// True when `item` represents a Tier-0 hazard that must never be dropped or buried.
#[must_use]
pub fn is_tier0_projected(p: &BriefingProjectedItem, key_airports: &[String]) -> bool {
    let item = &p.item;
    if is_special_security_airspace(item)
        || item.category == BriefingHazardCategory::ClosedUnsafeNotam
    {
        return true;
    }
    let upper = item.encoded_text.to_ascii_uppercase();
    let is_key = !item.code.is_empty() && key_airports.iter().any(|k| same_airport(k, &item.code));
    if is_key && is_runway_closure_item(item, &upper) {
        return true;
    }
    if item.category == BriefingHazardCategory::Metar
        && is_key
        && matches!(item.flight_category.as_deref(), Some("LIFR" | "IFR"))
    {
        return true;
    }
    item.category == BriefingHazardCategory::Pirep && item.sections.iter().any(|s| s == "uua")
}

/// True when `item` indicates a closed runway or runway operational/declared-distance restriction.
#[must_use]
pub fn is_runway_closure_item(item: &BriefingAttentionItem, upper_encoded: &str) -> bool {
    let has_rwy_restriction = upper_encoded.contains("CLSD")
        || upper_encoded.contains("DECLARED DIST")
        || upper_encoded.contains("TORA")
        || upper_encoded.contains("ASDA")
        || upper_encoded.contains("LDA ");
    if item.notam_keyword.as_deref() == Some("RWY") && has_rwy_restriction {
        return true;
    }
    item.category == BriefingHazardCategory::ClosedUnsafeNotam
        && upper_encoded.contains("RWY")
        && has_rwy_restriction
}

/// Parses runway token and closure extent (`Whole` vs `Partial`) from NOTAM text.
#[must_use]
pub fn parse_runway_closure_extent(
    item: &BriefingAttentionItem,
) -> Option<(String, ParsedClosureExtent)> {
    parser::parse_closure_for_map(item)
}

/// Computes deterministic remaining open runway lengths & adequacy against surveyed `runway_segments`.
#[must_use]
pub fn assess_airport_runway_adequacy(
    airport_code: &str,
    items: &[BriefingAttentionItem],
    lookup: &dyn BriefingGeoLookup,
    required_runway_ft: Option<i32>,
) -> Option<BriefingRunwayAdequacy> {
    assess_airport_runway_adequacy_with_requirements(
        airport_code,
        items,
        lookup,
        RunwayOperationRequirements {
            required_takeoff_ft: required_runway_ft,
            required_landing_ft: required_runway_ft,
            aircraft_wingspan_ft: None,
        },
    )
}

/// Computes deterministic per-end takeoff/landing & wingspan adequacy against surveyed `runway_segments`.
#[must_use]
pub fn assess_airport_runway_adequacy_with_requirements(
    airport_code: &str,
    items: &[BriefingAttentionItem],
    lookup: &dyn BriefingGeoLookup,
    requirements: RunwayOperationRequirements,
) -> Option<BriefingRunwayAdequacy> {
    let info = lookup.lookup_airport(airport_code)?;
    if info.runway_segments.is_empty() {
        return None;
    }
    Some(assess::evaluate_airport_adequacy(
        &info,
        items,
        requirements,
    ))
}
