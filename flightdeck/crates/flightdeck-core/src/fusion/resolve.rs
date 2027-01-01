//! Per-frame `60–90 Hz` navigation dead-reckoning and multi-tier attitude source selection
//! (`Garmin AHRS`, `Garmin AHRS + Own Gyro`, `Garmin GNSS + Own IMU`, `Own GPS + Own IMU`).

use super::{AttitudeFusionMode, GRAVITY_MPS2, OwnshipSensorFusion};
use crate::session::TelemetrySourceMode;
use flightdeck_ownship::planet::PlanetaryReference;
use flightdeck_ownship::telemetry::{FPM_TO_MPS, KNOTS_TO_MPS, OwnshipState, TelemetryGroup};
use great_circle::LatLon;
use world_core::DecimalYear;

const EXTERNAL_FIX_FRESH_MS: f64 = 5_000.0;

fn fresh_external_state(primary: &OwnshipState, now_ms: u64) -> OwnshipState {
    // Horizontal sentences can continue after either height stream stops.
    let stale = |group| {
        primary
            .clock
            .age_ms(group, now_ms)
            .is_none_or(|age| age > EXTERNAL_FIX_FRESH_MS)
    };
    let mut state = primary.clone();
    if stale(TelemetryGroup::GeometricAltitude) {
        state.gnss_altitude_m = None;
    }
    if stale(TelemetryGroup::PressureAltitude) {
        state.pressure_altitude_ft = None;
    }
    state
}

impl OwnshipSensorFusion {
    pub(crate) fn imu_overrides_panel(&self, now: u64) -> bool {
        self.mode != AttitudeFusionMode::AutoPanelThenImu
            && self
                .last_imu_ms
                .is_some_and(|t| now.saturating_sub(t) <= 650)
    }

    pub(crate) fn panel_attitude_selected(&self) -> bool {
        matches!(self.last_att_source, "PANEL AHRS" | "PANEL FALLBACK")
    }

    fn imu_fresh(&self, now: u64) -> bool {
        self.imu_initialized
            && self.aligned()
            && self
                .last_imu_ms
                .is_some_and(|t| now.saturating_sub(t) <= 650)
    }

    /// Applies a forward-predicted remote `CockpitFeed` state directly without adding
    /// `LiveKinematicSmoother` phase lag on top of quaternion lead prediction.
    #[must_use]
    pub fn resolve_cockpit_feed_ownship(
        &mut self,
        predicted: &OwnshipState,
        nav_label: &'static str,
        att_label: &'static str,
        epoch: DecimalYear,
        planet: &PlanetaryReference,
    ) -> OwnshipState {
        self.last_nav_source = nav_label;
        self.last_att_source = att_label;
        let mut out = predicted.clone();
        out.refresh_geomag_on(epoch, planet);
        self.select_tape(&mut out);
        out
    }

    /// Produces the fused, `60–90 Hz`-interpolated [`OwnshipState`] for rendering at `now_ms`.
    #[must_use]
    pub fn resolve_ownship(
        &mut self,
        primary: &OwnshipState,
        source_mode: TelemetrySourceMode,
        epoch: DecimalYear,
        planet: &PlanetaryReference,
        now_ms: u64,
    ) -> OwnshipState {
        let imu_fresh = self.imu_fresh(now_ms);

        let mut own = match source_mode {
            TelemetrySourceMode::KmlReplay => {
                self.last_nav_source = "KML";
                self.last_att_source = "KML";
                primary.clone()
            }
            TelemetrySourceMode::ConnextLive | TelemetrySourceMode::Gdl90Live => {
                self.resolve_live_ownship(primary, source_mode, imu_fresh, epoch, planet, now_ms)
            }
        };
        self.select_tape(&mut own);
        own.refresh_panel_guidance();
        own
    }

    fn resolve_live_ownship(
        &mut self,
        primary: &OwnshipState,
        source_mode: TelemetrySourceMode,
        imu_fresh: bool,
        epoch: DecimalYear,
        planet: &PlanetaryReference,
        now_ms: u64,
    ) -> OwnshipState {
        let (mut out, using_external_gnss) =
            self.select_navigation_source(primary, source_mode, epoch, planet, now_ms);
        self.dead_reckon_position(&mut out, planet, now_ms);
        if using_external_gnss {
            self.smoother.smooth_position(&mut out, now_ms);
        }
        self.select_attitude_source(
            &mut out,
            source_mode,
            using_external_gnss,
            imu_fresh,
            epoch,
            planet,
            now_ms,
        );
        if self.last_att_source == "PANEL AHRS" || self.last_att_source == "GDL-90 AHRS" {
            self.smoother.smooth_attitude(&mut out, now_ms);
        }
        if using_external_gnss {
            self.smoother.smooth_velocity(&mut out, now_ms);
        }
        out
    }

    fn select_navigation_source(
        &mut self,
        primary: &OwnshipState,
        source_mode: TelemetrySourceMode,
        epoch: DecimalYear,
        planet: &PlanetaryReference,
        now_ms: u64,
    ) -> (OwnshipState, bool) {
        let primary_pos_fresh = primary.gnss_valid
            && primary
                .clock
                .age_ms(TelemetryGroup::Position, now_ms)
                .is_some_and(|a| a <= EXTERNAL_FIX_FRESH_MS);
        let dev_pos_fresh = self.device_gnss_snapshot(now_ms).is_some();

        if primary_pos_fresh {
            self.last_nav_source = if source_mode == TelemetrySourceMode::ConnextLive {
                "PANEL GNSS"
            } else {
                "GDL-90 WAAS"
            };
            let mut merged = fresh_external_state(primary, now_ms);
            self.supplement_missing_vertical_sensors(&mut merged, now_ms);
            (merged, true)
        } else if dev_pos_fresh {
            self.last_nav_source = "OWN GPS";
            let mut merged = self.device_gnss.clone();
            // Keep the raw last vector and its clock for panel diagnostics only.
            if merged.clock.timestamp_ms(TelemetryGroup::GroundVector) != self.last_device_gnss_ms {
                merged.ground_speed_kt = None;
                merged.ground_track_true_deg = None;
                merged.ground_vector_valid = false;
            }
            merged.vertical_speed_fpm = self.device_climb.rate(now_ms);
            merged.identity = primary.identity.clone();
            merged.route = primary.route.clone();
            merged.panel_variation_deg_east = primary.panel_variation_deg_east;
            let pressure = TelemetryGroup::PressureAltitude;
            let age = primary.clock.age_ms(pressure, now_ms);
            if age.is_some_and(|a| a <= EXTERNAL_FIX_FRESH_MS)
                && let Some(pa_ft) = primary.pressure_altitude_ft
            {
                let received = primary.clock.timestamp_ms(pressure);
                merged.pressure_altitude_ft = Some(pa_ft);
                merged.clock.set(pressure, received);
            }
            if merged.true_heading_deg.is_none() {
                merged.true_heading_deg = merged.ground_track_true_deg;
            }
            merge_attitude(&mut merged, primary, epoch, planet, now_ms);
            (merged, false)
        } else {
            let has_void_coords = primary.latitude_deg.is_some() && primary.longitude_deg.is_some();
            self.last_nav_source =
                if has_void_coords && source_mode == TelemetrySourceMode::ConnextLive {
                    "PANEL (NO FIX)"
                } else {
                    "NO GNSS"
                };
            let mut fallback = fresh_external_state(primary, now_ms);
            fallback.gnss_valid = false;
            fallback.refresh_geomag_on(epoch, planet);
            (fallback, false)
        }
    }

    /// Derive a missing climb rate from this receiver's GPS altitude clock.
    fn supplement_missing_vertical_sensors(&self, out: &mut OwnshipState, now_ms: u64) {
        if out.vertical_speed_fpm.is_none()
            && out.navigation_height_m().is_some()
            && let Some(vsi) = self.external_climb.rate(now_ms)
            && let Some(time) = out.clock.timestamp_ms(TelemetryGroup::GeometricAltitude)
        {
            out.vertical_speed_fpm = Some(vsi);
            out.clock.mark(TelemetryGroup::VerticalSpeed, time);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn select_attitude_source(
        &mut self,
        out: &mut OwnshipState,
        source_mode: TelemetrySourceMode,
        using_external_gnss: bool,
        imu_fresh: bool,
        epoch: DecimalYear,
        planet: &PlanetaryReference,
        now_ms: u64,
    ) {
        let panel_att_fresh = out.pitch_deg.is_some()
            && out.roll_deg.is_some()
            && out
                .clock
                .age_ms(TelemetryGroup::Attitude, now_ms)
                .is_some_and(|a| a <= 2_500.0);
        let panel_label = if source_mode == TelemetrySourceMode::ConnextLive {
            "PANEL AHRS"
        } else {
            "GDL-90 AHRS"
        };
        let imu_label = if using_external_gnss {
            "PANEL GNSS+IMU"
        } else {
            "OWN IMU"
        };

        if !panel_att_fresh && !imu_fresh {
            out.pitch_deg = None;
            out.roll_deg = None;
        }
        match self.mode {
            AttitudeFusionMode::AutoPanelThenImu => {
                if panel_att_fresh {
                    self.last_att_source = panel_label;
                } else if imu_fresh {
                    self.apply_imu_attitude(out, epoch, planet, now_ms);
                    self.last_att_source = imu_label;
                } else if self.apply_kinematic_gnss_attitude(out, now_ms) {
                    self.last_att_source = "GNSS KINEMATIC";
                } else {
                    self.last_att_source = "NO AHRS";
                }
            }
            AttitudeFusionMode::PanelPlusImuGyro => {
                if panel_att_fresh && imu_fresh {
                    self.apply_imu_attitude(out, epoch, planet, now_ms);
                    self.last_att_source = "PANEL AHRS+IMU";
                } else if panel_att_fresh {
                    self.last_att_source = panel_label;
                } else if imu_fresh {
                    self.apply_imu_attitude(out, epoch, planet, now_ms);
                    self.last_att_source = imu_label;
                } else {
                    self.last_att_source = "NO AHRS";
                }
            }
            AttitudeFusionMode::OwnImuPrimary => {
                if imu_fresh {
                    self.apply_imu_attitude(out, epoch, planet, now_ms);
                    self.last_att_source = imu_label;
                } else if panel_att_fresh {
                    self.last_att_source = "PANEL FALLBACK";
                } else {
                    self.last_att_source = "NO IMU";
                }
            }
        }
    }

    fn dead_reckon_position(
        &self,
        own: &mut OwnshipState,
        planet: &PlanetaryReference,
        now_ms: u64,
    ) {
        if !own.gnss_valid || !own.ground_vector_valid {
            return;
        }
        let Some(pos_age_ms) = own.clock.age_ms(TelemetryGroup::Position, now_ms) else {
            return;
        };
        let dt_s = pos_age_ms * 0.001;
        if !(0.001..=2.2).contains(&dt_s) {
            return;
        }
        let (Some(lat), Some(lon), Some(gs_kt), Some(trk_deg)) = (
            own.latitude_deg,
            own.longitude_deg,
            own.ground_speed_kt,
            own.ground_track_true_deg,
        ) else {
            return;
        };
        if gs_kt < 2.0 {
            return;
        }
        let ahead = planet.sphere().destination(
            LatLon::new(lat, lon),
            trk_deg,
            gs_kt * KNOTS_TO_MPS * dt_s,
        );
        own.latitude_deg = Some(ahead.lat_deg);
        own.longitude_deg = Some(ahead.lon_deg);

        let vsi_fpm = own.vertical_speed_fpm.unwrap_or(0.0);
        let vz_mps = vsi_fpm * FPM_TO_MPS;
        if let Some(alt_m) = own.gnss_altitude_m {
            own.gnss_altitude_m = Some(alt_m + vz_mps * dt_s);
        }
        if let Some(pa_ft) = own.pressure_altitude_ft {
            own.pressure_altitude_ft = Some(pa_ft + vsi_fpm * (dt_s / 60.0));
        }
    }

    fn apply_imu_attitude(
        &self,
        own: &mut OwnshipState,
        epoch: DecimalYear,
        planet: &PlanetaryReference,
        _now_ms: u64,
    ) {
        let (true_hdg, pitch_deg, roll_deg) = self.imu_quat_enu_from_body.to_aviation_euler();
        own.pitch_deg = Some(pitch_deg.clamp(-89.0, 89.0));
        own.roll_deg = Some(roll_deg.clamp(-180.0, 180.0));
        own.true_heading_deg = Some(true_hdg);
        own.refresh_geomag_on(epoch, planet);
        if planet.is_earth_wgs84() {
            let var_east = own.magnetic_variation_deg_east.unwrap_or(0.0);
            own.magnetic_heading_deg = Some((true_hdg - var_east).rem_euclid(360.0));
            own.true_heading_deg = Some(true_hdg);
        }
        own.clock.set(TelemetryGroup::Attitude, self.last_imu_ms);
    }

    /// Coordinated-flight kinematic fallback (`roll = atan(a_cent / g)`, `pitch = fpa`) when a
    /// GNSS-only panel (`GPS 175`) is connected on a device without active IMU samples.
    fn apply_kinematic_gnss_attitude(&self, own: &mut OwnshipState, now_ms: u64) -> bool {
        if !own.ground_vector_valid {
            return false;
        }
        let (Some(gs_kt), Some(trk_deg)) = (own.ground_speed_kt, own.ground_track_true_deg) else {
            return false;
        };
        if gs_kt < 18.0 {
            return false;
        }
        let spd_mps = gs_kt * KNOTS_TO_MPS;
        let trk_rad = trk_deg.to_radians();
        // Right horizontal unit vector `(cos trk, -sin trk, 0)` dot `a_kin_enu` = centripetal acceleration to right.
        let right_x = trk_rad.cos();
        let right_y = -trk_rad.sin();
        let a_right =
            self.kinematic_accel_enu_mps2.x * right_x + self.kinematic_accel_enu_mps2.y * right_y;
        let roll_deg = (a_right / GRAVITY_MPS2)
            .atan()
            .to_degrees()
            .clamp(-60.0, 60.0);

        let vz_mps = own.vertical_speed_fpm.unwrap_or(0.0) * FPM_TO_MPS;
        let pitch_deg = (vz_mps / spd_mps.max(8.0))
            .clamp(-0.6, 0.6)
            .asin()
            .to_degrees()
            + 2.0;

        own.roll_deg = Some(roll_deg);
        own.pitch_deg = Some(pitch_deg);
        own.true_heading_deg = Some(trk_deg);
        if let Some(var_east) = own.magnetic_variation_deg_east {
            own.magnetic_heading_deg = Some((trk_deg - var_east).rem_euclid(360.0));
        }
        own.clock.mark(TelemetryGroup::Attitude, now_ms);
        true
    }
}

// Device GPS changes the position source only. Keep the AHRS arrival clock.
fn merge_attitude(
    merged: &mut OwnshipState,
    primary: &OwnshipState,
    epoch: DecimalYear,
    planet: &PlanetaryReference,
    now: u64,
) {
    let Some(time) = primary
        .clock
        .timestamp_ms(TelemetryGroup::Attitude)
        .filter(|t| now.checked_sub(*t).is_some_and(|age| age <= 2500))
    else {
        return;
    };
    merged.pitch_deg = primary.pitch_deg;
    merged.roll_deg = primary.roll_deg;
    merged.magnetic_heading_deg = primary.magnetic_heading_deg;
    if primary.magnetic_variation_deg_east.is_some() {
        merged.magnetic_variation_deg_east = primary.magnetic_variation_deg_east;
    }
    merged.refresh_geomag_on(epoch, planet);
    if merged.true_heading_deg.is_none() {
        merged.true_heading_deg = primary.true_heading_deg.or(merged.ground_track_true_deg);
    }
    merged.clock.mark(TelemetryGroup::Attitude, time);
}
