//! Pure deterministic flight-plan state machine, GeoJSON output, leg metrics, and constraint parsing.

mod corridor;
mod mutations;
mod reconcile;

pub mod constraints;
pub mod geojson;
pub mod metrics;
pub mod models;
pub mod reducer;

pub use constraints::{
    normalize_ascii_route_ident, parse_altitude_constraint, parse_altitude_constraint_feet,
};
pub use corridor::{CorridorFix, resolve_corridor_fixes};
pub use geojson::{CorridorGeoInput, FlightPlanGeoJsonInput, build_flight_plan_geojson};
pub use metrics::{RouteLegMetrics, compute_leg_metrics, great_circle_samples};
pub use models::{
    FlightPlanAction, FlightPlanReduceResult, FlightPlanState, FlightPlanUndoSnapshot,
    FlightPlanWaypoint, LoadedProcedureSelection, WaypointAltitudeConstraint, WaypointKind,
    WaypointTurnDirection, WaypointTurnType,
};
pub use reducer::{normalized_state, reduce};
