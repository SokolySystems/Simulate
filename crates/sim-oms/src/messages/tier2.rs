//! OMS Tier 2 Minimum Message Set (Table 6.3-2 and Table 6.3-3).

use serde::{Deserialize, Serialize};

use crate::{ElementId, MissionId};

/// Tier 2 command updating runtime service parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceSettingsCommand {
    /// Target service identifier.
    pub service_id: ElementId,
    /// Key-value parameter pairs.
    pub settings: Vec<(String, String)>,
}

/// Tier 2 status confirming active service parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceSettingsStatus {
    /// Reporting service identifier.
    pub service_id: ElementId,
    /// Active key-value parameter pairs.
    pub active_settings: Vec<(String, String)>,
}

/// Tier 2 command updating subsystem operating mode parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubsystemSettingsCommand {
    /// Target subsystem identifier.
    pub subsystem_id: ElementId,
    /// Key-value parameter pairs.
    pub settings: Vec<(String, String)>,
}

/// Tier 2 status confirming active subsystem parameters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubsystemSettingsStatus {
    /// Reporting subsystem identifier.
    pub subsystem_id: ElementId,
    /// Active key-value parameter pairs.
    pub active_settings: Vec<(String, String)>,
}

/// Tier 2 capability advertisement describing what a subsystem/service can execute.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Capability {
    /// Capability identifier.
    pub capability_id: String,
    /// Providing element identifier.
    pub provider: ElementId,
    /// Capability domain label (e.g., `"AESA_TRACK"`, `"LINK16_TX"`, `"SATCOM"`).
    pub domain: String,
}

/// Dynamic readiness of an advertised capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapabilityStatus {
    /// Referenced capability identifier.
    pub capability_id: String,
    /// Whether the capability can accept new tasks now.
    pub available: bool,
}

/// Scheduled OMS Mission Activity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    /// Unique activity identifier.
    pub activity_id: String,
    /// Parent mission identifier.
    pub mission_id: MissionId,
    /// Executing element identifier.
    pub executor: ElementId,
}

/// Activity execution status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivityStatus {
    /// Referenced activity identifier.
    pub activity_id: String,
    /// Whether the activity is currently active.
    pub active: bool,
}

/// Mission-level requirement assigned to planner/autonomy services.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Requirement {
    /// Requirement identifier.
    pub requirement_id: String,
    /// Parent mission identifier.
    pub mission_id: MissionId,
    /// Summary of effect or collection objective.
    pub objective: String,
}

/// Requirement fulfillment progress report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequirementStatus {
    /// Referenced requirement identifier.
    pub requirement_id: String,
    /// Whether the requirement is satisfied.
    pub satisfied: bool,
}

/// Tier 2 Mission Plan grouping routes, tasks, and requirements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionPlan {
    /// Mission plan identifier.
    pub mission_id: MissionId,
    /// Revision counter.
    pub revision: u32,
    /// Task identifiers included in this plan.
    pub task_ids: Vec<String>,
}

/// Execution state of a Mission Plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MissionPlanStatus {
    /// Referenced mission plan identifier.
    pub mission_id: MissionId,
    /// Active revision number.
    pub revision: u32,
    /// Whether execution is committed and running.
    pub executing: bool,
}

/// Tier 2 request to reserve shared platform resources (RF aperture, prime power, cooling).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceAllocation {
    /// Request identifier.
    pub allocation_id: String,
    /// Requesting element.
    pub requester: ElementId,
    /// Resource identifier (e.g., `"AESA_FWD"`).
    pub resource_id: String,
    /// Numeric priority.
    pub priority: u8,
}

/// Arbitration outcome for a [`ResourceAllocation`] request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResourceAllocationStatus {
    /// Referenced allocation request identifier.
    pub allocation_id: String,
    /// Whether access was granted.
    pub granted: bool,
    /// Reason if denied or preempted.
    pub detail: String,
}
