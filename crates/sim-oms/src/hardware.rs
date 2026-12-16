//! Hardware-in-the-loop (HIL), FPGA, RF aperture, and RF link emulator resource fabric contracts.

mod aperture;
mod fpga;
mod rf_link;

use serde::{Deserialize, Serialize};

use crate::OmsUri;

pub use aperture::{
    ApertureAllocationRequest, ApertureArbiter, ApertureCapability, ApertureGrant, RfBandHz,
    SharedApertureCatalog,
};
pub use fpga::{
    FpgaKernelKind, FpgaOffloadJob, FpgaOffloadPort, FpgaOffloadResult, SoftwareReferenceFpga,
};
pub use rf_link::{
    AnalyticalLinkEmulator, LinkChannelRequest, LinkChannelResponse, LinkEmulatorPort,
    RdmaBufferDescriptor, SpeadChannelDescriptor, VrtStreamDescriptor,
};

/// Time synchronization discipline governing an external hardware or simulated resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TimeSyncDiscipline {
    /// Logical deterministic integer master clock (`SimInstant`).
    SimMasterClock,
    /// IEEE 1588v2 Precision Time Protocol (PTP).
    PtpIeee1588v2,
    /// Hardware 1PPS pulse plus IRIG-B timecode.
    OnePpsIrigB,
    /// MIL-STD Precise Time and Time Interval (PTTI) bus.
    PttiMilStd,
    /// Coarse Network Time Protocol (NTP) discipline.
    Ntp,
}

/// Measured synchronization health of a hardware resource clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClockSyncStatus {
    /// Active timing reference discipline.
    pub discipline: TimeSyncDiscipline,
    /// Whether phase/frequency lock is currently held.
    pub locked: bool,
    /// Estimated signed clock offset from reference in nanoseconds.
    pub offset_ns: i64,
    /// Peak-to-peak RMS/bound jitter in nanoseconds.
    pub jitter_ns: u64,
    /// Elapsed holdover duration in seconds if reference was lost.
    pub holdover_sec: u32,
}

impl ClockSyncStatus {
    /// Creates a locked deterministic simulation clock status.
    #[must_use]
    pub const fn sim_locked() -> Self {
        Self {
            discipline: TimeSyncDiscipline::SimMasterClock,
            locked: true,
            offset_ns: 0,
            jitter_ns: 0,
            holdover_sec: 0,
        }
    }
}

/// Fidelity and execution tier of an OMS hardware or surrogate resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ResourceExecutionTier {
    /// Pure analytical or reduced-order Rust model (`wasm32`-safe, deterministic).
    VirtualAnalytical = 0,
    /// Cycle-accurate / RTL / software-in-the-loop emulator.
    EmulatedSil = 1,
    /// Physical FPGA / RF SoC / hardware running in loopback bench mode.
    HardwareLoopback = 2,
    /// Live connected FPGA + RF front-end + RF/network channel emulator bench.
    LiveHardware = 3,
}

/// Synchronization contract between the simulation clock and an external resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ResourceSyncPolicy {
    /// Simulation blocks at barrier until reply, delivering deterministically after `processing_delay_us`.
    LockstepBarrier {
        /// Deterministic latency charged on the master clock in microseconds.
        processing_delay_us: u64,
    },
    /// Real-time non-blocking exchange where responses carry timestamps and stale arrivals drop.
    RealTimeStamped {
        /// Maximum acceptable staleness budget in microseconds.
        max_staleness_us: u64,
    },
}

/// Registration descriptor for an external FPGA, SDR/RF, or RF/link emulator resource.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareResourceDescriptor {
    /// Unique resource identifier.
    pub resource_id: String,
    /// Descriptive label.
    pub label: String,
    /// Execution fidelity tier.
    pub tier: ResourceExecutionTier,
    /// Synchronization mode with master simulation clock.
    pub sync_policy: ResourceSyncPolicy,
    /// Time synchronization status.
    pub time_sync: ClockSyncStatus,
    /// Optional OMS URI addressing the control/data endpoint.
    pub endpoint_uri: Option<OmsUri>,
}
