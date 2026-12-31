//! Outside-scene camera view alignment, dynamic `DesignFrame` HUD re-emission, KML
//! replay stepping, and surveyed airport runway GeoJSON queries for [`super::FlightDeckSession`].

use super::{FlightDeckFrameSnapshot, FlightDeckSession, TelemetrySourceMode};
use crate::instruments::{CameraViewPose, InstrumentScenes};
use crate::kml::{KmlFlightTrack, KmlReplayPlayer, KmlReplayStatus};
use flightdeck_map::airspace::AirspaceAlert;
use flightdeck_map::terrain::runways::{
    RunwayEyeAnchor, build_airport_runways_geojson, extract_route_airport_codes,
    lookup_airport_json_with_comms,
};
use flightdeck_map::terrain::{TerrainMesh, resolve_pad_surface_and_approach};
use flightdeck_ownship::error::FlightDeckError;
use flightdeck_ownship::telemetry::OwnshipState;

impl FlightDeckSession {
    /// Designates (or clears) a specific ADS-B traffic `track_id` for HUD target lock cues.
    pub fn set_designated_track(&mut self, track_id: Option<u64>) {
        self.designated_track_id = track_id;
    }

    /// Sets or clears the pilot's active EFB/GCS flight-plan route string (`"KEWR → SBJ → N51"`).
    pub fn set_flight_plan_route(&mut self, route_label: Option<&str>) {
        self.flight_plan_label = route_label
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
    }

    /// Explicitly activates or clears an approach runway end (`("KEWR", "22L")`) for HITS gates
    /// and HUD CDI/VDEV approach guidance. Defaults to `None` (flat extended centerlines only).
    pub fn set_active_approach_runway(&mut self, approach: Option<(&str, &str)>) {
        self.active_approach_runway = approach.and_then(|(apt, desig)| {
            let a = apt.trim().to_ascii_uppercase();
            let d = desig.trim().to_ascii_uppercase();
            (!a.is_empty() && !d.is_empty()).then_some((a, d))
        });
    }

    /// Currently active explicit approach runway end (`(airport_code, designator)`), if any.
    #[must_use]
    pub fn active_approach_runway(&self) -> Option<(&str, &str)> {
        self.active_approach_runway
            .as_ref()
            .map(|(a, d)| (a.as_str(), d.as_str()))
    }

    pub(super) fn effective_active_approach(&self) -> Option<(&str, &str)> {
        if self.obs_selected() {
            return None;
        }
        self.active_approach_runway()
    }

    pub(super) fn active_guidance_selection<'a>(
        &self,
        sel: Option<&'a flightdeck_map::terrain::runways::ApproachRunwaySelection>,
        own: &OwnshipState,
    ) -> Option<&'a flightdeck_map::terrain::runways::ApproachRunwaySelection> {
        sel.filter(|_| self.has_active_approach(own))
    }

    pub(super) fn has_active_approach(&self, own: &OwnshipState) -> bool {
        if self.obs_selected() {
            return false;
        }
        self.active_approach_runway.is_some()
            || own
                .route
                .approach_tag
                .as_deref()
                .is_some_and(|t| !t.trim().is_empty())
            || self
                .panel_state
                .route
                .approach_tag
                .as_deref()
                .is_some_and(|t| !t.trim().is_empty())
    }

    /// Resolves an airport identifier (`"KHSV"`, `"KMEM"`, `"N51"`, `"KEWR"`) on `self.planet`.
    #[must_use]
    pub fn lookup_airport(&self, code: &str) -> String {
        lookup_airport_json_with_comms(&self.planet, code, self.navdata.comms())
    }

    pub(super) fn effective_route_label(&self) -> Option<String> {
        if let Some(player) = &self.kml_player {
            let kml_lbl = player.route_label();
            if !kml_lbl.is_empty() {
                return Some(kml_lbl.to_owned());
            }
        }
        self.flight_plan_label.clone()
    }

    /// Updates the outside-scene 3D camera pose and optional onboard terrain DEM sample (`m` above datum).
    pub fn set_camera_view_pose(
        &mut self,
        camera_view: Option<CameraViewPose>,
        onboard_dem_datum_m: Option<f64>,
    ) {
        self.camera_view = camera_view;
        self.onboard_dem_datum_m = onboard_dem_datum_m.filter(|v| v.is_finite());
        let own_ref = self.last_fused_ownship.as_ref().unwrap_or(&self.ownship);
        self.instruments.update_hud_camera_view(
            own_ref,
            self.camera_view,
            self.onboard_dem_datum_m,
        );
    }

    /// Sets the atomic FPV look offset (`Some((yaw_deg, pitch_deg))`) when running in EFB SVS FPV mode,
    /// keeping `body_from_view` strictly `Quat::IDENTITY` at `(0, 0)` and locked to one-step HUD updates.
    pub fn set_fpv_look_offset(&mut self, offset_deg: Option<(f64, f64)>) {
        self.fpv_look_offset_deg =
            offset_deg.filter(|(yaw, pitch)| yaw.is_finite() && pitch.is_finite());
        let own_ref = self.last_fused_ownship.as_ref().unwrap_or(&self.ownship);
        self.instruments
            .set_fpv_look_offset(own_ref, self.camera_view, self.fpv_look_offset_deg);
    }

    /// Re-emits the conformal HUD scene into the exact `(width, height)` `DesignFrame` requested.
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Instrument`] if `Indicate` scene encoding fails.
    pub fn emit_hud_scene(&mut self, width: f32, height: f32) -> Result<Vec<u8>, FlightDeckError> {
        self.instruments.emit_hud_for_frame(width, height)
    }

    /// Produces a lightweight iPad EFB/SVS frame snapshot (`ownship`, `traffic`, conformal `HUD`
    /// state, and ground elevation) without building unused 3D terrain meshes, airspaces, or
    /// `Vision Pro` instrument panels.
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError`] if primary scenario evaluation fails.
    pub fn render_pad_frame(
        &mut self,
        now_ms: u64,
    ) -> Result<FlightDeckFrameSnapshot, FlightDeckError> {
        self.render_pad_frame_at(now_ms, now_ms)
    }

    /// Predict only device attitude to display time. Sensor validity and replay use the frame clock.
    ///
    /// # Errors
    /// Propagates source evaluation errors.
    pub fn render_pad_frame_at(
        &mut self,
        now_ms: u64,
        presentation_ms: u64,
    ) -> Result<FlightDeckFrameSnapshot, FlightDeckError> {
        self.last_render_ms = now_ms;
        self.apply_due_gps(now_ms);
        let start_ms = *self.mode_started_ms.get_or_insert(now_ms);
        let elapsed_ms = now_ms.saturating_sub(start_ms);
        self.advance_primary_source(elapsed_ms, now_ms)?;
        if self.ownship.identity.is_none() {
            self.ownship.identity = self.resolved_ownship_identity().0;
        }
        let mut fused_own = self.local_ownship(now_ms);
        self.pad_readings(&mut fused_own, now_ms, presentation_ms);
        let extra_ids = self.active_ownship_identities();
        let route_label = self.effective_route_label();
        let eye_override = self.active_eye_override_for(&fused_own);
        let (ground_elevation_msl_m, agl_ft, approach_sel) = resolve_pad_surface_and_approach(
            &fused_own,
            &self.planet,
            eye_override,
            route_label.as_deref(),
        );
        let traffic_ctx = self.build_traffic_context(approach_sel.as_ref());
        let (traffic_list, _hud_targets) = self.traffic.snapshot_with_context(
            &fused_own,
            &extra_ids,
            self.fallback_earth_anchor,
            &self.planet,
            self.designated_track_id,
            agl_ft,
            &traffic_ctx,
            now_ms,
        );
        let ownship_phase = self.traffic.last_counts().ownship_phase;
        let hud_approach = approach_sel.as_ref().filter(|_| !self.obs_selected());
        self.instruments.prepare_hud_state(
            &fused_own,
            &self.planet,
            self.camera_view,
            hud_approach,
            ground_elevation_msl_m,
            now_ms,
        );
        fused_own.readings = self.instruments.readings();
        self.publish_ownship(&fused_own);

        Ok(FlightDeckFrameSnapshot {
            planet: self.planet,
            source_mode: self.source_mode,
            blend: self.crown.weights(),
            ownship: fused_own,
            head_pose: self.head_pose,
            terrain: TerrainMesh {
                ground_elevation_msl_m,
                agl_ft,
                ..TerrainMesh::default()
            },
            airspaces: Vec::new(),
            airspace_alert: AirspaceAlert::default(),
            traffic: traffic_list,
            ownship_phase,
            instruments: InstrumentScenes::default(),
            connext_records: self.connext.decoded_records(),
            gdl90_frames: self.gdl90.valid_frames(),
        })
    }

    /// Generates a GeoJSON `FeatureCollection` of surveyed airport runway polygons, centerlines,
    /// approach feathers, and threshold designators on `WGS-84` Earth.
    #[must_use]
    pub fn airport_runways_geojson(
        &self,
        center_lat_deg: f64,
        center_lon_deg: f64,
        radius_km: f64,
    ) -> String {
        let route_label = self.effective_route_label();
        let route_codes = extract_route_airport_codes(&self.ownship, route_label.as_deref());
        build_airport_runways_geojson(
            &self.planet,
            center_lat_deg,
            center_lon_deg,
            radius_km,
            &route_codes,
        )
    }

    /// Parses KML or GPX flight track bytes on `self.planet` and activates [`TelemetrySourceMode::KmlReplay`].
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::KmlTrack`] if `bytes` cannot be decoded as a valid KML/GPX track.
    pub fn load_kml_bytes(&mut self, bytes: &[u8], now_ms: u64) -> Result<(), FlightDeckError> {
        let track = KmlFlightTrack::parse_bytes_on(bytes, &self.planet)?;
        let mut player = KmlReplayPlayer::new(track, now_ms);
        self.source_mode = TelemetrySourceMode::KmlReplay;
        self.mode_started_ms = Some(now_ms);
        self.ownship = OwnshipState::default();
        player.advance_and_sample(now_ms, self.epoch, &self.planet, &mut self.ownship);
        self.kml_player = Some(player);
        self.kml_raw_bytes = Some(bytes.to_vec());
        Ok(())
    }

    /// Clears any loaded KML/GPX track preview and returns to `TelemetrySourceMode::Gdl90Live`.
    pub fn clear_kml_replay(&mut self) {
        self.kml_player = None;
        self.kml_raw_bytes = None;
        if self.source_mode == TelemetrySourceMode::KmlReplay {
            self.set_source_mode(TelemetrySourceMode::default());
        }
    }

    /// Updates KML replay pause state and speed multiplier (`0.25x..=30.0x`) at `now_ms`.
    pub fn set_kml_playback(&mut self, paused: bool, speed_multiplier: f64, now_ms: u64) {
        if let Some(player) = &mut self.kml_player {
            player.set_playback(paused, speed_multiplier, now_ms);
        }
    }

    /// Seeks KML replay cursor to normalized `fraction` (`0.0..=1.0`) at `now_ms`.
    pub fn seek_kml_fraction(&mut self, fraction: f64, now_ms: u64) {
        if let Some(player) = &mut self.kml_player {
            player.seek_fraction(fraction, now_ms);
            player.advance_and_sample(now_ms, self.epoch, &self.planet, &mut self.ownship);
        }
    }

    /// Current KML replay progress, speed, and metadata snapshot.
    #[must_use]
    pub fn kml_status(&self) -> KmlReplayStatus {
        self.kml_player
            .as_ref()
            .map_or_else(KmlReplayStatus::default, KmlReplayPlayer::status)
    }

    /// Loaded KML track metadata and `[lon, lat, alt_m]` polyline JSON (`"{}"` when none loaded).
    #[must_use]
    pub fn kml_track_json(&self) -> String {
        self.kml_player
            .as_ref()
            .map_or_else(|| "{}".to_owned(), KmlReplayPlayer::summary_json)
    }

    /// Serializes the current unified soft air-wall [`flightdeck_map::airspace::barrier::BarrierShaderGlobalState`]
    /// as UTF-8 JSON (`"null"` when ownship lacks a valid Earth WGS-84 position).
    #[must_use]
    pub fn airspace_barrier_json(&self) -> String {
        use flightdeck_map::airspace::barrier::{
            BarrierShaderGlobalState, FixedWingBarrierParams, OwnshipBarrierState,
        };
        let own = self.last_fused_ownship.as_ref().unwrap_or(&self.ownship);
        let Some(own_geo) = own.valid_earth_wgs84_position(&self.planet) else {
            return "null".to_owned();
        };
        let alt_m = own
            .camera_height_m()
            .unwrap_or(own_geo.ellipsoidal_height_m);
        let gs_mps = own
            .ground_speed_kt
            .filter(|v| v.is_finite() && *v >= 0.0)
            .unwrap_or(0.0)
            * 0.514_444_444;
        let track_rad = own
            .ground_track_true_deg
            .or(own.true_heading_deg)
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            .to_radians();
        let vz_mps = own
            .vertical_speed_fpm
            .filter(|v| v.is_finite())
            .unwrap_or(0.0)
            * 0.005_08;
        let state = BarrierShaderGlobalState::from_ownship(
            OwnshipBarrierState {
                lat_deg: own_geo.latitude_deg,
                lon_deg: own_geo.longitude_deg,
                alt_m,
                vel_east_mps: gs_mps * libm::sin(track_rad),
                vel_north_mps: gs_mps * libm::cos(track_rad),
                vel_up_mps: vz_mps,
            },
            FixedWingBarrierParams::default(),
        );
        serde_json::to_string(&state).unwrap_or_else(|_| "null".to_owned())
    }

    pub(super) fn advance_primary_source(
        &mut self,
        _elapsed_ms: u64,
        now_ms: u64,
    ) -> Result<(), FlightDeckError> {
        match self.source_mode {
            TelemetrySourceMode::KmlReplay => {
                if let Some(player) = &mut self.kml_player {
                    player.advance_and_sample(now_ms, self.epoch, &self.planet, &mut self.ownship);
                }
            }
            TelemetrySourceMode::ConnextLive | TelemetrySourceMode::Gdl90Live => {
                self.ownship.refresh_geomag_on(self.epoch, &self.planet);
            }
        }
        Ok(())
    }

    pub(super) fn active_eye_override_for(&self, own: &OwnshipState) -> Option<RunwayEyeAnchor> {
        if let Some(cam) = self.camera_view {
            Some(RunwayEyeAnchor {
                latitude_deg: cam.latitude_deg,
                longitude_deg: cam.longitude_deg,
                altitude_datum_m: cam.altitude_datum_m,
                onboard_dem_datum_m: self.onboard_dem_datum_m,
            })
        } else if let Some(dem_m) = self.onboard_dem_datum_m
            && let (Some(lat), Some(lon)) = (own.latitude_deg, own.longitude_deg)
        {
            Some(RunwayEyeAnchor {
                latitude_deg: lat,
                longitude_deg: lon,
                altitude_datum_m: own.camera_height_m().unwrap_or(dem_m + 2.5),
                onboard_dem_datum_m: Some(dem_m),
            })
        } else {
            None
        }
    }
}
