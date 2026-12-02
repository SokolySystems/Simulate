//! Unified flight-deck, EFB, GCS, and synthetic-vision session orchestrator combining multi-source
//! telemetry links (`Garmin Connext` + `GDL-90` + `Internet ADS-B`), Digital Crown passthrough blend,
//! 3D terrain, 3D airspace, `world-surveillance` traffic fusion, and `Indicate` instruments.

mod navdata;
mod panel;
mod sensors;
mod view;

use crate::airspace::{AirspaceAlert, AirspaceCoordinator, AirspaceRenderVolume};
use crate::blend::{BlendWeights, CrownBlend};
use crate::connext::{
    ConnextEvent, ConnextIngestor, REAL_SESSION_TSV, ReplayRow, apply_connext_event,
    parse_capture_tsv,
};
use crate::error::FlightDeckError;
use crate::fusion::OwnshipSensorFusion;
use crate::gdl90::{Gdl90Decoder, Gdl90Message, apply_gdl90_message};
use crate::instruments::{CameraViewPose, HeadPose, InstrumentScenes, InstrumentSuite};
use crate::kml::{KmlFlightTrack, KmlReplayPlayer};
use crate::navdata::NavdataStore;
use crate::planet::{PlanetaryReference, SkyEvaluator, SkySnapshot};
use crate::scenarios::FlightDeckScenario;
use crate::telemetry::{ActiveRoute, OwnshipIdentity, OwnshipState};
use crate::terrain::{SyntheticTerrainGenerator, TerrainMesh};
use crate::traffic::{TrafficCoordinator, TrafficDisplayTarget};
use world::surveillance::DeliveryPath;
use world_core::DecimalYear;

/// Primary ownship kinematics source driving the flight deck while `world-surveillance` aggregates all enabled traffic feeds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TelemetrySourceMode {
    /// Built-in deterministic flight & traffic scenario (`0..=2`).
    Scenario(FlightDeckScenario),
    /// Recorded `avionics-link` Connext hardware session (`47N`, `N19880`, `JBU1990`, etc.).
    ConnextReplay,
    /// Live Garmin Connext (`ExternalAccessory` `com.garmin.connext` or TCP relay).
    ConnextLive,
    /// Live Wi-Fi GDL-90 UDP (`:4000`) receiver stream (ForeFlight / Sentry / Stratux / Garmin).
    Gdl90Live,
    /// FlightAware / Google Earth KML (`<gx:Track>`, `<LineString>`) or GPX flight track replay.
    KmlReplay,
}

impl Default for TelemetrySourceMode {
    fn default() -> Self {
        Self::Scenario(FlightDeckScenario::NjCorridorCruise)
    }
}

impl TelemetrySourceMode {
    /// Maps a compact integer selector (`0..=6`) to [`TelemetrySourceMode`].
    #[must_use]
    pub const fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Scenario(FlightDeckScenario::NjCorridorCruise),
            1 => Self::Scenario(FlightDeckScenario::HighDensityTrafficCpa),
            2 => Self::Scenario(FlightDeckScenario::KewrApproachWithTfr),
            3 => Self::ConnextReplay,
            4 => Self::ConnextLive,
            6 => Self::KmlReplay,
            _ => Self::Gdl90Live,
        }
    }

    /// Compact integer selector (`0..=6`) for wire serialization.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Scenario(FlightDeckScenario::NjCorridorCruise) => 0,
            Self::Scenario(FlightDeckScenario::HighDensityTrafficCpa) => 1,
            Self::Scenario(FlightDeckScenario::KewrApproachWithTfr) => 2,
            Self::ConnextReplay => 3,
            Self::ConnextLive => 4,
            Self::Gdl90Live => 5,
            Self::KmlReplay => 6,
        }
    }
}

/// Complete, self-contained 2D/3D/XR flight-deck frame snapshot.
#[derive(Clone, Debug)]
pub struct FlightDeckFrameSnapshot {
    /// Explicitly declared planetary body and vertical datum for this frame.
    pub planet: PlanetaryReference,
    /// Active primary ownship kinematics mode.
    pub source_mode: TelemetrySourceMode,
    /// Resolved Digital Crown virtual/reality opacity weights (`passthrough_fraction >= 0.15`).
    pub blend: BlendWeights,
    /// Current ownship navigation and attitude state.
    pub ownship: OwnshipState,
    /// Current headset pose relative to cockpit forward axes.
    pub head_pose: HeadPose,
    /// 3D synthetic terrain and runway/HITS mesh in local ENU metres.
    pub terrain: TerrainMesh,
    /// Extruded 3D controlled/SUA/TFR airspace volumes in local ENU metres.
    pub airspaces: Vec<AirspaceRenderVolume>,
    /// Highest-priority airspace containment or proximity alert.
    pub airspace_alert: AirspaceAlert,
    /// Multi-source `world-surveillance` traffic targets sorted by slant range with callsigns & CPA threats.
    pub traffic: Vec<TrafficDisplayTarget>,
    /// Emitted `Indicate` HWD, HUD, PFD, HSI, and Terrain Volume scene buffers.
    pub instruments: InstrumentScenes,
    /// Total Connext inner records decoded in this session.
    pub connext_records: u64,
    /// Total CRC-valid GDL-90 frames decoded in this session.
    pub gdl90_frames: u64,
}

/// Top-level stateful session driving iPadOS EFB/GCS and Apple Vision Pro flight-deck rendering on an
/// explicitly declared [`PlanetaryReference`].
pub struct FlightDeckSession {
    planet: PlanetaryReference,
    source_mode: TelemetrySourceMode,
    mode_started_ms: Option<u64>,
    epoch: DecimalYear,
    crown: CrownBlend,
    head_pose: HeadPose,
    camera_view: Option<CameraViewPose>,
    fallback_earth_anchor: Option<(f64, f64, f64)>,
    onboard_dem_datum_m: Option<f64>,
    flight_plan_label: Option<String>,
    designated_track_id: Option<u64>,
    last_render_ms: u64,
    ownship: OwnshipState,
    fusion: OwnshipSensorFusion,
    panel_ownship: Option<OwnshipIdentity>,
    panel_route: ActiveRoute,
    gdl90_ownship: Option<OwnshipIdentity>,
    manual_ownship: Option<OwnshipIdentity>,
    internet_adsb_epoch: u32,
    internet_adsb_records: u64,
    connext: ConnextIngestor,
    replay_rows: Vec<ReplayRow>,
    replay_cursor: usize,
    kml_player: Option<KmlReplayPlayer>,
    kml_raw_bytes: Option<Vec<u8>>,
    gdl90: Gdl90Decoder,
    traffic: TrafficCoordinator,
    airspace: AirspaceCoordinator,
    terrain: SyntheticTerrainGenerator,
    instruments: InstrumentSuite,
    sky: SkyEvaluator,
    navdata: NavdataStore,
    panel_discovery: crate::panel_discovery::PanelDiscoveryRegistry,
}

impl FlightDeckSession {
    /// Creates an initialized [`FlightDeckSession`] on an explicitly declared [`PlanetaryReference`].
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError`] if built-in terrain, airspace, or capture fixtures fail validation.
    pub fn new_on(planet: PlanetaryReference) -> Result<Self, FlightDeckError> {
        let replay_rows = parse_capture_tsv(REAL_SESSION_TSV)?;
        Ok(Self {
            planet,
            source_mode: TelemetrySourceMode::default(),
            mode_started_ms: None,
            epoch: crate::airspace::catalog::DEFAULT_EPOCH,
            crown: CrownBlend::default(),
            head_pose: HeadPose::default(),
            camera_view: None,
            fallback_earth_anchor: None,
            onboard_dem_datum_m: None,
            flight_plan_label: None,
            designated_track_id: None,
            last_render_ms: 0,
            ownship: OwnshipState::default(),
            fusion: OwnshipSensorFusion::new(),
            panel_ownship: None,
            panel_route: ActiveRoute::default(),
            gdl90_ownship: None,
            manual_ownship: None,
            internet_adsb_epoch: 1,
            internet_adsb_records: 0,
            connext: ConnextIngestor::new(),
            replay_rows,
            replay_cursor: 0,
            kml_player: None,
            kml_raw_bytes: None,
            gdl90: Gdl90Decoder::new(),
            traffic: TrafficCoordinator::new()?,
            airspace: AirspaceCoordinator::builtin_ny_nj()?,
            terrain: SyntheticTerrainGenerator::builtin_ny_nj()?,
            instruments: InstrumentSuite::new(),
            sky: SkyEvaluator::new(),
            navdata: NavdataStore::default(),
            panel_discovery: crate::panel_discovery::PanelDiscoveryRegistry::new(),
        })
    }

    /// Explicitly declared [`PlanetaryReference`] for this session.
    #[must_use]
    pub const fn planet(&self) -> PlanetaryReference {
        self.planet
    }

    /// Re-declares the active [`PlanetaryReference`], resetting Earth-specific traffic/geomag state.
    pub fn set_planet(&mut self, planet: PlanetaryReference, now_ms: u64) {
        if self.planet == planet {
            return;
        }
        self.planet = planet;
        self.mode_started_ms = None;
        self.ownship = OwnshipState::default();
        self.fusion.reset_kinematics();
        self.traffic.clear();
        if let Some(bytes) = self.kml_raw_bytes.clone()
            && let Ok(track) = KmlFlightTrack::parse_bytes_on(&bytes, &self.planet)
        {
            let mut player = KmlReplayPlayer::new(track, now_ms);
            player.advance_and_sample(now_ms, self.epoch, &self.planet, &mut self.ownship);
            self.kml_player = Some(player);
        }
    }

    /// Sets the conformal HUD vertical field of view (`radians`, clamped to `5°..=120°`).
    pub fn set_hud_vertical_fov_rad(&mut self, fov_rad: f32) {
        self.instruments.set_hud_vertical_fov_rad(fov_rad);
    }

    /// Evaluates ephemeris-driven Sun, Moon, atmosphere, and Johnson-V starfield on `self.planet`.
    pub fn evaluate_sky(
        &mut self,
        utc_unix_s: f64,
        fallback_lat_deg: f64,
        fallback_lon_deg: f64,
        fallback_alt_datum_m: f64,
    ) -> SkySnapshot {
        if fallback_lat_deg.is_finite() && fallback_lon_deg.is_finite() {
            self.fallback_earth_anchor = Some((
                fallback_lat_deg.clamp(-90.0, 90.0),
                fallback_lon_deg.clamp(-180.0, 180.0),
                if fallback_alt_datum_m.is_finite() {
                    fallback_alt_datum_m
                } else {
                    0.0
                },
            ));
        }
        let (lat, lon, alt) = if self.ownship.gnss_valid {
            (
                self.ownship.latitude_deg.unwrap_or(fallback_lat_deg),
                self.ownship.longitude_deg.unwrap_or(fallback_lon_deg),
                self.ownship
                    .best_altitude_m()
                    .unwrap_or(fallback_alt_datum_m),
            )
        } else {
            (fallback_lat_deg, fallback_lon_deg, fallback_alt_datum_m)
        };
        self.sky.evaluate(&self.planet, utc_unix_s, lat, lon, alt)
    }

    /// Packed `[dir_x, dir_y, dir_z, v_mag, r, g, b]` `f32` buffer from the latest [`Self::evaluate_sky`].
    #[must_use]
    pub fn sky_stars_f32(&self) -> &[f32] {
        self.sky.packed_stars_f32()
    }

    /// Number of stars currently stored in [`Self::sky_stars_f32`].
    #[must_use]
    pub fn sky_star_count(&self) -> u32 {
        self.sky.star_count()
    }

    /// Switches primary ownship kinematics mode; keeps live `world-surveillance` tracks intact when
    /// switching between `ConnextLive` and `Gdl90Live`, and clears synthetic tracks when leaving scenarios.
    pub fn set_source_mode(&mut self, mode: TelemetrySourceMode) {
        if self.source_mode == mode {
            return;
        }
        let was_synthetic = matches!(
            self.source_mode,
            TelemetrySourceMode::Scenario(_) | TelemetrySourceMode::ConnextReplay
        );
        let is_synthetic = matches!(
            mode,
            TelemetrySourceMode::Scenario(_) | TelemetrySourceMode::ConnextReplay
        );
        self.source_mode = mode;
        self.mode_started_ms = None;
        self.ownship = OwnshipState::default();
        self.fusion.reset_kinematics();
        if mode == TelemetrySourceMode::ConnextReplay {
            self.connext.reset();
            self.replay_cursor = 0;
        }
        if was_synthetic || is_synthetic {
            self.traffic.clear();
        }
    }

    /// Current [`TelemetrySourceMode`].
    #[must_use]
    pub const fn source_mode(&self) -> TelemetrySourceMode {
        self.source_mode
    }

    /// Sets the normalized Digital Crown turn (`0.0..=1.0`, preserving `>= 15%` passthrough).
    pub fn set_crown_turn(&mut self, turn: f32) {
        self.crown.set_turn(turn);
    }

    /// Current [`CrownBlend`] controller.
    #[must_use]
    pub const fn crown_blend(&self) -> CrownBlend {
        self.crown
    }

    /// Updates pilot headset orientation (`radians`) for HWD off-axis hysteresis.
    pub fn set_head_pose(&mut self, head_pose: HeadPose) {
        self.head_pose = head_pose;
    }

    /// Designates (or clears) a specific ADS-B traffic `track_id` for HUD target lock cues.
    pub fn set_designated_track(&mut self, track_id: Option<u64>) {
        self.designated_track_id = track_id;
    }

    /// Shared access to [`AirspaceCoordinator`].
    #[must_use]
    pub const fn airspace(&self) -> &AirspaceCoordinator {
        &self.airspace
    }

    /// Mutable access to [`AirspaceCoordinator`].
    pub fn airspace_mut(&mut self) -> &mut AirspaceCoordinator {
        &mut self.airspace
    }

    /// Ingests raw Connext bytes from an `ExternalAccessory` or TCP panel link at `now_ms`,
    /// always updating panel ownship identity, `FPN/RP` route state, and `world-surveillance` traffic.
    pub fn ingest_connext_bytes(&mut self, bytes: &[u8], now_ms: u64) -> Vec<Vec<u8>> {
        let batch = self.connext.ingest(bytes, now_ms);
        let drive_ownship = matches!(
            self.source_mode,
            TelemetrySourceMode::ConnextLive | TelemetrySourceMode::Gdl90Live
        );
        let mut scratch = OwnshipState::default();
        for ev in &batch.events {
            match ev {
                ConnextEvent::Traffic {
                    ownship: Some(id), ..
                } => self.panel_ownship = Some(id.clone()),
                ConnextEvent::Route(wps) => self.panel_route.waypoints.clone_from(wps),
                ConnextEvent::RouteProcedures {
                    departure_tag,
                    arrival_tag,
                    approach_tag,
                } => {
                    self.panel_route.departure_tag.clone_from(departure_tag);
                    self.panel_route.arrival_tag.clone_from(arrival_tag);
                    self.panel_route.approach_tag.clone_from(approach_tag);
                }
                ConnextEvent::ActiveLeg(wps) => self.panel_route.apply_active_leg_waypoints(wps),
                _ => {}
            }
            let target_own = if drive_ownship {
                &mut self.ownship
            } else {
                &mut scratch
            };
            let targets = apply_connext_event(target_own, ev, now_ms);
            if self.planet.is_earth_wgs84() {
                for t in &targets {
                    self.traffic
                        .ingest_connext_target(t, DeliveryPath::InstalledAvionics, now_ms)
                        .ok();
                }
            }
        }
        if drive_ownship {
            self.ownship.refresh_geomag_on(self.epoch, &self.planet);
            self.fusion
                .observe_external_kinematics(&self.ownship, now_ms);
        }
        batch.writes
    }

    /// Runs the periodic Connext `FPN/RP` route-poll timer at `now_ms`.
    pub fn tick_connext(&mut self, now_ms: u64) -> Vec<Vec<u8>> {
        self.connext.tick(now_ms).writes
    }

    /// Ingests raw GDL-90 UDP datagram bytes at `now_ms`, always feeding `0x14` traffic and `0x0A`
    /// ownship identity into `world-surveillance`.
    pub fn ingest_gdl90_bytes(&mut self, bytes: &[u8], now_ms: u64) {
        let msgs = self.gdl90.ingest(bytes);
        let connext_fresh = self
            .ownship
            .clock
            .age_ms(crate::telemetry::TelemetryGroup::Position, now_ms)
            .is_some_and(|a| a <= 4_500.0);
        let drive_ownship = self.source_mode == TelemetrySourceMode::Gdl90Live
            || (self.source_mode == TelemetrySourceMode::ConnextLive && !connext_fresh);
        let mut scratch = OwnshipState::default();
        for msg in &msgs {
            if let Gdl90Message::Ownship(rep) = msg {
                self.gdl90_ownship = Some(OwnshipIdentity {
                    mode_s_code: rep.address,
                    callsign: rep.callsign.clone(),
                });
            }
            let target_own = if drive_ownship {
                &mut self.ownship
            } else {
                &mut scratch
            };
            if let Some(target) = apply_gdl90_message(target_own, msg, now_ms)
                && self.planet.is_earth_wgs84()
            {
                self.traffic.ingest_gdl90_target(&target, now_ms).ok();
            }
        }
        if drive_ownship {
            self.ownship.refresh_geomag_on(self.epoch, &self.planet);
            self.fusion
                .observe_external_kinematics(&self.ownship, now_ms);
        }
    }

    /// Advances active scenario or capture replay to monotonic `now_ms` and produces a full [`FlightDeckFrameSnapshot`].
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError`] if scenario evaluation or `Indicate` scene emission fails.
    pub fn render_frame(
        &mut self,
        now_ms: u64,
    ) -> Result<FlightDeckFrameSnapshot, FlightDeckError> {
        self.last_render_ms = now_ms;
        let start_ms = *self.mode_started_ms.get_or_insert(now_ms);
        let elapsed_ms = now_ms.saturating_sub(start_ms);
        self.advance_primary_source(elapsed_ms, now_ms)?;
        if self.ownship.identity.is_none() {
            self.ownship.identity = self.resolved_ownship_identity().0;
        }
        let fused_own = self.fusion.resolve_ownship(
            &self.ownship,
            self.source_mode,
            self.epoch,
            &self.planet,
            now_ms,
        );

        let extra_ids = self.active_ownship_identities();
        let (traffic_list, hud_targets) = self.traffic.snapshot(
            &fused_own,
            &extra_ids,
            self.fallback_earth_anchor,
            &self.planet,
            self.designated_track_id,
            now_ms,
        );
        let route_label = self.effective_route_label();
        let eye_override = self.active_eye_override_for(&fused_own);
        let (terrain_mesh, approach_sel) = self.terrain.build_mesh_with_eye(
            &fused_own,
            &self.planet,
            eye_override,
            route_label.as_deref(),
        );
        let hud_runway = approach_sel.as_ref().map(|a| a.hud_runway);
        let (airspaces, airspace_alert) = self.airspace.snapshot(
            &fused_own,
            &self.planet,
            terrain_mesh.ground_elevation_msl_m,
            self.epoch,
        );
        let instruments = self.instruments.emit_with_view(
            &fused_own,
            &self.planet,
            self.head_pose,
            self.camera_view,
            hud_targets,
            approach_sel.as_ref(),
            hud_runway,
            terrain_mesh.ground_elevation_msl_m,
            now_ms,
        )?;

        Ok(FlightDeckFrameSnapshot {
            planet: self.planet,
            source_mode: self.source_mode,
            blend: self.crown.weights(),
            ownship: fused_own,
            head_pose: self.head_pose,
            terrain: terrain_mesh,
            airspaces,
            airspace_alert,
            traffic: traffic_list,
            instruments,
            connext_records: self.connext.decoded_records(),
            gdl90_frames: self.gdl90.valid_frames(),
        })
    }
}
