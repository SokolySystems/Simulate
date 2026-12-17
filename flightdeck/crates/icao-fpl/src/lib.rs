//! AGPL-3.0-or-later ICAO flight-plan domain engine, user-bound aircraft & pilot profiles,
//! VFR/IFR filing lifecycle state machine, FAA/FS21 policy, `.fpl`/`.gpx` exchange codecs,
//! Flight Service request payload builders, and portable headless EFB ViewModels.

pub mod alerts;
pub mod briefing_payload;
pub mod error;
#[cfg(feature = "exchange")]
pub mod exchange;
pub mod icao;
pub mod identity;
pub mod lifecycle;
pub mod mock;
pub mod plan;
pub mod policy;
pub mod protocol;
#[cfg(feature = "fs-store")]
pub mod store;
pub mod traits;
pub mod vehicle;
#[cfg(feature = "viewmodel")]
pub mod viewmodel;

pub use alerts::{FlightPlanAlert, FlightPlanAlertKind, parse_webhook_alert_json};
pub use error::{
    AuthGateError, FplError, RemoveError, StoreError, ValidationField, ValidationIssue,
    ValidationSeverity,
};
pub use icao::{
    AerodromeLocation, CruisingLevel, CruisingSpeed, DurationHm, Field18, FlightRules, FlightType,
    Item7AircraftId, RouteField, RouteToken, SupplementaryInfo,
};
pub use identity::{AuthSessionGate, PilotContact, PilotProfile, UserId};
pub use lifecycle::{
    ArtccCutoffGroup, FiledPlanMeta, FilingAction, FilingState, FilingStatus, apply_clock_tick,
    apply_lifecycle_action,
};
pub use mock::MockFilingService;
pub use plan::{DepartureSchedule, FlightPlanRecord, IcaoFlightPlan, PlanId};
pub use policy::{FaaFssPolicy, FilingPolicy};
pub use protocol::{
    FilingCommand, HttpMethod, WireRequest, WireResponse, apply_wire_response, prepare_wire_request,
};
#[cfg(feature = "fs-store")]
pub use store::JsonDirStore;
pub use traits::{
    AircraftStore, AlertSink, FilingProvider, FlightPlanAircraft, FlightPlanStore,
    PilotProfileStore, RouteProjection, SyncFilingProvider,
};
pub use vehicle::{
    Adsb1090Code, AdsbUatCode, AdsbVdl4Code, AircraftTypeDesignator, AvionicsEquipment, ComNavCode,
    ComNavEquipment, Dinghies, EmergencyRadios, EquipmentToggle, Field18Defaults, IcaoCodeCatalog,
    IcaoCodeDoc, LifeJackets, SurveillanceEquipment, SurvivalAndAppearance, SurvivalEquipment,
    TransponderCode, UserVehicle, VehicleId, VehicleIdentity, VehiclePerformance,
    WakeTurbulenceCategory, vehicle_code_catalog,
};
