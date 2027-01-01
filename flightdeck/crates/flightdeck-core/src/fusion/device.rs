//! Screen basis, stationary evidence and short display-only rate lead.
use super::{DeviceImuSample, MountMatrix, OwnshipSensorFusion, Quat64, Vec3};
use flightdeck_ownship::{altimetry::FRESH_MS, flight_phase::FlightPhase, telemetry::Freshness};

const MAX_GAP_MS: u64 = 100;

#[derive(Clone, Debug, Default)]
pub(super) struct Device {
    quiet: Option<(u64, Vec3)>,
    pub(super) level: Option<LevelWindow>,
    fast_taxi: bool,
    pub(super) automatic: bool,
    pub(super) dropped: bool,
    airborne: bool,
    fast: bool,
    hold_revoked: bool,
    pub(super) accuracy_m: Option<f64>,
    pub(super) saw_ias: bool,
    pub(super) saw_external_height: bool,
}

// Constant space. A hand can oscillate around a fixed orientation. A sustained
// signed angular rate, even below the instantaneous limit, is a deliberate tilt.
#[derive(Clone, Debug)]
pub(super) struct LevelWindow {
    start: u64,
    count: u32,
    gravity: Vec3,
    rate: Vec3,
    first: Vec3,
    last: Vec3,
    travel_g: f64,
    fast_taxi: bool,
}

impl LevelWindow {
    fn add(&mut self, f: Vec3, gyro: Vec3) {
        self.travel_g += f.add(self.last.scale(-1.)).length();
        self.last = f;
        self.count = self.count.wrapping_add(1);
        let weight = 1. / f64::from(self.count);
        self.gravity = self
            .gravity
            .add(f.add(self.gravity.scale(-1.)).scale(weight));
        self.rate = self.rate.add(gyro.add(self.rate.scale(-1.)).scale(weight));
    }

    fn steady(&self) -> bool {
        // Reject even a gentle raise when gravity moves mostly one way.
        // Tremor reverses direction and covers much more than its net change.
        let displacement = self.last.add(self.first.scale(-1.)).length();
        let one_way = displacement > 0.004 && displacement > 0.8 * self.travel_g;
        self.rate.length() < 0.025 && !one_way
    }
}

impl Device {
    fn level_sample(&mut self, f: Vec3, gyro: Vec3, now: u64) -> Option<Vec3> {
        // Confirmed taxi can level on a steady mount, but must not use the
        // more permissive handheld limits to accept airframe vibration.
        let (rate_limit, deviation) = if self.fast_taxi {
            (0.035, 0.025)
        } else {
            (0.15, 0.06)
        };
        if !(1. - deviation..=1. + deviation).contains(&f.length())
            || !(0.0..rate_limit).contains(&gyro.length())
        {
            self.level = None;
            return None;
        }
        if self.level.as_ref().is_none_or(|w| {
            w.fast_taxi != self.fast_taxi || f.add(w.gravity.scale(-1.)).length() > deviation
        }) {
            self.level = Some(LevelWindow {
                start: now,
                count: 0,
                gravity: Vec3::default(),
                rate: Vec3::default(),
                first: f,
                last: f,
                travel_g: 0.,
                fast_taxi: self.fast_taxi,
            });
        }
        let window = self.level.as_mut()?;
        window.add(f, gyro);
        if now.saturating_sub(window.start) < 500 {
            return None;
        }
        let complete = self.level.take()?;
        complete.steady().then_some(complete.gravity)
    }
}

impl OwnshipSensorFusion {
    pub(crate) fn flight_state(
        &mut self,
        phase: FlightPhase,
        external: Option<f64>,
        pending: bool,
    ) {
        let dev = &mut self.device;
        dev.airborne = phase == FlightPhase::Airborne;
        let speed = self.device_gnss.ground_speed_kt;
        let fast = [external, speed].into_iter().flatten().any(|v| v > 8.);
        dev.fast = pending || (phase == FlightPhase::Unknown && fast);
        dev.fast_taxi = phase == FlightPhase::OnGround && fast;
        // A moving receiver revokes this fix even if it later disconnects.
        // That evidence is independent of whether the mount is steady.
        dev.hold_revoked |= dev.airborne || pending || external.is_some_and(|v| v >= 2.);
    }

    pub(super) fn new_fix(&mut self) {
        self.device.hold_revoked = false;
        self.device.accuracy_m = None;
    }

    pub(crate) fn in_flight(&self) -> bool {
        self.device.airborne || self.device.fast
    }

    pub(crate) fn view_changed(&mut self, turn: i8) {
        let flying = self.in_flight();
        self.device.level = None;
        if turn != 0 {
            self.device.quiet = None;
            self.last_raw_specific_force_screen = None;
            self.last_body_gyro_rps = None;
        }
        if matches!(turn, -1 | 1) && (self.mount_caged || flying) {
            // Both basis rows and samples transform by R. Their dot products are invariant.
            let rotate = |v: Vec3| Vec3::new(-v.y * f64::from(turn), v.x * f64::from(turn), v.z);
            self.mount = MountMatrix {
                row_x: rotate(self.mount.row_x),
                row_y: rotate(self.mount.row_y),
                row_z: rotate(self.mount.row_z),
            };
        } else if !flying && (!self.mount_caged || turn != 0) {
            self.device.dropped |= self.mount_caged;
            self.reset_mount_cage();
        }
    }

    pub(crate) fn accuracy(&mut self, time: u64, metres: f64) {
        if self.last_device_gnss_ms == Some(time) {
            self.device.accuracy_m = (metres.is_finite() && metres > 0.).then_some(metres);
        }
    }

    fn stationary_fix(&self, time: u64) -> bool {
        !self.in_flight()
            && !self.device.hold_revoked
            && self
                .device_gnss
                .clock
                .timestamp_ms(super::TelemetryGroup::GroundVector)
                == Some(time)
            && self.device_gnss.ground_speed_kt.is_some_and(|v| v < 2.)
    }

    // An old phone-only height is unavailable. Do not soften a lost panel
    // height, an invalid observation, or a fix with no matching slow speed.
    pub(crate) fn expired_phone_height(&self, now: u64) -> bool {
        self.allow_device_gnss_fallback
            && !self.device.saw_external_height
            && self.device_gnss.gnss_altitude_m.is_some()
            && self.last_device_gnss_ms.is_some_and(|time| {
                now.saturating_sub(time) > FRESH_MS && self.stationary_fix(time)
            })
    }

    pub(crate) fn device_age(&self, now: u64) -> Freshness {
        let Some(time) = self
            .last_device_gnss_ms
            .filter(|_| self.allow_device_gnss_fallback)
        else {
            return Freshness::Lost;
        };
        match now.checked_sub(time) {
            Some(age) if age <= FRESH_MS => Freshness::Fresh,
            Some(age)
                if age <= 30_000
                    && self.stationary_fix(time)
                    && self.device.quiet.is_some_and(|(start, _)| start <= time)
                    && self
                        .last_imu_ms
                        .is_some_and(|t| now.saturating_sub(t) <= MAX_GAP_MS) =>
            {
                Freshness::Held
            }
            _ => Freshness::Lost,
        }
    }

    pub(super) fn observe_stillness(&mut self, sample: DeviceImuSample, now: u64) -> Vec3 {
        let f = sample.specific_force_screen_g;
        let continuous = self
            .last_imu_ms
            .is_some_and(|t| now.saturating_sub(t) <= MAX_GAP_MS);
        let quiet =
            (0.975..=1.025).contains(&f.length()) && sample.gyro_screen_rps.length() < 0.035;
        let stable = self
            .device
            .quiet
            .is_some_and(|(_, base)| f.add(base.scale(-1.)).length() < 0.025);
        if !continuous || !stable || !quiet {
            self.device.quiet = quiet.then_some((now, f));
        }
        if !continuous || self.in_flight() || self.aligned() {
            self.device.level = None;
        }
        if !self.in_flight()
            && !self.aligned()
            && let Some(mean) = self.device.level_sample(f, sample.gyro_screen_rps, now)
            && let Some(mount) = MountMatrix::from_wings_level_specific_force(mean)
        {
            self.mount = mount;
            self.device.automatic = true;
            self.imu_initialized = false;
            // Initialize the filter from the same mean as the mount. Using
            // the final acceleration sample here would reintroduce its bias.
            return mean;
        }
        f
    }

    pub(super) fn aligned(&self) -> bool {
        self.mount_caged || self.device.automatic
    }

    pub(crate) fn predicted(&self, presentation: u64) -> Option<Quat64> {
        if !matches!(self.last_att_source, "OWN IMU" | "PANEL GNSS+IMU") {
            return None;
        }
        let dt = presentation.saturating_sub(self.last_imu_ms?).min(40) as f64 * 0.001;
        Some(
            self.imu_quat_enu_from_body
                .integrate_body_rate(self.last_body_gyro_rps?, dt),
        )
    }

    pub(crate) fn height_approximate(&self) -> bool {
        self.device.accuracy_m.is_some_and(|m| m > 30.)
    }

    pub(crate) fn mount_dropped(&self) -> bool {
        self.device.dropped
    }
    pub(crate) fn no_air_data(&self) -> bool {
        !self.device.saw_ias && (self.last_device_gnss_ms.is_some() || self.last_imu_ms.is_some())
    }
    pub(crate) fn on_ground_auto(&self) -> bool {
        self.device.automatic && !self.in_flight()
    }
}
