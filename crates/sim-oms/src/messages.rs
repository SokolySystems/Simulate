//! OMS Universal Command & Control Interface (UCI) Tier 1 and Tier 2 message contracts.

mod tier1;
mod tier2;

use serde::{Deserialize, Serialize};

use crate::ComplianceTier;

pub use tier1::{
    ControlStatus, Entity, PositionReport, PositionReportDetailed, ProductMetadata, RoutePlan,
    ServiceStatus, ServiceStatusCommand, SignalReport, SubsystemEraseCommand, SubsystemEraseStatus,
    SubsystemStateCommand, SubsystemStatus, SystemStatus, Task, TaskStatus,
    is_valid_detailed_position_rate_mhz, is_valid_position_rate_mhz,
};
pub use tier2::{
    Activity, ActivityStatus, Capability, CapabilityStatus, MissionPlan, MissionPlanStatus,
    Requirement, RequirementStatus, ResourceAllocation, ResourceAllocationStatus,
    ServiceSettingsCommand, ServiceSettingsStatus, SubsystemSettingsCommand,
    SubsystemSettingsStatus,
};

/// Stable identifier of an OMS Platform, Subsystem, or Service element.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ElementId(pub String);

/// Stable identifier of a tracked tactical or cooperative Entity.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EntityId(pub String);

/// Stable identifier of a Mission or MissionPlan.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct MissionId(pub String);

/// Envelope payload covering OMS Table 6.3-1 (Tier 1) and Table 6.3-2/3 (Tier 2) minimum sets.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum OmsMessage {
    /// Authority / control arbitration status.
    ControlStatus(ControlStatus),
    /// Service operational status heartbeat.
    ServiceStatus(ServiceStatus),
    /// Command requesting a service state transition.
    ServiceStatusCommand(ServiceStatusCommand),
    /// Command requesting a subsystem state transition.
    SubsystemStateCommand(SubsystemStateCommand),
    /// Subsystem operational status heartbeat.
    SubsystemStatus(SubsystemStatus),
    /// Command initiating Classified Data Erase or key zeroization.
    SubsystemEraseCommand(SubsystemEraseCommand),
    /// Erase/zeroization progress status.
    SubsystemEraseStatus(SubsystemEraseStatus),
    /// Aggregate platform/mission-system status.
    SystemStatus(SystemStatus),
    /// Low-fidelity entity position report (0.001, 0.5, or 1.0 Hz).
    PositionReport(PositionReport),
    /// High-fidelity vehicle kinematics report (1, 5, 10, 20, 50, or 100 Hz).
    PositionReportDetailed(PositionReportDetailed),
    /// Route waypoint sequence plan.
    RoutePlan(RoutePlan),
    /// Tactical/mission task directive.
    Task(Task),
    /// Task execution progress report.
    TaskStatus(TaskStatus),
    /// Correlated track / battlespace entity state.
    Entity(Entity),
    /// RF/EMSO intercepted or sensed signal report.
    SignalReport(SignalReport),
    /// Metadata descriptor referencing a streamed or file product URI.
    ProductMetadata(ProductMetadata),
    /// Command configuring Tier 2 service settings.
    ServiceSettingsCommand(ServiceSettingsCommand),
    /// Applied Tier 2 service settings status.
    ServiceSettingsStatus(ServiceSettingsStatus),
    /// Command configuring Tier 2 subsystem settings.
    SubsystemSettingsCommand(SubsystemSettingsCommand),
    /// Applied Tier 2 subsystem settings status.
    SubsystemSettingsStatus(SubsystemSettingsStatus),
    /// Declared mission capability advertisement.
    Capability(Capability),
    /// Dynamic capability availability status.
    CapabilityStatus(CapabilityStatus),
    /// Scheduled mission activity definition.
    Activity(Activity),
    /// Activity execution status.
    ActivityStatus(ActivityStatus),
    /// Mission requirement definition.
    Requirement(Requirement),
    /// Requirement satisfaction status.
    RequirementStatus(RequirementStatus),
    /// Multi-asset / multi-leg mission plan.
    MissionPlan(MissionPlan),
    /// Mission plan execution status.
    MissionPlanStatus(MissionPlanStatus),
    /// Shared resource (aperture/power/link) allocation request.
    ResourceAllocation(ResourceAllocation),
    /// Resource allocation arbitration outcome.
    ResourceAllocationStatus(ResourceAllocationStatus),
}

impl OmsMessage {
    /// Returns the minimum OMS compliance tier that includes this message type.
    #[must_use]
    pub const fn tier(&self) -> ComplianceTier {
        match self {
            Self::ControlStatus(_)
            | Self::ServiceStatus(_)
            | Self::ServiceStatusCommand(_)
            | Self::SubsystemStateCommand(_)
            | Self::SubsystemStatus(_)
            | Self::SubsystemEraseCommand(_)
            | Self::SubsystemEraseStatus(_)
            | Self::SystemStatus(_)
            | Self::PositionReport(_)
            | Self::PositionReportDetailed(_)
            | Self::RoutePlan(_)
            | Self::Task(_)
            | Self::TaskStatus(_)
            | Self::Entity(_)
            | Self::SignalReport(_)
            | Self::ProductMetadata(_) => ComplianceTier::Tier1,
            Self::ServiceSettingsCommand(_)
            | Self::ServiceSettingsStatus(_)
            | Self::SubsystemSettingsCommand(_)
            | Self::SubsystemSettingsStatus(_)
            | Self::Capability(_)
            | Self::CapabilityStatus(_)
            | Self::Activity(_)
            | Self::ActivityStatus(_)
            | Self::Requirement(_)
            | Self::RequirementStatus(_)
            | Self::MissionPlan(_)
            | Self::MissionPlanStatus(_)
            | Self::ResourceAllocation(_)
            | Self::ResourceAllocationStatus(_) => ComplianceTier::Tier2,
        }
    }

    /// Returns the canonical OMS UCI message topic string.
    #[must_use]
    pub const fn topic_name(&self) -> &'static str {
        match self {
            Self::ControlStatus(_) => "uci.ControlStatus",
            Self::ServiceStatus(_) => "uci.ServiceStatus",
            Self::ServiceStatusCommand(_) => "uci.ServiceStatusCommand",
            Self::SubsystemStateCommand(_) => "uci.SubsystemStateCommand",
            Self::SubsystemStatus(_) => "uci.SubsystemStatus",
            Self::SubsystemEraseCommand(_) => "uci.SubsystemEraseCommand",
            Self::SubsystemEraseStatus(_) => "uci.SubsystemEraseStatus",
            Self::SystemStatus(_) => "uci.SystemStatus",
            Self::PositionReport(_) => "uci.PositionReport",
            Self::PositionReportDetailed(_) => "uci.PositionReportDetailed",
            Self::RoutePlan(_) => "uci.RoutePlan",
            Self::Task(_) => "uci.Task",
            Self::TaskStatus(_) => "uci.TaskStatus",
            Self::Entity(_) => "uci.Entity",
            Self::SignalReport(_) => "uci.SignalReport",
            Self::ProductMetadata(_) => "uci.ProductMetadata",
            Self::ServiceSettingsCommand(_) => "uci.ServiceSettingsCommand",
            Self::ServiceSettingsStatus(_) => "uci.ServiceSettingsStatus",
            Self::SubsystemSettingsCommand(_) => "uci.SubsystemSettingsCommand",
            Self::SubsystemSettingsStatus(_) => "uci.SubsystemSettingsStatus",
            Self::Capability(_) => "uci.Capability",
            Self::CapabilityStatus(_) => "uci.CapabilityStatus",
            Self::Activity(_) => "uci.Activity",
            Self::ActivityStatus(_) => "uci.ActivityStatus",
            Self::Requirement(_) => "uci.Requirement",
            Self::RequirementStatus(_) => "uci.RequirementStatus",
            Self::MissionPlan(_) => "uci.MissionPlan",
            Self::MissionPlanStatus(_) => "uci.MissionPlanStatus",
            Self::ResourceAllocation(_) => "uci.ResourceAllocation",
            Self::ResourceAllocationStatus(_) => "uci.ResourceAllocationStatus",
        }
    }
}
