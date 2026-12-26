//! Pure deterministic flight-plan state machine, GeoJSON output, leg metrics, and constraint parsing.

mod airway_leg;
mod corridor;
mod cross_point;
mod mutations;
mod procedure_points;
mod reconcile;
mod unread_text;

pub mod actions;
pub mod constraints;
pub mod geojson;
pub mod icao_format;
pub mod metrics;
pub mod models;
pub mod profile;
pub mod reducer;
pub mod route_words;
pub mod sequencing;

pub use actions::{FlightPlanAction, FlightPlanReduceResult};
pub use constraints::{
    normalize_ascii_route_ident, parse_altitude_constraint, parse_altitude_constraint_feet,
};
pub use corridor::{CorridorFix, resolve_corridor_fixes};
pub use cross_point::CrossPointEdit;
pub use geojson::{CorridorGeoInput, FlightPlanGeoJsonInput, build_flight_plan_geojson};
pub use icao_format::{
    FormattedIcaoRoute, format_icao_coordinate, format_icao_route, icao_point_text,
};
pub use metrics::{
    LegDivision, approx_magnetic_variation_deg, divide_leg, magnetic_to_true_deg,
    true_to_magnetic_deg,
};
pub use models::{
    ActiveHoldPattern, AirwayLeg, FlightPlanState, FlightPlanUndoSnapshot, FlightPlanWaypoint,
    LoadedProcedureSelection, UnreadRoutePart, UnreadRouteText, UnreadRouteWord,
    UnresolvedRoutePart, WaypointAltitudeConstraint, WaypointKind, WaypointTurnDirection,
    WaypointTurnType,
};
pub(crate) use procedure_points::{
    is_arrival_point, is_departure_point, remove_arrival, remove_departure,
};
pub use profile::{
    AlongTrackSamplePoint, AlongTrackSamplesInput, VerticalProfileFixPoint, VerticalProfileInput,
    VerticalProfileSnapshot, VerticalProfileTerrainSample, along_track_sample_coordinates,
    build_vertical_profile_snapshot,
};
pub use reducer::{normalized_state, reduce};
pub use route_words::{
    RouteFieldEdit, RouteTextSource, RouteWord, describe_unresolved_words, edit_route_field,
    read_route_words, route_field_text, split_route_words,
};
pub use sequencing::{SequencingAction, SequencingDecision, SequencingInput, decide_sequencing};
