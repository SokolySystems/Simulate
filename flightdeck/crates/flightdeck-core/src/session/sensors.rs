//! Device IMU & internal GPS/baro ingestion, mount caging (`Zero Pitch & Roll`), and attitude
//! fusion mode configuration on [`super::FlightDeckSession`].

use super::FlightDeckSession;
use crate::fusion::{
    AttitudeFusionMode, DeviceGnssSample, DeviceImuSample, FusionTelemetrySummary,
};

impl FlightDeckSession {
    pub(super) fn sync_device_phase(&mut self) {
        self.fusion.flight_state(
            self.flight.phase(),
            self.ownship.ground_speed_kt,
            self.connext.pending_high_speed(),
        );
    }

    /// Open 3D (0), rotate the screen axes (+1 or -1), or change display geometry (2).
    pub fn device_view_changed(&mut self, turn: i8) {
        self.sync_device_phase();
        self.fusion.view_changed(turn);
    }

    /// Attach Core Location vertical accuracy only to the corresponding fix.
    pub fn device_vertical_accuracy(&mut self, time: u64, metres: f64) {
        self.fusion.accuracy(time, metres);
    }

    /// Store a cabin-only pressure sample without advancing any aircraft clock.
    pub fn ingest_device_pressure(&mut self, hpa: f64, time_ms: u64) {
        self.fusion.pressure(hpa, time_ms);
    }

    /// Sets the active [`AttitudeFusionMode`] (`AutoPanelThenImu`, `PanelPlusImuGyro`, `OwnImuPrimary`).
    pub fn set_attitude_fusion_mode(&mut self, mode: AttitudeFusionMode) {
        if self.fusion.summary(self.last_render_ms).mode != mode {
            self.motion.interrupt();
        }
        self.fusion.set_mode(mode);
    }

    /// Configures whether internal device GPS/baro (`CoreLocation` + `CMAltimeter`) may drive SVS
    /// navigation when external Garmin Connext or GDL-90 GNSS is disconnected.
    pub fn set_allow_device_gnss_fallback(&mut self, allow: bool) {
        self.fusion.set_allow_device_gnss_fallback(allow);
    }

    /// Ingests a `60–100 Hz` screen-aligned host device IMU sample (`CoreMotion` / `ARKit`).
    pub fn ingest_device_imu(&mut self, sample: DeviceImuSample, now_ms: u64) {
        self.sync_device_phase();
        self.fusion.ingest_device_imu(sample, &self.ownship, now_ms);
        if self.fusion.imu_overrides_panel(now_ms) {
            self.motion.interrupt();
        }
    }

    /// Ingests a fallback internal device GPS/baro sample (`CoreLocation` + `CMAltimeter`).
    pub fn ingest_device_gnss(&mut self, sample: DeviceGnssSample, now_ms: u64) {
        self.fusion
            .ingest_device_gnss(sample, self.epoch, &self.planet, now_ms);
        if self.source_mode != super::TelemetrySourceMode::KmlReplay {
            self.refresh_panel_state(now_ms);
            self.observe_panel_flight(now_ms);
            self.sync_device_phase();
        }
    }

    /// Cages (`Zero Pitch & Roll`) the `SO(3)` device mount matrix to the current gravity vector.
    pub fn cage_attitude_zero(&mut self) -> bool {
        self.fusion.cage_mount_zero()
    }

    /// Resets the device mount matrix to default panel/yoke geometry.
    pub fn reset_attitude_cage(&mut self) {
        self.fusion.reset_mount_cage();
    }

    /// Returns the latest [`FusionTelemetrySummary`] at `now_ms`.
    #[must_use]
    pub fn fusion_summary(&self, now_ms: u64) -> FusionTelemetrySummary {
        self.fusion.summary(now_ms)
    }
}

impl FlightDeckSession {
    pub(super) fn pad_readings(&self, own: &mut crate::OwnshipState, now: u64, presentation: u64) {
        use crate::TelemetryGroup;
        use flightdeck_ownship::telemetry::Freshness::{Fresh, Lost};
        let summary = self.fusion.summary(now);
        let device = summary.nav_source == "OWN GPS";
        let age = self.fusion.device_age(now);
        let replay = self.source_mode == super::TelemetrySourceMode::KmlReplay;
        if let Some(q) = self.fusion.predicted(presentation) {
            let (heading, pitch, roll) = q.to_aviation_euler();
            own.true_heading_deg = Some(heading);
            own.pitch_deg = Some(pitch.clamp(-89., 89.));
            own.roll_deg = Some(roll);
            if let Some(var) = own.magnetic_variation_deg_east {
                own.magnetic_heading_deg = Some((heading - var).rem_euclid(360.));
            }
        }
        let speed = own.ground_speed_kt.is_some()
            && (replay
                || own
                    .clock
                    .age_ms(TelemetryGroup::GroundVector, now)
                    .is_some_and(|a| a <= flightdeck_ownship::altimetry::FRESH_MS as f64));
        let height = own
            .altimetry
            .as_ref()
            .map_or_else(|| own.navigation_height_m().is_some(), |a| a.feet.is_some());
        let r = &mut own.readings;
        r.device = device;
        r.no_ias = matches!(summary.nav_source, "OWN GPS" | "NO GNSS")
            && self.fusion.no_air_data()
            && self.ownship.indicated_airspeed_kt.is_none();
        r.position = if device {
            age
        } else if own.gnss_valid {
            Fresh
        } else {
            Lost
        };
        r.speed = if device && own.ground_speed_kt.is_some() {
            age
        } else if speed {
            Fresh
        } else {
            Lost
        };
        if r.height == Lost && height {
            r.height = Fresh;
        }
        r.mount_dropped = self.fusion.mount_dropped();
        r.offer_level = summary.imu_active
            && (!summary.mount_caged || self.fusion.in_flight())
            && matches!(
                summary.attitude_source,
                "OWN IMU" | "PANEL GNSS+IMU" | "NO AHRS" | "NO IMU" | "GNSS KINEMATIC"
            );
        r.ground_auto = self.fusion.on_ground_auto()
            && matches!(summary.attitude_source, "OWN IMU" | "PANEL GNSS+IMU");
    }
}
