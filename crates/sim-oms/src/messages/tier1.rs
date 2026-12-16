//! OMS Tier 1 Minimum Message Set (Table 6.3-1, §6.5.6 PositionReport rates).

use serde::{Deserialize, Serialize};
use sim_spacetime::{SimInstant, sim_instant_serde};

use crate::{
    ElementId, EntityId, EraseStatus, MissionId, OmsUri, ServiceState, SubsystemEraseMode,
    SubsystemState,
};

/// Returns `true` if `rate_milli_hz` is one of the legal OMS low-fidelity `PositionReport`
/// rates (`0.001 Hz = 1 mHz`, `0.5 Hz = 500 mHz`, `1.0 Hz = 1000 mHz`).
#[must_use]
pub const fn is_valid_position_rate_mhz(rate_milli_hz: u32) -> bool {
    matches!(rate_milli_hz, 1 | 500 | 1_000)
}

/// Returns `true` if `rate_milli_hz` is one of the legal OMS `PositionReportDetailed`
/// rates (`1, 5, 10, 20, 50, 100` Hz expressed in millihertz).
#[must_use]
pub const fn is_valid_detailed_position_rate_mhz(rate_milli_hz: u32) -> bool {
    matches!(
        rate_milli_hz,
        1_000 | 5_000 | 10_000 | 20_000 | 50_000 | 100_000
    )
}

/// Authority arbitration status between mission manager and controlled subsystems.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlStatus {
    /// Target element whose control authority is reported.
    pub target: ElementId,
    /// Controlling element currently holding primary authority.
    pub controller: ElementId,
    /// Whether primary control is granted.
    pub in_control: bool,
}

/// OMS Service status heartbeat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceStatus {
    /// Reporting service identifier.
    pub service_id: ElementId,
    /// Current OMS service operational state.
    pub state: ServiceState,
    /// Configured heartbeat period in seconds (`1..=600`).
    pub status_period_sec: u16,
    /// Timestamp of status generation on the simulation master clock.
    #[serde(with = "sim_instant_serde")]
    pub timestamp: SimInstant,
}

/// Command requesting an OMS Service state change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceStatusCommand {
    /// Target service identifier.
    pub service_id: ElementId,
    /// Requested destination state.
    pub requested_state: ServiceState,
}

/// Command requesting an OMS Subsystem state change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubsystemStateCommand {
    /// Target subsystem identifier.
    pub subsystem_id: ElementId,
    /// Requested destination state.
    pub requested_state: SubsystemState,
}

/// OMS Subsystem status heartbeat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubsystemStatus {
    /// Reporting subsystem identifier.
    pub subsystem_id: ElementId,
    /// Current OMS subsystem operational state.
    pub state: SubsystemState,
    /// Configured heartbeat period in seconds (`1..=600`).
    pub status_period_sec: u16,
    /// Timestamp of status generation on the simulation master clock.
    #[serde(with = "sim_instant_serde")]
    pub timestamp: SimInstant,
}

/// Command triggering Classified Data Erase or key zeroization (§6.2.3.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubsystemEraseCommand {
    /// Target subsystem identifier.
    pub subsystem_id: ElementId,
    /// Requested erase mode.
    pub mode: SubsystemEraseMode,
}

/// Security erase/zeroize execution progress status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubsystemEraseStatus {
    /// Reporting subsystem identifier.
    pub subsystem_id: ElementId,
    /// Erase mode currently running or last completed.
    pub mode: SubsystemEraseMode,
    /// Current progress state.
    pub status: EraseStatus,
}

/// Platform-wide system readiness summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SystemStatus {
    /// Platform or mission manager identifier.
    pub system_id: ElementId,
    /// Human-readable mission readiness note.
    pub readiness_summary: String,
    /// Aggregate operational health indicator.
    pub mission_ready: bool,
}

/// Low-fidelity WGS84 entity position report (§6.5.6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionReport {
    /// Reporting entity or platform identifier.
    pub entity_id: EntityId,
    /// Geodetic latitude, radians north.
    pub lat_rad: f64,
    /// Geodetic longitude, radians east.
    pub lon_rad: f64,
    /// Ellipsoidal height above WGS84, metres.
    pub height_m: f64,
    /// North-East-Down velocity vector, m/s.
    pub vel_ned_mps: [f64; 3],
    /// Configured rate in millihertz (`1`, `500`, or `1000`).
    pub rate_milli_hz: u32,
    /// Source observation timestamp.
    #[serde(with = "sim_instant_serde")]
    pub timestamp: SimInstant,
}

/// High-fidelity WGS84 kinematic state report (§6.5.6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PositionReportDetailed {
    /// Reporting entity or platform identifier.
    pub entity_id: EntityId,
    /// Geodetic latitude, radians north.
    pub lat_rad: f64,
    /// Geodetic longitude, radians east.
    pub lon_rad: f64,
    /// Ellipsoidal height above WGS84, metres.
    pub height_m: f64,
    /// North-East-Down velocity vector, m/s.
    pub vel_ned_mps: [f64; 3],
    /// Attitude quaternion `[x, y, z, w]` relative to NED.
    pub attitude_xyzw: [f64; 4],
    /// Body angular rates `[p, q, r]`, rad/s.
    pub body_rates_rad_s: [f64; 3],
    /// Configured rate in millihertz (`1000..=100000`).
    pub rate_milli_hz: u32,
    /// Source observation timestamp.
    #[serde(with = "sim_instant_serde")]
    pub timestamp: SimInstant,
}

/// Route waypoint sequence for platform or weapon navigation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutePlan {
    /// Route plan identifier.
    pub route_id: String,
    /// Assigned vehicle/entity identifier.
    pub entity_id: EntityId,
    /// Ordered `[lat_deg, lon_deg, height_m]` waypoints.
    pub waypoints_deg_m: Vec<[f64; 3]>,
}

/// Tactical or mission-level Task command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Task {
    /// Unique task identifier.
    pub task_id: String,
    /// Target subsystem or service.
    pub assignee: ElementId,
    /// Task type tag (e.g., `"SEAD"`, `"SAR_STRIP"`, `"DATALINK_RELAY"`).
    pub task_kind: String,
    /// Numeric priority (higher = higher priority).
    pub priority: u8,
}

/// Task execution lifecycle report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskStatus {
    /// Referenced task identifier.
    pub task_id: String,
    /// Executing element identifier.
    pub assignee: ElementId,
    /// Whether the task completed cleanly.
    pub completed: bool,
    /// Whether execution faulted or was aborted.
    pub failed: bool,
}

/// Battlespace track / force entity description.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    /// Unique entity identifier.
    pub entity_id: EntityId,
    /// Affiliation tag (e.g., `"FRIENDLY"`, `"HOSTILE"`, `"NEUTRAL"`, `"UNKNOWN"`).
    pub affiliation: String,
    /// Geodetic `[lat_deg, lon_deg, height_m]`.
    pub position_deg_m: [f64; 3],
}

/// Intercepted RF / EMSO signal report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SignalReport {
    /// Sensed signal report identifier.
    pub signal_id: String,
    /// Center carrier frequency in hertz.
    pub center_freq_hz: f64,
    /// Instantaneous bandwidth in hertz.
    pub bandwidth_hz: f64,
    /// Received power in dBm.
    pub rx_power_dbm: f64,
    /// Estimated line-of-bearing azimuth in degrees true.
    pub bearing_deg: f64,
}

/// Descriptor referencing an out-of-band stream or file product URI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProductMetadata {
    /// Product identifier.
    pub product_id: String,
    /// Associated mission identifier.
    pub mission_id: MissionId,
    /// MIME type string (e.g., `"application/octet-stream"`, `"image/nitf"`).
    pub mime_type: String,
    /// Validated OMS URI locating the product bytes.
    pub uri: OmsUri,
}
