//! Synthetic navaid, GNSS spoof, thermal IMU, and visual relative motion sensor feeds.

#![cfg(test)]

use nalgebra::Vector3;
use navigate_contract::{
    FrameId, GeodeticPosition, NedVelocity, ObservationStamp, SensorClass, SourceComposition,
    SourceEpoch, WrappingSequence,
};
use navigate_fusion::{
    CorrelatedError, ImuPhysicalCalibration, Observation, ObservationValue, ThermalResponse,
};
use navigate_geodesy::{BodyEllipsoid, geodetic_to_body_fixed};
use navigate_onboard::{AcceptanceRecord, Navigator, ReferenceNavigator, SensorData, SensorInput};
use sim_geo::egm96_undulation_m;
use sim_navigate::trial::{RecordedTrial, TerrainFrame};
use sim_navigate::{MASTER_CLOCK_DOMAIN, MasterClockBridge};

use super::corridor::{BARO_ID, DME_A_ID, DME_B_ID, IMU_ID, START_LAT_DEG, START_LON_DEG, VO_ID};

pub const SPOOF_START_S: f64 = 5.0;
pub const SPOOF_ACCEL_MPS2: f64 = 0.13;
pub const SPOOF_RAMP_S: f64 = 140.0;

pub fn baro_alt_m(pressure_pa: f64, lat_rad: f64, lon_rad: f64) -> f64 {
    let h_msl = 44_330.77 * (1.0 - (pressure_pa / 101_325.0).powf(0.190_263));
    h_msl + egm96_undulation_m(lat_rad, lon_rad)
}

pub fn thermal_cal() -> ImuPhysicalCalibration {
    let mut cal = ImuPhysicalCalibration::identity();
    cal.thermal = Some(ThermalResponse {
        reference_temp_k: 298.15,
        gyro_linear_rad_s_per_k: [1.5e-5, -1.2e-5, 1.0e-5],
        gyro_quadratic_rad_s_per_k2: [0.0; 3],
        accel_linear_mps2_per_k: [1.5e-3, -1.0e-3, 1.2e-3],
        accel_quadratic_mps2_per_k2: [0.0; 3],
    });
    cal
}

pub fn overcast_frame(frame: &TerrainFrame) -> Vec<u8> {
    let n = (frame.size.0 as usize) * (frame.size.1 as usize);
    let mut out = vec![224_u8; n];
    for (i, px) in out.iter_mut().enumerate() {
        *px = 222_u8.wrapping_add(((i.wrapping_mul(37)) % 5) as u8);
    }
    out
}

pub fn ingest_dme_pair(
    nav: &mut ReferenceNavigator,
    truth_state: &sim_core::VehicleState,
    now: navigate_contract::MonotonicNanos,
    seq: &mut u32,
    sink: &mut Vec<AcceptanceRecord>,
) {
    let d1 = GeodeticPosition::new(
        (START_LAT_DEG + 0.12).to_radians(),
        (START_LON_DEG - 0.12).to_radians(),
        120.0,
    );
    let d2 = GeodeticPosition::new(
        (START_LAT_DEG - 0.12).to_radians(),
        (START_LON_DEG + 0.22).to_radians(),
        140.0,
    );
    let g1 = geodetic_to_body_fixed(&d1, BodyEllipsoid::WGS84);
    let g2 = geodetic_to_body_fixed(&d2, BodyEllipsoid::WGS84);
    let tp = truth_state.position_ecef;
    for (sid, st, g) in [(DME_A_ID, d1, g1), (DME_B_ID, d2, g2)] {
        let rng = Vector3::new(tp.x - g.x_m, tp.y - g.y_m, tp.z - g.z_m).norm();
        let obs = Observation::in_frame(
            ObservationStamp::new(
                sid,
                SourceEpoch::new(0),
                WrappingSequence::new(*seq),
                now,
                MASTER_CLOCK_DOMAIN,
            ),
            ObservationValue::Range {
                station: st,
                range_m: rng,
                variance_m2: 225.0,
            },
            SourceComposition::of(SensorClass::RadioNavigation),
            FrameId::EARTH_ITRF93,
        )
        .with_correlated_error(CorrelatedError::scalar(300.0, 15.0));
        *seq = seq.wrapping_add(1);
        nav.ingest(
            &SensorInput {
                sensor: sid,
                acquired_at: now,
                delivered_at: now,
                data: SensorData::Observation(obs),
            },
            sink,
        )
        .unwrap();
    }
}

pub fn spoof_gnss_data(reading: &sim_devices::GnssReading, t_s: f64) -> SensorData {
    let p = reading.position;
    let v = reading.velocity_ned_m_s;
    let elapsed = (t_s - SPOOF_START_S).max(0.0);
    let (dnorth, v_spoof) = if elapsed <= SPOOF_RAMP_S {
        (
            0.5 * SPOOF_ACCEL_MPS2 * elapsed * elapsed,
            SPOOF_ACCEL_MPS2 * elapsed,
        )
    } else {
        let vmax = SPOOF_ACCEL_MPS2 * SPOOF_RAMP_S;
        let base = 0.5 * SPOOF_ACCEL_MPS2 * SPOOF_RAMP_S * SPOOF_RAMP_S;
        (base + vmax * (elapsed - SPOOF_RAMP_S), vmax)
    };
    let dlat = dnorth / (6_378_137.0 + p.height_m);
    SensorData::GnssFix {
        position: GeodeticPosition::new(p.lat_rad + dlat, p.lon_rad, p.height_m),
        velocity: Some(NedVelocity::new(v.x + v_spoof, v.y, v.z)),
        position_cov: None,
        velocity_cov: None,
    }
}

pub fn ingest_imu_step(
    nav: &mut ReferenceNavigator,
    inc: &sim_devices::InertialIncrement,
    now: navigate_contract::MonotonicNanos,
    inject_thermal: bool,
    calibrated: bool,
    sink: &mut Vec<AcceptanceRecord>,
) {
    let dt = inc.dt_s;
    let mut dth: [f64; 3] = inc.delta_theta_rad.into();
    let mut dv: [f64; 3] = inc.delta_velocity_m_s.into();
    let dtemp = 25.0;
    let data = if calibrated && inject_thermal {
        let tr = thermal_cal().thermal.unwrap();
        for i in 0..3 {
            dth[i] += tr.gyro_linear_rad_s_per_k[i] * dtemp * dt;
            dv[i] += tr.accel_linear_mps2_per_k[i] * dtemp * dt;
        }
        SensorData::ImuThermalIncrement {
            dt_s: dt,
            delta_theta_rad: dth,
            delta_velocity_m_s: dv,
            temperature_k: 298.15 + dtemp,
        }
    } else {
        SensorData::ImuIncrement {
            dt_s: dt,
            delta_theta_rad: dth,
            delta_velocity_m_s: dv,
        }
    };
    nav.ingest(
        &SensorInput {
            sensor: IMU_ID,
            acquired_at: now,
            delivered_at: now,
            data,
        },
        sink,
    )
    .unwrap();
}

pub fn ingest_vo_coast_step(
    nav: &mut ReferenceNavigator,
    clock: &MasterClockBridge,
    rec: &RecordedTrial,
    step: usize,
    sink: &mut Vec<AcceptanceRecord>,
) {
    if step < 120 || !step.is_multiple_of(120) {
        return;
    }
    let prev = &rec.flight.truth[step - 120].get().1;
    let curr = &rec.flight.truth[step].get().1;
    let now = clock
        .to_monotonic(*rec.log.instants.get(step).unwrap())
        .unwrap();
    let prev_at = clock
        .to_monotonic(*rec.log.instants.get(step - 120).unwrap())
        .unwrap();
    let dp_body = curr.attitude.inverse() * (curr.position_ecef - prev.position_ecef);
    let dq = prev.attitude.inverse() * curr.attitude;
    let mut covariance = [[0.0; 6]; 6];
    for i in 0..3 {
        covariance[i][i] = 0.09;
        covariance[i + 3][i + 3] = 1e-5;
    }
    let data = SensorData::VisualRelativeMotion {
        previous_at: prev_at,
        delta_position_body_m: dp_body.into(),
        delta_rotation_body_rad: dq.to_scaled_axis().into(),
        covariance,
    };
    nav.ingest(
        &SensorInput {
            sensor: VO_ID,
            acquired_at: now,
            delivered_at: now,
            data,
        },
        sink,
    )
    .unwrap();
}

pub fn ingest_baro_step(
    nav: &mut ReferenceNavigator,
    now: navigate_contract::MonotonicNanos,
    truth_state: &sim_core::VehicleState,
    pressure_pa: f64,
    sink: &mut Vec<AcceptanceRecord>,
) {
    let gd = sim_geo::ecef_to_geodetic(truth_state.position_ecef);
    let data = SensorData::BaroAltitude {
        altitude_m: baro_alt_m(pressure_pa, gd.lat_rad, gd.lon_rad),
    };
    nav.ingest(
        &SensorInput {
            sensor: BARO_ID,
            acquired_at: now,
            delivered_at: now,
            data,
        },
        sink,
    )
    .unwrap();
}
