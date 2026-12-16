//! Sans-IO Open Mission Systems (OMS) Standard v2.5 (`OMSC-STD-001 Rev M`) foundation.
//!
//! Provides deterministic Service and Subsystem lifecycle state machines, Mission Package
//! Worksheet (MPW) and CSRC/CSAS compliance-tier rollup, Tier 1 and Tier 2 UCI minimum
//! message contracts, strict URI and special-signal exchange validation, a forkable
//! Common Abstraction Layer (CAL) bus, hardware-resource descriptors (time synchronization,
//! SAIF shared apertures, RF/link emulators, FPGA offload ports), and an OMS Verification
//! Cross Reference Matrix (VCRM) checker.

mod cal;
mod error;
mod exchange;
mod hardware;
mod messages;
mod package;
mod state;
#[cfg(test)]
mod tests;
mod vcrm;

pub use cal::{
    CalBusSnapshot, CalBusStats, CalEnvelope, CalQos, CalTopic, CalTransport, DeterministicCalBus,
};
pub use error::OmsError;
pub use exchange::{DataSharingPattern, DataTransferKind, OmsUri, OmsUriScheme, SpecialSignal};
pub use hardware::{
    AnalyticalLinkEmulator, ApertureAllocationRequest, ApertureArbiter, ApertureCapability,
    ApertureGrant, ClockSyncStatus, FpgaKernelKind, FpgaOffloadJob, FpgaOffloadPort,
    FpgaOffloadResult, HardwareResourceDescriptor, LinkChannelRequest, LinkChannelResponse,
    LinkEmulatorPort, RdmaBufferDescriptor, ResourceExecutionTier, ResourceSyncPolicy, RfBandHz,
    SharedApertureCatalog, SoftwareReferenceFpga, SpeadChannelDescriptor, TimeSyncDiscipline,
    VrtStreamDescriptor,
};
pub use messages::{
    Activity, ActivityStatus, Capability, CapabilityStatus, ControlStatus, ElementId, Entity,
    EntityId, MissionId, MissionPlan, MissionPlanStatus, OmsMessage, PositionReport,
    PositionReportDetailed, ProductMetadata, Requirement, RequirementStatus, ResourceAllocation,
    ResourceAllocationStatus, RoutePlan, ServiceSettingsCommand, ServiceSettingsStatus,
    ServiceStatus, ServiceStatusCommand, SignalReport, SubsystemEraseCommand, SubsystemEraseStatus,
    SubsystemSettingsCommand, SubsystemSettingsStatus, SubsystemStateCommand, SubsystemStatus,
    SystemStatus, Task, TaskStatus, is_valid_detailed_position_rate_mhz,
    is_valid_position_rate_mhz,
};
pub use package::{
    ArchitectureElementKind, ComplianceTier, Csas, Csrc, MissionPackageWorksheet, PackageElement,
};
pub use state::{
    EraseStatus, ServiceState, ServiceStateMachine, StatusPeriodSec, SubsystemEraseMode,
    SubsystemState, SubsystemStateMachine, TransitionTrigger,
};
pub use vcrm::{VcrmAuditInput, VcrmCheckItem, VcrmReport, VcrmSeverity, run_vcrm_audit};
