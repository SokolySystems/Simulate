//! Dual-spacecraft Solar Array Drive Assembly (`SADA` / `SADM`) sun-tracking
//! controller with rate, acceleration, and burn-lock interlock limits.

use glam::{DQuat, DVec3};
use serde::Serialize;

/// Default client `SA3` drive-brake acceleration ceiling (`rad/s^2`).
pub const DEFAULT_CLIENT_SADA_MAX_ACCEL_RAD_S2: f64 = 0.0007;

/// Default client `SA3` sun-incidence limit (`deg`).
pub const DEFAULT_CLIENT_SUN_INCIDENCE_MAX_DEG: f64 = 25.0;

/// Unit surface normal of a servicer wing's active cells at `0 deg`.
pub const SERVICER_WING_REST_NORMAL: DVec3 = DVec3::Y;

/// Unit surface normal of a target `SA3`-convention array's active cells at `0 deg`.
pub const CLIENT_SA3_REST_NORMAL: DVec3 = DVec3::Z;

/// Hardware specification of dual-spacecraft solar array drives.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SadaActuatorSpec {
    /// Servicer single-axis rotary `SADM` slew rate ceiling (`deg/s`).
    pub servicer_sadm_max_rate_deg_s: f64,
    /// Servicer `SADM` angular acceleration ceiling (`deg/s^2`).
    pub servicer_sadm_max_accel_deg_s2: f64,
    /// Client `SADA` tracking rate ceiling (`deg/s`).
    pub client_sada_max_rate_deg_s: f64,
    /// Client `SADA` drive-brake acceleration ceiling (`rad/s^2`).
    pub client_sada_max_accel_rad_s2: f64,
    /// Whether client drive brakes lock during high-thrust burns.
    pub client_lock_during_chem_burn: bool,
    /// Sun sensor field of view (`deg`).
    pub sun_sensor_fov_deg: f64,
    /// Optical encoder resolution on each drive shaft (`bits`).
    pub encoder_resolution_bits: u8,
}

impl Default for SadaActuatorSpec {
    fn default() -> Self {
        Self {
            servicer_sadm_max_rate_deg_s: 1.5,
            servicer_sadm_max_accel_deg_s2: 2.0,
            client_sada_max_rate_deg_s: 0.25,
            client_sada_max_accel_rad_s2: DEFAULT_CLIENT_SADA_MAX_ACCEL_RAD_S2,
            client_lock_during_chem_burn: true,
            sun_sensor_fov_deg: 180.0,
            encoder_resolution_bits: 18,
        }
    }
}

/// Real-time dual-vehicle `SADA` pointing and incidence telemetry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SadaFrameTelemetry {
    /// Commanded servicer `SADM` gimbal angle (`deg`, about body `X`).
    pub servicer_wing_deg: f64,
    /// Commanded client `SADA` angle (`deg`, about body `X`).
    pub client_sada_deg: f64,
    /// Angle between servicer and client active solar-cell world normals (`deg`).
    pub inter_array_alignment_deg: f64,
    /// Solar incidence angle onto servicer array normal (`deg`).
    pub servicer_incidence_deg: f64,
    /// Solar incidence angle onto client array normal (`deg`).
    pub client_incidence_deg: f64,
    /// Cosine power factor of servicer wing (`0..1`).
    pub cos_eff_servicer: f64,
    /// Cosine power factor of client array (`0..1`).
    pub cos_eff_client: f64,
    /// True if client solar incidence stays within [`DEFAULT_CLIENT_SUN_INCIDENCE_MAX_DEG`].
    pub client_incidence_ok: bool,
}

/// Stateful rate- and acceleration-bounded dual-spacecraft `SADA` sun tracker.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SadaSunTrackerState {
    /// Hardware actuator specification.
    pub spec: SadaActuatorSpec,
    /// Current servicer wing gimbal angle (`deg`).
    pub servicer_deg: f64,
    /// Current servicer wing angular rate (`deg/s`).
    pub servicer_rate_deg_s: f64,
    /// Current client `SADA` gimbal angle (`deg`).
    pub client_sada_deg: f64,
    /// Current client `SADA` angular rate (`deg/s`).
    pub client_sada_rate_deg_s: f64,
}

impl SadaSunTrackerState {
    /// Initializes both `SADA` gimbals aligned to `sun_dir_scene`.
    #[must_use]
    pub fn snapped_to_sun(
        sun_dir_scene: DVec3,
        q_serv_to_scene: DQuat,
        q_client_to_scene: DQuat,
    ) -> Self {
        let (servicer_deg, client_sada_deg) =
            solve_sun_angles_for_scene(sun_dir_scene, q_serv_to_scene, q_client_to_scene);
        Self {
            spec: SadaActuatorSpec::default(),
            servicer_deg,
            servicer_rate_deg_s: 0.0,
            client_sada_deg,
            client_sada_rate_deg_s: 0.0,
        }
    }

    /// Advances both `SADA` drives over `dt_s` within rate and acceleration bounds.
    pub fn step_toward_sun(
        &mut self,
        sun_dir_scene: DVec3,
        q_serv_to_scene: DQuat,
        q_client_to_scene: DQuat,
        dt_s: f64,
        client_brake_locked: bool,
    ) -> SadaFrameTelemetry {
        let tgt_serv = solve_single_axis_sada_deg(
            SERVICER_WING_REST_NORMAL,
            q_serv_to_scene,
            sun_dir_scene,
            self.servicer_deg,
        );
        let tgt_client = if client_brake_locked {
            self.client_sada_deg
        } else {
            solve_single_axis_sada_deg(
                CLIENT_SA3_REST_NORMAL,
                q_client_to_scene,
                sun_dir_scene,
                self.client_sada_deg,
            )
        };

        let dt = dt_s.max(0.0);
        if dt > 0.0 {
            let (next_s, next_rs) = advance_axis_bounded(
                self.servicer_deg,
                self.servicer_rate_deg_s,
                tgt_serv,
                dt,
                self.spec.servicer_sadm_max_rate_deg_s,
                self.spec.servicer_sadm_max_accel_deg_s2,
            );
            self.servicer_deg = next_s;
            self.servicer_rate_deg_s = next_rs;

            if client_brake_locked {
                self.client_sada_rate_deg_s = 0.0;
            } else {
                let client_max_accel_deg_s2 = self.spec.client_sada_max_accel_rad_s2.to_degrees();
                let (next_h, next_rh) = advance_axis_bounded(
                    self.client_sada_deg,
                    self.client_sada_rate_deg_s,
                    tgt_client,
                    dt,
                    self.spec.client_sada_max_rate_deg_s,
                    client_max_accel_deg_s2,
                );
                self.client_sada_deg = next_h;
                self.client_sada_rate_deg_s = next_rh;
            }
        }

        self.telemetry(sun_dir_scene, q_serv_to_scene, q_client_to_scene)
    }

    /// Evaluates live world-space array alignment and solar incidence telemetry.
    #[must_use]
    pub fn telemetry(
        &self,
        sun_dir_scene: DVec3,
        q_serv_to_scene: DQuat,
        q_client_to_scene: DQuat,
    ) -> SadaFrameTelemetry {
        let s = sun_dir_scene.normalize_or(DVec3::Z);
        let n_srv = active_panel_world_normal(
            SERVICER_WING_REST_NORMAL,
            q_serv_to_scene,
            self.servicer_deg,
        );
        let n_client = active_panel_world_normal(
            CLIENT_SA3_REST_NORMAL,
            q_client_to_scene,
            self.client_sada_deg,
        );
        let inter_array_alignment_deg = n_srv.dot(n_client).clamp(-1.0, 1.0).acos().to_degrees();
        let cos_eff_servicer = n_srv.dot(s).clamp(0.0, 1.0);
        let cos_eff_client = n_client.dot(s).clamp(0.0, 1.0);
        let servicer_incidence_deg = n_srv.dot(s).clamp(-1.0, 1.0).acos().to_degrees();
        let client_incidence_deg = n_client.dot(s).clamp(-1.0, 1.0).acos().to_degrees();
        SadaFrameTelemetry {
            servicer_wing_deg: self.servicer_deg,
            client_sada_deg: self.client_sada_deg,
            inter_array_alignment_deg,
            servicer_incidence_deg,
            client_incidence_deg,
            cos_eff_servicer,
            cos_eff_client,
            client_incidence_ok: client_incidence_deg
                <= DEFAULT_CLIENT_SUN_INCIDENCE_MAX_DEG + 1.0e-6,
        }
    }
}

/// Solves exact single-axis `rotateX` sun-tracking angle (`deg`) maximizing
/// `dot(q_body_to_scene * R_x(theta) * rest_normal, sun_dir_scene)`.
#[must_use]
pub fn solve_single_axis_sada_deg(
    rest_normal: DVec3,
    q_body_to_scene: DQuat,
    sun_dir_scene: DVec3,
    fallback_deg: f64,
) -> f64 {
    let q = if q_body_to_scene.length_squared() > 1.0e-12 {
        q_body_to_scene.normalize()
    } else {
        DQuat::IDENTITY
    };
    let s_world = sun_dir_scene.normalize_or(DVec3::Z);
    let s_body = (q.conjugate() * s_world).normalize_or(rest_normal);
    let ny0 = rest_normal.y;
    let nz0 = rest_normal.z;
    let proj_yz = libm::hypot(s_body.y, s_body.z);
    if proj_yz < 1.0e-6 || libm::hypot(ny0, nz0) < 1.0e-6 {
        return wrap_deg_pm180(fallback_deg);
    }
    let y_coeff = ny0 * s_body.y + nz0 * s_body.z;
    let z_coeff = ny0 * s_body.z - nz0 * s_body.y;
    libm::atan2(z_coeff, y_coeff).to_degrees()
}

/// Computes `(servicer_wing_deg, client_sada_deg)` pointing both spacecraft arrays
/// identically toward `sun_dir_scene`.
#[must_use]
pub fn solve_sun_angles_for_scene(
    sun_dir_scene: DVec3,
    q_serv_to_scene: DQuat,
    q_client_to_scene: DQuat,
) -> (f64, f64) {
    let srv = solve_single_axis_sada_deg(
        SERVICER_WING_REST_NORMAL,
        q_serv_to_scene,
        sun_dir_scene,
        0.0,
    );
    let client = solve_single_axis_sada_deg(
        CLIENT_SA3_REST_NORMAL,
        q_client_to_scene,
        sun_dir_scene,
        0.0,
    );
    (srv, client)
}

/// Active solar-cell surface normal in scene world coordinates after `rotateX(angle_deg)`.
#[must_use]
pub fn active_panel_world_normal(
    rest_normal: DVec3,
    q_body_to_scene: DQuat,
    angle_deg: f64,
) -> DVec3 {
    let q = if q_body_to_scene.length_squared() > 1.0e-12 {
        q_body_to_scene.normalize()
    } else {
        DQuat::IDENTITY
    };
    let n_body = DQuat::from_rotation_x(angle_deg.to_radians()) * rest_normal;
    (q * n_body).normalize()
}

/// Wraps an angle into `[-180, 180)` degrees.
#[must_use]
pub fn wrap_deg_pm180(deg: f64) -> f64 {
    let mut a = (deg + 180.0).rem_euclid(360.0) - 180.0;
    if a <= -180.0 {
        a += 360.0;
    }
    a
}

fn advance_axis_bounded(
    cur_deg: f64,
    cur_rate_deg_s: f64,
    tgt_deg: f64,
    dt_s: f64,
    max_rate_deg_s: f64,
    max_accel_deg_s2: f64,
) -> (f64, f64) {
    let err = wrap_deg_pm180(tgt_deg - cur_deg);
    let stop_rate = (2.0 * max_accel_deg_s2 * err.abs()).sqrt();
    let desired_rate = err.signum() * max_rate_deg_s.min(stop_rate);
    let max_dv = max_accel_deg_s2 * dt_s;
    let delta_r = (desired_rate - cur_rate_deg_s).clamp(-max_dv, max_dv);
    let next_rate = (cur_rate_deg_s + delta_r).clamp(-max_rate_deg_s, max_rate_deg_s);
    let step = next_rate * dt_s;
    let next_deg = if step.abs() >= err.abs() && (err * next_rate) >= 0.0 {
        tgt_deg
    } else {
        wrap_deg_pm180(cur_deg + step)
    };
    (next_deg, next_rate)
}
