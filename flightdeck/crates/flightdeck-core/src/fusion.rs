//! Multi-rate sensor fusion combining **Garmin Connext / GDL-90 GNSS & AHRS** with **Device Own IMU
//! & Internal GNSS/Baro** for smooth `60–90 Hz` Synthetic Vision (`Vision Pro` see-through & `iPad` PFD).
//!
//! Solves three real-world cockpit dynamics problems:
//! 1. **Intra-Fix `60 Hz` GNSS Dead-Reckoning**: Eliminates `1 Hz` NMEA `$GPGGA` terrain stepping.
//! 2. **GNSS-Only Panel + Own IMU Strapdown AHRS** (`GPS 175` / `GNC 355`): Fuses `60–100 Hz` 3-axis
//!    device gyro & specific force with Garmin GNSS centripetal acceleration ($\mathbf{a}_{\text{kin}} = d\mathbf{v}/dt$)
//!    so sustained coordinated turns hold true bank angle without false wings-level accelerometer drift.
//! 3. **Gimbal-Lock-Free Mount Caging**: Orthonormal `SO(3)` mount calibration (`Zero Pitch & Roll`)
//!    supporting any mount tilt from `0°` flat kneeboard to `90°` vertical instrument panel.

pub mod cabin_pressure;
mod device;
/// Pure `SO(3)` quaternion, vector, and mount-caging math.
mod erection;
pub mod math;
mod resolve;
mod vertical;
use vertical::GpsClimb;
mod smoothing;

use self::math::{MountMatrix, Quat64, Vec3};
use self::smoothing::LiveKinematicSmoother;
use flightdeck_ownship::planet::PlanetaryReference;
use flightdeck_ownship::telemetry::{FPM_TO_MPS, KNOTS_TO_MPS, OwnshipState, TelemetryGroup};
use world_core::DecimalYear;

const GRAVITY_MPS2: f64 = 9.806_65;

/// Pilot-selectable attitude fusion policy for Synthetic Vision (`PFD` & `XR`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AttitudeFusionMode {
    /// Uses Garmin / GDL-90 AHRS when fresh (`<= 1.8 s`), automatically engaging GNSS-aided Own IMU
    /// when connected to a GNSS-only panel (`GPS 175`) or standalone backup PFD.
    #[default]
    AutoPanelThenImu,
    /// Rigid panel/glare-shield mount: blends `60–100 Hz` Own Gyro angular-rate lead with Garmin AHRS.
    PanelPlusImuGyro,
    /// Forces GNSS-aided Own IMU attitude (useful for partial-panel backup PFD training or AHRS failure).
    OwnImuPrimary,
}

impl AttitudeFusionMode {
    /// Decodes compact FFI mode selector (`0..=2`).
    #[must_use]
    pub const fn from_code(code: u8) -> Self {
        match code {
            1 => Self::PanelPlusImuGyro,
            2 => Self::OwnImuPrimary,
            _ => Self::AutoPanelThenImu,
        }
    }

    /// Compact FFI mode selector (`0..=2`).
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::AutoPanelThenImu => 0,
            Self::PanelPlusImuGyro => 1,
            Self::OwnImuPrimary => 2,
        }
    }

    /// Human-readable status token.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AutoPanelThenImu => "auto",
            Self::PanelPlusImuGyro => "panel_plus_gyro",
            Self::OwnImuPrimary => "own_imu_primary",
        }
    }
}

/// One `60–100 Hz` inertial sample from the host iPad or Vision Pro in screen-aligned coordinates
/// (`+X` screen right, `+Y` screen top, `+Z` out of screen toward pilot).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviceImuSample {
    /// Angular rate in `rad/s` around screen `(X, Y, Z)`.
    pub gyro_screen_rps: Vec3,
    /// Specific force `(a_user - gravity)` in `g` along screen `(X, Y, Z)` (`(0, 0, +1)` flat face-up).
    pub specific_force_screen_g: Vec3,
    /// Optional magnetic heading (`deg`, `[0, 360)`) from `CoreLocation` / magnetometer.
    pub magnetic_heading_deg: Option<f64>,
}

/// One fallback internal GPS + barometer sample (`CoreLocation` + `CMAltimeter`) used when external
/// Garmin Connext or GDL-90 GNSS is disconnected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeviceGnssSample {
    /// Latitude (`deg`).
    pub latitude_deg: f64,
    /// Longitude (`deg`).
    pub longitude_deg: f64,
    /// Geometric altitude above MSL (`m`), or NaN for a horizontal-only fix.
    pub gnss_altitude_m: f64,
    /// Optional barometric pressure altitude (`ft`, `CMAltimeter`).
    pub pressure_altitude_ft: Option<f64>,
    /// Optional ground speed (`kt`).
    pub ground_speed_kt: Option<f64>,
    /// Optional true ground track (`deg`, `[0, 360)`).
    pub ground_track_true_deg: Option<f64>,
    /// Legacy cabin rate input in fpm, ignored for air data.
    pub vertical_speed_fpm: Option<f64>,
}

/// Live summary of which navigation and attitude sources are actively driving SVS / PFD.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FusionTelemetrySummary {
    /// Active horizontal/vertical navigation source label (`"PANEL GNSS"`, `"GDL-90 WAAS"`, `"OWN GPS"`, `"SIM"`).
    pub nav_source: &'static str,
    /// Active attitude source label (`"PANEL AHRS"`, `"PANEL AHRS+IMU"`, `"PANEL GNSS+IMU"`, `"OWN IMU"`, `"SIM"`).
    pub attitude_source: &'static str,
    /// Active [`AttitudeFusionMode`].
    pub mode: AttitudeFusionMode,
    /// Whether the pilot has explicitly caged (`Zero Pitch & Roll`) the device mount matrix.
    pub mount_caged: bool,
    /// Whether device IMU samples are actively arriving (`<= 500 ms`).
    pub imu_active: bool,
    /// Whether fallback device internal GPS/baro is enabled when external avionics GNSS is absent.
    pub allow_device_gnss_fallback: bool,
}

/// Stateful multi-rate GNSS + AHRS + Own IMU strapdown fusion & `60 Hz` dead-reckoning engine.
#[derive(Clone, Debug)]
pub struct OwnshipSensorFusion {
    mode: AttitudeFusionMode,
    allow_device_gnss_fallback: bool,
    mount: MountMatrix,
    mount_caged: bool,
    device: device::Device,
    last_raw_specific_force_screen: Option<Vec3>,
    imu_quat_enu_from_body: Quat64,
    imu_initialized: bool,
    last_imu_ms: Option<u64>,
    last_body_gyro_rps: Option<Vec3>,
    last_device_mag_hdg_deg: Option<f64>,
    cabin_ms: Option<u64>,
    device_gnss: OwnshipState,
    last_device_gnss_ms: Option<u64>,
    prev_vel_enu_mps: Option<(Vec3, u64)>,
    kinematic_accel_enu_mps2: Vec3,
    external_climb: GpsClimb,
    device_climb: GpsClimb,
    standard_pressure: bool,
    smoother: LiveKinematicSmoother,
    last_nav_source: &'static str,
    last_att_source: &'static str,
}

impl Default for OwnshipSensorFusion {
    fn default() -> Self {
        Self::new()
    }
}

impl OwnshipSensorFusion {
    /// Creates a new [`OwnshipSensorFusion`] engine with default panel-tilt mount geometry.
    #[must_use]
    pub fn new() -> Self {
        Self {
            mode: AttitudeFusionMode::default(),
            allow_device_gnss_fallback: true,
            mount: MountMatrix::default(),
            mount_caged: false,
            device: device::Device::default(),
            last_raw_specific_force_screen: None,
            imu_quat_enu_from_body: Quat64::default(),
            imu_initialized: false,
            last_imu_ms: None,
            last_body_gyro_rps: None,
            last_device_mag_hdg_deg: None,
            cabin_ms: None,
            device_gnss: OwnshipState::default(),
            last_device_gnss_ms: None,
            prev_vel_enu_mps: None,
            kinematic_accel_enu_mps2: Vec3::default(),
            external_climb: GpsClimb::default(),
            device_climb: GpsClimb::default(),
            standard_pressure: false,
            smoother: LiveKinematicSmoother::default(),
            last_nav_source: "SIM",
            last_att_source: "SIM",
        }
    }

    /// Sets [`AttitudeFusionMode`].
    pub fn set_mode(&mut self, mode: AttitudeFusionMode) {
        self.mode = mode;
    }

    /// Enables or disables internal device GPS/baro fallback when Garmin / GDL-90 GNSS is offline.
    pub fn set_allow_device_gnss_fallback(&mut self, allow: bool) {
        self.allow_device_gnss_fallback = allow;
    }

    /// Cages (`Zero Pitch & Roll`) the `SO(3)` mount matrix from the latest measured specific-force vector.
    /// Returns `true` if a valid gravity vector was available to lock the mount.
    pub fn cage_mount_zero(&mut self) -> bool {
        let Some(raw_f) = self.last_raw_specific_force_screen else {
            return false;
        };
        let Some(m) = MountMatrix::from_wings_level_specific_force(raw_f) else {
            return false;
        };
        self.mount = m;
        self.mount_caged = true;
        self.device.automatic = false;
        self.device.dropped = false;
        self.imu_initialized = true;
        self.last_body_gyro_rps = None;
        let (hdg, _, _) = self.imu_quat_enu_from_body.to_aviation_euler();
        self.imu_quat_enu_from_body = Quat64::from_aviation_euler(hdg, 0.0, 0.0);
        true
    }

    /// Resets the mount matrix to default panel/yoke geometry (`mount_caged = false`).
    pub fn reset_mount_cage(&mut self) {
        self.mount = MountMatrix::default();
        self.mount_caged = false;
        self.device.automatic = false;
        self.device.level = None;
        self.imu_initialized = false;
        self.last_body_gyro_rps = None;
    }

    /// Clears transient kinematic history when switching celestial bodies or replay modes.
    pub fn reset_kinematics(&mut self) {
        self.prev_vel_enu_mps = None;
        self.kinematic_accel_enu_mps2 = Vec3::default();
        self.external_climb = GpsClimb::default();
        self.device_climb = GpsClimb::default();
        self.standard_pressure = false;
        self.smoother.reset();
    }

    /// Current [`FusionTelemetrySummary`] at `now_ms`.
    #[must_use]
    pub fn summary(&self, now_ms: u64) -> FusionTelemetrySummary {
        let imu_active = self
            .last_imu_ms
            .is_some_and(|t| now_ms.saturating_sub(t) <= 600);
        FusionTelemetrySummary {
            nav_source: self.last_nav_source,
            attitude_source: self.last_att_source,
            mode: self.mode,
            mount_caged: self.mount_caged,
            imu_active,
            allow_device_gnss_fallback: self.allow_device_gnss_fallback,
        }
    }

    /// Returns `true` when the pilot has explicitly caged (`Zero Pitch & Roll`) the mount matrix.
    #[must_use]
    pub const fn mount_caged(&self) -> bool {
        self.mount_caged
    }

    /// Returns the mount-caged device body quaternion ONLY when `mount_caged == true` and fresh.
    #[must_use]
    pub fn caged_imu_body_quat(&self, now_ms: u64) -> Option<Quat64> {
        let fresh = self
            .last_imu_ms
            .is_some_and(|t| now_ms.saturating_sub(t) <= 600);
        if self.mount_caged && self.imu_initialized && fresh {
            Some(self.imu_quat_enu_from_body)
        } else {
            None
        }
    }

    /// Latest body-frame gyro rate (`rad/s`) transformed through the active [`MountMatrix`].
    #[must_use]
    pub const fn last_body_gyro_rps(&self) -> Option<Vec3> {
        self.last_body_gyro_rps
    }

    /// Returns an eligible device fix, including an inertially confirmed stationary hold.
    #[must_use]
    pub fn device_gnss_snapshot(&self, now_ms: u64) -> Option<&OwnshipState> {
        if self.device_age(now_ms) != flightdeck_ownship::telemetry::Freshness::Lost {
            Some(&self.device_gnss)
        } else {
            None
        }
    }

    /// Records a new external GNSS/baro/AHRS fix (`Garmin Connext` or `GDL-90`) to update kinematic
    /// centripetal acceleration $\mathbf{a}_{\text{kin}}$, derived vertical speed, and `120 Hz` smoother.
    pub fn observe_external_kinematics(
        &mut self,
        own: &OwnshipState,
        planet: &PlanetaryReference,
        now_ms: u64,
    ) {
        self.device.saw_ias |= own.indicated_airspeed_kt.is_some();
        self.device.saw_external_height |=
            own.gnss_altitude_m.is_some() || own.pressure_altitude_ft.is_some();
        self.external_climb.observe(own);
        let derived_vsi = self.external_climb.rate(now_ms);
        self.observe_motion(own, derived_vsi, now_ms);
        self.smoother
            .observe_external(own, planet, derived_vsi, now_ms);
    }

    fn observe_motion(&mut self, own: &OwnshipState, derived_vsi: Option<f64>, now_ms: u64) {
        if own.ground_vector_valid
            && let (Some(gs_kt), Some(trk_deg)) = (own.ground_speed_kt, own.ground_track_true_deg)
        {
            let spd = gs_kt * KNOTS_TO_MPS;
            let trk = trk_deg.to_radians();
            let vz = own.vertical_speed_fpm.or(derived_vsi).unwrap_or(0.0) * FPM_TO_MPS;
            let vel = Vec3::new(spd * trk.sin(), spd * trk.cos(), vz);
            if let Some((prev_v, prev_ms)) = self.prev_vel_enu_mps {
                let dt_s = (now_ms.saturating_sub(prev_ms) as f64) * 0.001;
                if (0.12..=3.5).contains(&dt_s) {
                    let raw_acc = Vec3::new(
                        ((vel.x - prev_v.x) / dt_s).clamp(-22.0, 22.0),
                        ((vel.y - prev_v.y) / dt_s).clamp(-22.0, 22.0),
                        ((vel.z - prev_v.z) / dt_s).clamp(-15.0, 15.0),
                    );
                    self.kinematic_accel_enu_mps2 = self
                        .kinematic_accel_enu_mps2
                        .scale(0.55)
                        .add(raw_acc.scale(0.45));
                }
            }
            if self
                .prev_vel_enu_mps
                .is_none_or(|(_, t)| now_ms.saturating_sub(t) >= 150)
            {
                self.prev_vel_enu_mps = Some((vel, now_ms));
            }
        }
    }

    /// Ingests a `60–100 Hz` host device IMU sample, running the GNSS-centripetal-aided Mahony
    /// strapdown filter and optional Garmin AHRS high-rate gyro blend.
    pub fn ingest_device_imu(
        &mut self,
        sample: DeviceImuSample,
        ref_ownship: &OwnshipState,
        now_ms: u64,
    ) {
        if self.last_imu_ms.is_some_and(|t| now_ms <= t) {
            return;
        }
        self.last_raw_specific_force_screen = Some(sample.specific_force_screen_g);
        let force = self.observe_stillness(sample, now_ms);
        if let Some(mh) = sample.magnetic_heading_deg.filter(|v| v.is_finite()) {
            self.last_device_mag_hdg_deg = Some(mh.rem_euclid(360.0));
        }

        let dt_s = self.last_imu_ms.map_or(1.0 / 60.0, |prev| {
            ((now_ms.saturating_sub(prev) as f64) * 0.001).clamp(0.001, 0.12)
        });
        self.last_imu_ms = Some(now_ms);

        let gyro_body = self.mount.apply(sample.gyro_screen_rps);
        let f_body_g = self.mount.apply(force);
        self.last_body_gyro_rps = Some(gyro_body);
        let use_dev_ref = !ref_ownship.gnss_valid && self.device_gnss.gnss_valid;
        let dev_copy;
        let effective_ref = if use_dev_ref {
            dev_copy = self.device_gnss.clone();
            &dev_copy
        } else {
            ref_ownship
        };
        self.step_strapdown_filter(gyro_body, f_body_g, effective_ref, dt_s, now_ms);
    }

    /// Ingests a fallback internal GPS/baro sample (`CoreLocation` + `CMAltimeter`).
    pub fn ingest_device_gnss(
        &mut self,
        sample: DeviceGnssSample,
        epoch: DecimalYear,
        planet: &PlanetaryReference,
        now_ms: u64,
    ) {
        if self.last_device_gnss_ms.is_some_and(|t| now_ms <= t)
            || !sample.latitude_deg.is_finite()
            || !sample.longitude_deg.is_finite()
        {
            return;
        }
        self.new_fix();
        self.device_gnss.ground_track_true_deg = None;
        self.device_gnss.ground_vector_valid = false;
        self.device_gnss.latitude_deg = Some(sample.latitude_deg.clamp(-90.0, 90.0));
        self.device_gnss.longitude_deg = Some(sample.longitude_deg.clamp(-180.0, 180.0));
        self.device_gnss
            .set_geometric_altitude(Some(sample.gnss_altitude_m), now_ms);
        self.device_gnss.gnss_valid = true;
        self.device_gnss
            .clock
            .mark(TelemetryGroup::Position, now_ms);

        if self.cabin_ms.is_none() {
            self.device_gnss.cabin_pressure_altitude_ft =
                sample.pressure_altitude_ft.filter(|v| v.is_finite());
        }
        if let Some(gs) = sample.ground_speed_kt.filter(|v| v.is_finite() && *v >= 0.) {
            self.device_gnss.ground_speed_kt = Some(gs);
            self.device_gnss
                .clock
                .mark(TelemetryGroup::GroundVector, now_ms);
        }
        if let Some(trk) = sample.ground_track_true_deg.filter(|v| v.is_finite()) {
            self.device_gnss.ground_track_true_deg = Some(trk.rem_euclid(360.0));
            self.device_gnss.ground_vector_valid = self
                .device_gnss
                .clock
                .timestamp_ms(TelemetryGroup::GroundVector)
                == Some(now_ms);
        }
        self.device_climb.observe(&self.device_gnss);
        self.device_gnss.vertical_speed_fpm = self.device_climb.rate(now_ms);
        if self.device_gnss.vertical_speed_fpm.is_some() {
            self.device_gnss
                .clock
                .mark(TelemetryGroup::VerticalSpeed, now_ms);
        }
        self.device_gnss.refresh_geomag_on(epoch, planet);
        if let Some(mh) = self.last_device_mag_hdg_deg {
            let var = self.device_gnss.magnetic_variation_deg_east.unwrap_or(0.0);
            self.device_gnss.magnetic_heading_deg = Some(mh);
            self.device_gnss.true_heading_deg = Some((mh + var).rem_euclid(360.0));
        }

        self.observe_motion(&self.device_gnss.clone(), None, now_ms);
        self.last_device_gnss_ms = Some(now_ms);
    }

    fn step_strapdown_filter(
        &mut self,
        gyro_body: Vec3,
        f_body_g: Vec3,
        ref_own: &OwnshipState,
        dt_s: f64,
        now_ms: u64,
    ) {
        let hdg_seed = self.resolve_heading_seed(ref_own);
        if !self.imu_initialized {
            let f_norm = f_body_g.normalized().unwrap_or(Vec3::new(0.0, 0.0, 1.0));
            let init_pitch = f_norm.y.clamp(-1.0, 1.0).asin().to_degrees();
            let init_roll = (-f_norm.x).atan2(f_norm.z).to_degrees();
            self.imu_quat_enu_from_body =
                Quat64::from_aviation_euler(hdg_seed, init_pitch, init_roll);
            self.imu_initialized = true;
            return;
        }

        let corr_body = self.compute_erection_rate(f_body_g, ref_own, now_ms);
        let total_rate = gyro_body.add(corr_body);
        self.imu_quat_enu_from_body = self
            .imu_quat_enu_from_body
            .integrate_body_rate(total_rate, dt_s);

        if self.mode == AttitudeFusionMode::PanelPlusImuGyro
            && ref_own
                .clock
                .age_ms(TelemetryGroup::Attitude, now_ms)
                .is_some_and(|a| a <= 1_500.0)
            && let (Some(p_deg), Some(r_deg)) = (ref_own.pitch_deg, ref_own.roll_deg)
        {
            let h_deg = ref_own.true_heading_deg.unwrap_or(hdg_seed);
            let q_panel = Quat64::from_aviation_euler(h_deg, p_deg, r_deg);
            let alpha = (dt_s / (0.18 + dt_s)).clamp(0.02, 0.45);
            self.imu_quat_enu_from_body = self.imu_quat_enu_from_body.nlerp(q_panel, alpha);
        }
    }
}

impl OwnshipSensorFusion {
    pub(crate) fn cabin(&self) -> (Option<f64>, Option<u64>) {
        (self.device_gnss.cabin_pressure_altitude_ft, self.cabin_ms)
    }

    pub(crate) fn pressure(&mut self, hpa: f64, time: u64) {
        if hpa > 100. && hpa < 1200. && self.cabin_ms.is_none_or(|t| time > t) {
            self.cabin_ms = Some(time);
            self.device_gnss.cabin_pressure_altitude_ft =
                Some(flightdeck_ownship::altimetry::pressure_altitude_ft(hpa));
        }
    }
}
