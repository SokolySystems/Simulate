//! Multi-body geodesy/sky reference, Connext & GDL-90 codecs, panel bridges, and
//! `world-surveillance` multi-source traffic deduplication.

pub mod airmass;
pub mod connext;
pub mod error;
pub mod gdl90;
pub mod internet_adsb;
pub mod panel_bridge;
pub mod panel_discovery;
pub mod planet;
pub mod telemetry;
pub mod traffic;
pub mod xplane_udp;

pub use airmass::{AirmassCoordinator, AirmassSummary};

pub use connext::{ConnextBatch, ConnextEvent, ConnextIngestor};
pub use error::FlightDeckError;
pub use gdl90::{Gdl90AhrsReport, Gdl90Decoder, Gdl90Message, Gdl90ParticipantReport};
pub use internet_adsb::{INTERNET_ADSB_SOURCE_ID, parse_internet_adsb_observations};
pub use planet::{
    PlanetaryBodyId, PlanetaryReference, STAR_PACKED_STRIDE_F32, SkyEvaluator, SkySnapshot,
};
pub use telemetry::{
    ActiveRoute, FEET_TO_METRES, FPM_TO_MPS, KNOTS_TO_MPS, OwnshipIdentity, OwnshipState,
    RouteWaypoint, TelemetryClock, TelemetryGroup,
};
pub use traffic::{
    OwnshipFlightPhase, RunwayEnvelope, SOURCE_MASK_GDL90, SOURCE_MASK_INTERNET,
    SOURCE_MASK_PANEL, SOURCE_MASK_REPLAY_SIM, SurveillanceSourceCounts, TrafficContext,
    TrafficCoordinator, TrafficDisplayTarget, TrafficDisplayTier, TrafficFilterMode,
    TrafficThreat,
};
pub use xplane_udp::XPLANE_FOREFLIGHT_UDP_PORT;
