//! Outside-scene camera view alignment, dynamic `DesignFrame` HUD re-emission, KML/Connext
//! replay stepping, and surveyed airport runway GeoJSON queries for [`super::FlightDeckSession`].

use super::{FlightDeckFrameSnapshot, FlightDeckSession, TelemetrySourceMode};
use crate::airspace::AirspaceAlert;
use crate::connext::{ConnextEvent, apply_connext_event};
use crate::error::FlightDeckError;
use crate::instruments::{CameraViewPose, InstrumentScenes};
use crate::kml::{KmlFlightTrack, KmlReplayPlayer, KmlReplayStatus};
use crate::scenarios::{advance_connext_replay_stream, evaluate_scenario};
use crate::telemetry::OwnshipState;
use crate::terrain::TerrainMesh;
use crate::terrain::runways::{
    RunwayEyeAnchor, build_airport_runways_geojson, extract_route_airport_codes,
    lookup_airport_json,
};
use world::surveillance::DeliveryPath;

impl FlightDeckSession {
    /// Sets or clears the pilot's active EFB/GCS flight-plan route string (`"KEWR → SBJ → N51"`).
    pub fn set_flight_plan_route(&mut self, route_label: Option<&str>) {
        self.flight_plan_label = route_label
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
    }

    /// Resolves an airport identifier (`"KHSV"`, `"KMEM"`, `"N51"`, `"KEWR"`) on `self.planet`.
    #[must_use]
    pub fn lookup_airport(&self, code: &str) -> String {
        lookup_airport_json(&self.planet, code)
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
        let (traffic_list, _hud_targets) = self.traffic.snapshot(
            &fused_own,
            &extra_ids,
            self.fallback_earth_anchor,
            &self.planet,
            self.designated_track_id,
            now_ms,
        );
        let route_label = self.effective_route_label();
        let eye_override = self.active_eye_override_for(&fused_own);
        let (ground_elevation_msl_m, agl_ft, approach_sel) =
            self.terrain.resolve_pad_surface_and_approach(
                &fused_own,
                &self.planet,
                eye_override,
                route_label.as_deref(),
            );
        self.instruments.prepare_hud_state(
            &fused_own,
            &self.planet,
            self.camera_view,
            approach_sel.as_ref(),
            ground_elevation_msl_m,
            now_ms,
        );
        self.last_fused_ownship = Some(fused_own.clone());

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

    /// Clears any loaded KML/GPX track preview and returns to `Scenario(NjCorridorCruise)`.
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

    pub(super) fn advance_primary_source(
        &mut self,
        elapsed_ms: u64,
        now_ms: u64,
    ) -> Result<(), FlightDeckError> {
        match self.source_mode {
            TelemetrySourceMode::Scenario(scen) => evaluate_scenario(
                scen,
                elapsed_ms,
                now_ms,
                self.epoch,
                &self.planet,
                &mut self.ownship,
                &mut self.traffic,
            )?,
            TelemetrySourceMode::ConnextReplay => self.pump_connext_replay(elapsed_ms, now_ms),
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

    fn pump_connext_replay(&mut self, elapsed_ms: u64, now_ms: u64) {
        if !self.planet.is_earth_wgs84() {
            return;
        }
        while let Some(row) = self.replay_rows.get(self.replay_cursor) {
            if row.time_ms > elapsed_ms {
                break;
            }
            let row_bytes = row.bytes.clone();
            self.replay_cursor = self.replay_cursor.wrapping_add(1);
            let batch = self.connext.ingest(&row_bytes, now_ms);
            for ev in &batch.events {
                if let ConnextEvent::Traffic {
                    ownship: Some(id), ..
                } = ev
                {
                    self.panel_ownship = Some(id.clone());
                }
                if let ConnextEvent::Route(wps) = ev {
                    self.panel_route.waypoints.clone_from(wps);
                }
                if let ConnextEvent::ActiveLeg(wps) = ev {
                    self.panel_route.apply_active_leg_waypoints(wps);
                }
                let targets = apply_connext_event(&mut self.ownship, ev, now_ms);
                for t in &targets {
                    self.traffic
                        .ingest_connext_target(t, DeliveryPath::Replay, now_ms)
                        .ok();
                }
            }
        }
        advance_connext_replay_stream(
            elapsed_ms,
            now_ms,
            self.epoch,
            &self.planet,
            &mut self.connext,
            &mut self.ownship,
            &mut self.traffic,
        );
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
                altitude_datum_m: own.best_altitude_m().unwrap_or(dem_m + 2.5),
                onboard_dem_datum_m: Some(dem_m),
            })
        } else {
            None
        }
    }
}
