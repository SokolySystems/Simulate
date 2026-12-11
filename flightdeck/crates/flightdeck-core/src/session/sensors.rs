//! Device IMU & internal GPS/baro ingestion, mount caging (`Zero Pitch & Roll`), and attitude
//! fusion mode configuration on [`super::FlightDeckSession`].

use super::FlightDeckSession;
use crate::fusion::{
    AttitudeFusionMode, DeviceGnssSample, DeviceImuSample, FusionTelemetrySummary,
};

impl FlightDeckSession {
    /// Sets the active [`AttitudeFusionMode`] (`AutoPanelThenImu`, `PanelPlusImuGyro`, `OwnImuPrimary`).
    pub fn set_attitude_fusion_mode(&mut self, mode: AttitudeFusionMode) {
        self.fusion.set_mode(mode);
    }

    /// Configures whether internal device GPS/baro (`CoreLocation` + `CMAltimeter`) may drive SVS
    /// navigation when external Garmin Connext or GDL-90 GNSS is disconnected.
    pub fn set_allow_device_gnss_fallback(&mut self, allow: bool) {
        self.fusion.set_allow_device_gnss_fallback(allow);
    }

    /// Ingests a `60–100 Hz` screen-aligned host device IMU sample (`CoreMotion` / `ARKit`).
    pub fn ingest_device_imu(&mut self, sample: DeviceImuSample, now_ms: u64) {
        self.fusion.ingest_device_imu(sample, &self.ownship, now_ms);
    }

    /// Ingests a fallback internal device GPS/baro sample (`CoreLocation` + `CMAltimeter`).
    pub fn ingest_device_gnss(&mut self, sample: DeviceGnssSample, now_ms: u64) {
        self.fusion
            .ingest_device_gnss(sample, self.epoch, &self.planet, now_ms);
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
