//! Multi-body EFB, GCS, flight-deck avionics, 3D airspace, surveillance, and synthetic vision adapter.
//!
//! Combines:
//! 1. **Ownship GNSS, AHRS, ADS-B & Bidirectional Panel FPL Links**: `avionics-link` / `PanelConnect`
//!    Garmin Connext CXP record framing, MD5 challenge-response auth, `FPN/RP` / `FPN/RI` route sync
//!    ([`connext`]), FAA GDL-90 `UDP :4000` ([`gdl90`]), and community `readsb` v2 feeds ([`internet_adsb`]).
//! 2. **3D Airspace & Live Operational Notices**: `Flightbag` [`flightbag_core::AirspaceVolume`]s,
//!    pure-Rust `PMTiles` v3 / MVT 2.1 decoding, and `world-notices` TFR / SUA schedules ([`airspace`]).
//! 3. **Multi-Source ADS-B Traffic & Ownship Shadow Omission**: `world-surveillance` track fusion across
//!    Garmin panel, hardware ADS-B, and Internet ADS-B, ownship filtering, and CPA `TA`/`RA` threats ([`traffic`]).
//! 4. **Synthetic Terrain & `Indicate` Flight Instruments**: `sim-scenery` HTAWS terrain + 3D
//!    runway/HITS overlays ([`terrain`]), `indicate-instrument-hmd` HWD, conformal `HUD`, `PFD`, `HSI`,
//!    and 3D `Terrain` Volume ([`instruments`]), governed by [`blend::MIN_PASSTHROUGH_FRACTION`].

pub mod airspace;
pub mod blend;
pub mod connext;
pub mod error;
pub mod fusion;
pub mod gdl90;
pub mod instruments;
pub mod internet_adsb;
pub mod kml;
pub mod navdata;
#[cfg(not(target_arch = "wasm32"))]
pub mod panel_bridge;
pub mod panel_discovery;
pub mod planet;
pub mod route_editor;
pub mod scenarios;
pub mod session;
/// Ownship telemetry state, arrival aging clock, and WMM2025 geomagnetic heading conversion.
pub mod telemetry;
pub mod terrain;
pub mod traffic;
pub mod wire;
pub mod xplane_udp;

pub use airspace::{
    AirspaceAlert, AirspaceAlertLevel, AirspaceClassStyle, AirspaceCoordinator,
    AirspaceRenderVolume,
};
pub use blend::{
    BlendWeights, CrownBlend, DEFAULT_CROWN_TURN, MAX_VIRTUAL_OPACITY, MIN_PASSTHROUGH_FRACTION,
};
pub use connext::{ConnextBatch, ConnextEvent, ConnextIngestor, REAL_SESSION_TSV};
pub use error::FlightDeckError;
pub use fusion::{
    AttitudeFusionMode, DeviceGnssSample, DeviceImuSample, FusionTelemetrySummary,
    OwnshipSensorFusion,
};
pub use gdl90::{Gdl90AhrsReport, Gdl90Decoder, Gdl90Message, Gdl90ParticipantReport};
pub use instruments::{
    CameraViewPose, HUD_FRAME_DIMS, HWD_OVERLAY_DIMS, HeadPose, InstrumentScenes, InstrumentSuite,
    PANEL_FRAME_DIMS, VerifiedGlyph, VerifiedGlyphPack, build_aircraft_state,
    build_aircraft_state_with_approach, verified_glyph_pack,
};
pub use internet_adsb::{INTERNET_ADSB_SOURCE_ID, parse_internet_adsb_observations};
pub use kml::{KmlFlightTrack, KmlReplayStatus, KmlTrackPoint};
pub use navdata::{
    DisplayMetrics, MapSymbologyScale, NavdataCycleWindow, NavdataStore, RenderedAeroSprite,
    compute_map_symbology_scale, render_aero_sprite_rgba,
};
pub use planet::{
    PlanetaryBodyId, PlanetaryReference, STAR_PACKED_STRIDE_F32, SkyEvaluator, SkySnapshot,
};
pub use scenarios::FlightDeckScenario;
pub use session::{FlightDeckFrameSnapshot, FlightDeckSession, TelemetrySourceMode};
pub use telemetry::{
    ActiveRoute, OwnshipIdentity, OwnshipState, RouteWaypoint, TelemetryClock, TelemetryGroup,
};
pub use terrain::{RunwayOverlay3D, SyntheticTerrainGenerator, TerrainMesh};
pub use traffic::{
    SOURCE_MASK_GDL90, SOURCE_MASK_INTERNET, SOURCE_MASK_PANEL, SOURCE_MASK_REPLAY_SIM,
    SurveillanceSourceCounts, TrafficCoordinator, TrafficDisplayTarget, TrafficThreat,
};
pub use wire::{
    DecodedFrameHeader, FRAME_WIRE_MAGIC, FRAME_WIRE_VERSION, GLYPH_WIRE_MAGIC, GLYPH_WIRE_VERSION,
    decode_frame_header, encode_frame_snapshot, encode_glyph_pack,
};
pub use xplane_udp::XPLANE_FOREFLIGHT_UDP_PORT;
