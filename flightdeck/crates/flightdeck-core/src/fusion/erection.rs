//! Strapdown IMU heading seed resolution and specific-force / heading erection corrections.

use super::math::Vec3;
use super::{GRAVITY_MPS2, OwnshipSensorFusion};
use flightdeck_link::telemetry::{OwnshipState, TelemetryGroup};

impl OwnshipSensorFusion {
    pub(super) fn resolve_heading_seed(&self, ref_own: &OwnshipState) -> f64 {
        ref_own
            .true_heading_deg
            .or_else(|| {
                (ref_own.ground_speed_kt.unwrap_or(0.0) >= 8.0)
                    .then_some(ref_own.ground_track_true_deg)
                    .flatten()
            })
            .or_else(|| {
                self.last_device_mag_hdg_deg.map(|mh| {
                    (mh + ref_own.magnetic_variation_deg_east.unwrap_or(0.0)).rem_euclid(360.0)
                })
            })
            .unwrap_or(0.0)
    }

    pub(super) fn compute_erection_rate(
        &self,
        f_body_g: Vec3,
        ref_own: &OwnshipState,
        now_ms: u64,
    ) -> Vec3 {
        let nav_fresh = ref_own
            .clock
            .age_ms(TelemetryGroup::GroundVector, now_ms)
            .is_some_and(|a| a <= 2_500.0);
        let a_kin = if nav_fresh {
            self.kinematic_accel_enu_mps2
        } else {
            self.kinematic_accel_enu_mps2.scale(0.25)
        };
        let expected_f_enu = Vec3::new(a_kin.x, a_kin.y, a_kin.z + GRAVITY_MPS2);
        let mut corr = Vec3::default();
        if (0.35..=2.8).contains(&f_body_g.length())
            && let (Some(f_meas), Some(f_pred)) = (
                f_body_g.normalized(),
                self.imu_quat_enu_from_body
                    .rotate_enu_to_body(expected_f_enu)
                    .normalized(),
            )
        {
            corr = corr.add(f_meas.cross(f_pred).scale(0.85));
        }

        let ref_hdg_opt = ref_own
            .true_heading_deg
            .filter(|_| {
                ref_own
                    .clock
                    .age_ms(TelemetryGroup::Attitude, now_ms)
                    .is_some_and(|a| a <= 2_000.0)
            })
            .or_else(|| {
                (ref_own.ground_vector_valid && ref_own.ground_speed_kt.unwrap_or(0.0) >= 12.0)
                    .then_some(ref_own.ground_track_true_deg)
                    .flatten()
            })
            .or_else(|| {
                self.last_device_mag_hdg_deg.map(|mh| {
                    (mh + ref_own.magnetic_variation_deg_east.unwrap_or(0.0)).rem_euclid(360.0)
                })
            });
        if let Some(ref_hdg_deg) = ref_hdg_opt {
            let psi = ref_hdg_deg.to_radians();
            let h_body = self.imu_quat_enu_from_body.rotate_enu_to_body(Vec3::new(
                psi.sin(),
                psi.cos(),
                0.0,
            ));
            if let Some(h_pred) = Vec3::new(h_body.x, h_body.y, 0.0).normalized() {
                let yaw_err = Vec3::new(0.0, 1.0, 0.0).cross(h_pred);
                corr = corr.add(Vec3::new(0.0, 0.0, yaw_err.z * 1.15));
            }
        }
        corr
    }
}
