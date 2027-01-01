//! Simulation core: master clock, [`Block`] contract, scheduling, dynamics, sensors, and harness.

mod airframe;
pub mod analog;
mod block;
mod camera_sensor;
mod controls;
mod crew_port;
mod flight_model;
mod hitl_bridge;
mod host;
mod instrument;
mod instrument_panel;
#[cfg(feature = "jsbsim")]
mod jsbsim_fdm;
mod kinematic;
mod multi_vessel;
mod multibody_vehicle;
#[cfg(test)]
mod recorded;
mod rigid_body;
mod schedule;
mod session;
mod state;
mod time;
mod turbulence;
mod virtual_camera;
mod visual_harness;
mod weather;

pub use airframe::{
    AirframeArticulation, AirframeLights, CanopyOpening, CockpitControls, ElectricalPose,
    EngineStartMode, EngineStatus, FlapSelector, IgnitionControls, MAX_DOORS, MagnetoSwitch,
    PropellerShaft, PropellerVisualState, SystemControls,
};
pub use block::{Block, BlockError};
pub use camera_sensor::{
    CAMERA_DEFAULT_PERIOD, CameraFrameCapture, CameraMount, CameraPoseEcef, CameraSensorBlock,
    CameraSensorConfig, CameraSensorInput, CameraSensorSnapshot, EnuAnchor, NavigateCameraPose,
};
pub use controls::ControlInputs;
pub use crew_port::{
    ControlWork, CrewAction, CrewObservation, CrewPortError, CrewStationPort, StampedCrewAction,
    StampedCrewObservation,
};
pub use flight_model::coupled_mechanism::{CoupledMechanism, CoupledMechanismState};
pub use flight_model::integration::{MotionTimeScale, VehicleIntegrator};
pub use flight_model::loads::AeroLoad;
pub use hitl_bridge::{
    BridgeError, BridgeSnapshot, BridgeStats, DeliveredResponse, EndpointError, ExternalEndpoint,
    ExternalNodeBridge, HitlSyncMode, StampedResponse,
};
#[cfg(not(target_arch = "wasm32"))]
pub use host::ThreadedHost;
pub use host::{DisplayFrame, FrameSeq, HostError, InlineHost, ShutdownReport, SimHost};
pub use instrument::{SourceValidity, StampedReading};
pub use instrument_panel::{
    AVGAS_LB_PER_GAL, CARDS_PER_SLOT, DRUM_WHEELS_PER_SLOT, EngineGauges, EngineReadout,
    FUEL_TANKS, InstrumentNeedles, MAX_ENGINES, NEEDLE_HANDS_PER_SLOT, NEEDLE_SLOTS,
};
#[cfg(feature = "jsbsim")]
pub use jsbsim_fdm::*;
pub use kinematic::{KinematicInput, KinematicModel};
pub use multi_vessel::{
    InterVesselLink, MultiVesselCoordinator, MultiVesselStepReport, SimVesselId,
};
pub use multibody_vehicle::{
    CarriedDecoupledStep, CarriedReaction, CgTrimConfig, EllipsoidSurfaceProvider, JointDriveInput,
    MultibodyStructuralSnapshot, MultibodySubsystems, MultibodyVehicleBlock,
    MultibodyVehicleConfig, MultibodyVehicleInput, MultibodyVehicleSnapshot,
    MultibodyVehicleTelemetry, PropulsionAssembly, PropulsionCommands, SurfaceContactProvider,
};
pub use rigid_body::{
    PropellantBurn, RigidBody6DofBlock, RigidBodyConfig, RigidBodyInput, RigidBodySnapshot,
    ThrusterWrench,
};
pub use schedule::{RateAdapter, RealTimeClock};
pub use session::{
    ExactSessionSnapshot, SensorChannelId, SensorExposureEvent, SensorSchedule, SessionError,
    SimSession, StampedInputQueue, TimelineCheckpoint, interpolate_vehicle_state,
};
pub use sim_geo::SensorIntrinsics;
pub use state::VehicleState;
pub use time::{SimInstant, TICKS_PER_SECOND, TickSpan};
pub use turbulence::{
    TurbulenceBlock, TurbulenceConfig, TurbulenceInput, TurbulenceOutput, TurbulenceSnapshot,
};
pub use virtual_camera::{
    AirframeVisibility, CameraCaptureEvent, FlybyTracker, MOCK_CAMERA_REPLAY_SCHEMA_VERSION,
    MockCameraIntrinsicsMeta, MockCameraPoseMeta, MockCameraReplayManifest, MockCameraReplayRecord,
    REPLAY_MODE_METADATA_ONLY, SemanticObjectObservation, SolarLightingHint, SpectatorRig,
    VirtualCameraPlacement, VirtualCameraRigBlock, VirtualCameraRigSnapshot, VirtualCameraSpec,
};
pub use visual_harness::{
    FusionEligibility, MapCell, NeesSummary, TwoTierConfig, TwoTierVisualHarness, VisualEstimate,
    VisualFix, VisualFrame, VisualHarnessError,
};
pub use weather::{
    AntiIceControls, IcingBlock, IcingConfig, IcingEffects, IcingInput, IcingSeed, IcingSnapshot,
};
