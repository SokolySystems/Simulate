//! FlightDeck EFB/SVS runtime session, sensor fusion, KML replay, `Indicate` HWD/HUD/panel
//! scene feeder, and compact binary wire codecs (`FDKF` / `FDKG`).

pub mod blend;
pub mod flight;
pub mod fusion;
pub mod hwd_config;
pub mod instruments;
pub mod kml;
pub mod layers;
pub mod plan_overrides;
pub mod session;
pub mod ssi;
pub mod user_repo;
pub mod wire;

pub use flightdeck_link::{
    AirmassCoordinator, AirmassSummary, ConnextBatch, ConnextEvent, ConnextIngestor,
    Gdl90AhrsReport, Gdl90Decoder, Gdl90Message, Gdl90ParticipantReport, INTERNET_ADSB_SOURCE_ID,
    OwnshipFlightPhase, RunwayEnvelope, SOURCE_MASK_GDL90, SOURCE_MASK_INTERNET, SOURCE_MASK_PANEL,
    SOURCE_MASK_REPLAY_SIM, STAR_PACKED_STRIDE_F32, SkyEvaluator, SkySnapshot,
    SurveillanceSourceCounts, TrafficContext, TrafficCoordinator, TrafficDisplayTarget,
    TrafficDisplayTier, TrafficFilterMode, TrafficThreat, XPLANE_FOREFLIGHT_UDP_PORT,
    parse_internet_adsb_observations,
};
pub use flightdeck_link::{
    connext, gdl90, internet_adsb, panel_bridge, panel_discovery, traffic, xplane_udp,
};
pub use flightdeck_map::{
    AirspaceAlert, AirspaceAlertLevel, AirspaceClassStyle, AirspaceCoordinator,
    AirspaceRenderVolume, DisplayMetrics, MapSymbologyScale, NavdataCycleWindow, NavdataStore,
    OptimalInsertDisposition, RenderedAeroSprite, RouteLegHit, RunwayOverlay3D, TerrainMesh,
    compute_map_symbology_scale, format_coordinate_ident, nearest_route_leg_hit,
    optimal_insertion_index, render_aero_sprite_rgba, sanitize_route_ident,
};
pub use flightdeck_map::{airspace, navdata, route_editor, terrain};
pub use flightdeck_notam::{
    BriefingArchiveEntry, BriefingItemBadgeEntry, BriefingItemStatusBadge, FacilityNotamSummary,
    NotamCoordinator, NotamError, NotamStatusSummary, NoticeDeltaSummary, SyncAction, SyncContext,
};
pub use flightdeck_ownship::{
    ActiveRoute, FEET_TO_METRES, FPM_TO_MPS, FlightDeckError, KNOTS_TO_MPS, OwnshipIdentity,
    OwnshipState, PlanetaryBodyId, PlanetaryReference, RouteWaypoint, TelemetryClock,
    TelemetryGroup,
};
pub use flightdeck_ownship::{error, planet, telemetry};

pub use blend::{
    BlendWeights, CrownBlend, DEFAULT_CROWN_TURN, MAX_VIRTUAL_OPACITY, MIN_PASSTHROUGH_FRACTION,
};
pub use flight::{FlightRecord, FlightStatus, FlightStore};
pub use fusion::{
    AttitudeFusionMode, DeviceGnssSample, DeviceImuSample, FusionTelemetrySummary,
    OwnshipSensorFusion,
};
pub use hwd_config::{DEFAULT_SSI_ANCHOR_CABIN_M, HwdCockpitConfig};
pub use indicate_instrument_hmd::GLANCE_HOLD_MS;
pub use instruments::{
    CameraViewPose, HUD_FRAME_DIMS, HWD_OVERLAY_DIMS, HeadPose, InstrumentScenes, InstrumentSuite,
    PANEL_FRAME_DIMS, VerifiedGlyph, VerifiedGlyphPack, build_aircraft_state,
    build_aircraft_state_with_approach, verified_glyph_pack,
};
pub use kml::{KmlFlightTrack, KmlReplayStatus, KmlTrackPoint};
pub use layers::LayerConfiguration;
pub use plan_overrides::{apply_waypoint_overrides, extract_waypoint_overrides};
pub use session::{
    FlightDeckFrameSnapshot, FlightDeckSession, TelemetrySourceMode, route_data::ClearanceRouteData,
};
pub use ssi::{
    SsiAirspaceRing, SsiClipShape, SsiClipVolume, SsiIntent, SsiMode, SsiOwnshipMarker,
    SsiRenderFrame, SsiState, SsiTrafficMarker, SsiWaypointMarker,
};
pub use user_repo::UserStoreFplRepo;
pub use wire::{
    DecodedFrameHeader, FRAME_WIRE_MAGIC, FRAME_WIRE_VERSION, GLYPH_WIRE_MAGIC, GLYPH_WIRE_VERSION,
    decode_frame_header, encode_frame_snapshot, encode_glyph_pack,
};
