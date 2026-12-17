//! Deterministic Leidos NGB briefing parser, §5.7 grader, spatial anchor, runway adequacy, tour validator, and tool executor.

mod anchor;
mod decode;
mod geojson;
mod models;
mod ngb;
mod panel_summary;
mod runway;
mod tools;
mod tour;

pub use anchor::{
    anchor_all, anchor_item, extract_factual_badges, extract_runway_token, has_altitude_conflict,
    project_items,
};
pub use decode::{
    BriefingDecodedField, DecodedAviationReport, decode_aviation_text, decode_briefing_item,
    decode_metar_text, decode_notam_text, decode_taf_text,
};
pub use geojson::{
    airport_badges, airport_key, build_geojson, build_geojson_with_sub, volume_for_item,
};
pub use models::{
    BriefingAirportBadge, BriefingAirportInfo, BriefingAltitudeDatum, BriefingAltitudeRange,
    BriefingAltitudeReference, BriefingAssistantFallbackReply, BriefingAttentionItem,
    BriefingCameraPreset, BriefingDigest, BriefingEffectiveTime, BriefingError,
    BriefingFilterGroup, BriefingFlightPhase, BriefingFlightRules, BriefingFlightTour,
    BriefingGeoLookup, BriefingGeometry, BriefingHazardCategory, BriefingItemFilter, BriefingKind,
    BriefingPassing, BriefingPlanPromptBundle, BriefingProjectedItem, BriefingRouteWaypoint,
    BriefingRunwayClosureLine, BriefingRunwaySegment, BriefingSeverity, BriefingShortKeyMapping,
    BriefingStopAnchor, BriefingToolRequest, BriefingToolResponse, BriefingTourProvenance,
    BriefingTourStop, EmptyGeoLookup, NgbParseContext, RawTourStopDraft,
};
pub use ngb::{
    is_procedure_notam, notam_id, notam_severity, parse_attention_items, parse_hundreds,
    same_airport, summarize_deterministic, summarize_deterministic_for_flight,
};
pub use panel_summary::{
    BriefingPanelGroup, BriefingPanelSummary, PanelGroupKind, PanelSummaryState,
    build_panel_summary, panel_group_id_for_airport,
};
pub use runway::{
    BriefingMapRunwayClosure, BriefingRunwayAdequacy, MapClosureExtent, ParsedClosureExtent,
    RunwayEndAdequacy, RunwayOperationRequirements, assess_airport_runway_adequacy,
    assess_airport_runway_adequacy_with_requirements, compute_runway_closure_lines,
    is_special_security_airspace, normalize_runway_end, parse_runway_closure_extent,
    same_runway_end,
};
pub use tools::BriefingToolExecutor;
pub use tour::{
    build_deterministic_tour, build_prompt_bundle, build_prompt_bundle_with_runways,
    validate_and_ground_tour,
};
