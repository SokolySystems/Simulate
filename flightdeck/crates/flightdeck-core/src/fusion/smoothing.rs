//! Intra-packet kinematic and attitude smoother for `60-120 Hz` live SVS & moving-map rendering.

use flightdeck_ownship::planet::PlanetaryReference;
use flightdeck_ownship::telemetry::{FPM_TO_MPS, KNOTS_TO_MPS, OwnshipState, TelemetryGroup};
use great_circle::LatLon;

const ATT_TAU_S: f64 = 0.025;
const POS_TAU_S: f64 = 0.040;
const MAX_ATT_EXTRAP_S: f64 = 0.045;
const MIN_ATT_RATE_DT_S: f64 = 0.014;
const MAX_ATT_RATE_DPS: f64 = 120.0;
const MAX_SNAP_ANGLE_DEG: f64 = 45.0;
const MAX_SNAP_POS_M: f64 = 250.0;
const MAX_SNAP_ALT_M: f64 = 100.0;
const VEL_LEAD_MAX_AGE_S: f64 = 0.35;
const VEL_LEAD_MIN_GS_KT: f64 = 25.0;
const VEL_RESIDUAL_TAU_S: f64 = 0.030;
const VEL_FPA_DECAY_TAU_S: f64 = 0.120;
const VEL_FPA_LEAD_GAIN: f64 = 0.85;
const VEL_PITCH_CLAMP_DEG: f64 = 25.0;

#[derive(Clone, Copy, Debug)]
struct VelocityRefSample {
    true_hdg_deg: f64,
    pitch_deg: f64,
    roll_deg: f64,
    gs_kt: f64,
    trk_deg: f64,
    vsi_fpm: f64,
    timestamp_ms: u64,
}

#[derive(Clone, Copy, Debug)]
struct AttitudeSample {
    mag_hdg_deg: f64,
    pitch_deg: f64,
    roll_deg: f64,
    timestamp_ms: u64,
}

#[derive(Clone, Copy, Debug)]
struct PositionSample {
    lat_deg: f64,
    lon_deg: f64,
    gnss_alt_m: Option<f64>,
    pa_ft: Option<f64>,
    gs_kt: f64,
    trk_deg: f64,
    vsi_fpm: f64,
    timestamp_ms: u64,
}

/// Estimates angular rates and blends packet arrival steps smoothly at display refresh rate.
#[derive(Clone, Debug, Default)]
pub struct LiveKinematicSmoother {
    last_att: Option<AttitudeSample>,
    att_rate_dps: (f64, f64, f64),
    att_residual_deg: (f64, f64, f64),
    last_pos: Option<PositionSample>,
    pos_residual: (f64, f64, f64, f64),
    last_vel: Option<VelocityRefSample>,
    vel_track_residual_deg: f64,
    vel_fpa_residual_deg: f64,
}

impl LiveKinematicSmoother {
    /// Clears all cached packet history and residuals.
    pub fn reset(&mut self) {
        self.last_att = None;
        self.att_rate_dps = (0.0, 0.0, 0.0);
        self.att_residual_deg = (0.0, 0.0, 0.0);
        self.last_pos = None;
        self.pos_residual = (0.0, 0.0, 0.0, 0.0);
        self.last_vel = None;
        self.vel_track_residual_deg = 0.0;
        self.vel_fpa_residual_deg = 0.0;
    }

    /// Records newly arrived external GNSS position and/or AHRS attitude samples.
    pub fn observe_external(
        &mut self,
        own: &OwnshipState,
        planet: &PlanetaryReference,
        derived_vsi_fpm: Option<f64>,
        now_ms: u64,
    ) {
        self.observe_attitude(own, now_ms);
        self.observe_position(own, planet, derived_vsi_fpm, now_ms);
        self.observe_velocity(own, derived_vsi_fpm);
    }

    fn observe_attitude(&mut self, own: &OwnshipState, now_ms: u64) {
        let Some(att_ms) = own.clock.timestamp_ms(TelemetryGroup::Attitude) else {
            return;
        };
        let (Some(mag_hdg), Some(pitch), Some(roll)) =
            (own.magnetic_heading_deg, own.pitch_deg, own.roll_deg)
        else {
            return;
        };
        let sample = AttitudeSample {
            mag_hdg_deg: mag_hdg,
            pitch_deg: pitch,
            roll_deg: roll,
            timestamp_ms: att_ms,
        };
        if let Some(prev) = self.last_att {
            if prev.timestamp_ms == att_ms {
                self.last_att = Some(sample);
                return;
            }
            let dt_s = (att_ms.saturating_sub(prev.timestamp_ms) as f64) * 0.001;
            if (0.001..=0.50).contains(&dt_s) {
                let (pred_h, pred_p, pred_r) = self.predict_attitude_at(&prev, att_ms);
                let dh = shortest_deg_delta(mag_hdg, prev.mag_hdg_deg);
                let dp = pitch - prev.pitch_deg;
                let dr = shortest_deg_delta(roll, prev.roll_deg);
                if dh.abs() < MAX_SNAP_ANGLE_DEG
                    && dp.abs() < MAX_SNAP_ANGLE_DEG
                    && dr.abs() < MAX_SNAP_ANGLE_DEG
                {
                    // Guard against Wi-Fi burst clumping (`dt < 10 ms`) inflating derivative rates.
                    if dt_s >= 0.010 {
                        let eff_dt = dt_s.max(MIN_ATT_RATE_DT_S);
                        let inst = (
                            (dh / eff_dt).clamp(-MAX_ATT_RATE_DPS, MAX_ATT_RATE_DPS),
                            (dp / eff_dt).clamp(-MAX_ATT_RATE_DPS, MAX_ATT_RATE_DPS),
                            (dr / eff_dt).clamp(-MAX_ATT_RATE_DPS, MAX_ATT_RATE_DPS),
                        );
                        self.att_rate_dps = (
                            self.att_rate_dps.0 * 0.55 + inst.0 * 0.45,
                            self.att_rate_dps.1 * 0.55 + inst.1 * 0.45,
                            self.att_rate_dps.2 * 0.55 + inst.2 * 0.45,
                        );
                    }
                    self.att_residual_deg = (
                        shortest_deg_delta(pred_h, mag_hdg),
                        pred_p - pitch,
                        shortest_deg_delta(pred_r, roll),
                    );
                } else {
                    self.att_rate_dps = (0.0, 0.0, 0.0);
                    self.att_residual_deg = (0.0, 0.0, 0.0);
                }
            } else if dt_s > 0.50 {
                self.att_rate_dps = (0.0, 0.0, 0.0);
                self.att_residual_deg = (0.0, 0.0, 0.0);
            }
        }
        let _ = now_ms;
        self.last_att = Some(sample);
    }

    fn observe_position(
        &mut self,
        own: &OwnshipState,
        planet: &PlanetaryReference,
        derived_vsi_fpm: Option<f64>,
        now_ms: u64,
    ) {
        if !own.gnss_valid {
            return;
        }
        let Some(pos_ms) = own.clock.timestamp_ms(TelemetryGroup::Position) else {
            return;
        };
        let (Some(lat), Some(lon)) = (own.latitude_deg, own.longitude_deg) else {
            return;
        };
        let gs_kt = if own.ground_vector_valid {
            own.ground_speed_kt.unwrap_or(0.0)
        } else {
            0.0
        };
        let trk_deg = own
            .ground_track_true_deg
            .or(own.true_heading_deg)
            .unwrap_or(0.0);
        let vsi_fpm = own.vertical_speed_fpm.or(derived_vsi_fpm).unwrap_or(0.0);
        let next = PositionSample {
            lat_deg: lat,
            lon_deg: lon,
            gnss_alt_m: own.gnss_altitude_m,
            pa_ft: own.pressure_altitude_ft,
            gs_kt,
            trk_deg,
            vsi_fpm,
            timestamp_ms: pos_ms,
        };
        if let Some(prev) = self.last_pos {
            if prev.timestamp_ms == pos_ms {
                self.last_pos = Some(next);
                return;
            }
            let dt_s = (pos_ms.saturating_sub(prev.timestamp_ms) as f64) * 0.001;
            if (0.001..=1.2).contains(&dt_s) {
                let pred = extrapolate_position(&prev, planet, dt_s);
                let decay = (-dt_s / POS_TAU_S).exp();
                let pred_lat = pred.0 + self.pos_residual.0 * decay;
                let pred_lon = pred.1 + self.pos_residual.1 * decay;
                let dlat = pred_lat - lat;
                let dlon = shortest_deg_delta(pred_lon, lon);
                let jump_m = planet
                    .sphere()
                    .distance_m(LatLon::new(pred_lat, pred_lon), LatLon::new(lat, lon));
                let d_gnss = match (pred.2, own.gnss_altitude_m) {
                    (Some(p), Some(n)) => p + self.pos_residual.2 * decay - n,
                    _ => 0.0,
                };
                let d_pa = match (pred.3, own.pressure_altitude_ft) {
                    (Some(p), Some(n)) => p + self.pos_residual.3 * decay - n,
                    _ => 0.0,
                };
                if jump_m <= MAX_SNAP_POS_M && d_gnss.abs() <= MAX_SNAP_ALT_M {
                    self.pos_residual = (dlat, dlon, d_gnss, d_pa);
                } else {
                    self.pos_residual = (0.0, 0.0, 0.0, 0.0);
                }
            } else if dt_s > 1.2 {
                self.pos_residual = (0.0, 0.0, 0.0, 0.0);
            }
        }
        let _ = now_ms;
        self.last_pos = Some(next);
    }

    fn predict_attitude_at(&self, sample: &AttitudeSample, at_ms: u64) -> (f64, f64, f64) {
        let raw_age_s = (at_ms.saturating_sub(sample.timestamp_ms) as f64) * 0.001;
        let dt_ext = raw_age_s.clamp(0.0, MAX_ATT_EXTRAP_S);
        let decay = (-raw_age_s / ATT_TAU_S).exp();
        let hdg =
            (sample.mag_hdg_deg + self.att_rate_dps.0 * dt_ext + self.att_residual_deg.0 * decay)
                .rem_euclid(360.0);
        let pitch =
            (sample.pitch_deg + self.att_rate_dps.1 * dt_ext + self.att_residual_deg.1 * decay)
                .clamp(-89.0, 89.0);
        let roll = wrap_signed_180(
            sample.roll_deg + self.att_rate_dps.2 * dt_ext + self.att_residual_deg.2 * decay,
        );
        (hdg, pitch, roll)
    }

    /// Applies intra-packet angular-rate extrapolation and smooth step blending onto panel AHRS.
    pub fn smooth_attitude(&self, own: &mut OwnshipState, now_ms: u64) {
        let Some(sample) = self.last_att else {
            return;
        };
        if now_ms.saturating_sub(sample.timestamp_ms) > 1_000 {
            return;
        }
        let (hdg, pitch, roll) = self.predict_attitude_at(&sample, now_ms);
        own.magnetic_heading_deg = Some(hdg);
        own.pitch_deg = Some(pitch);
        own.roll_deg = Some(roll);
        if let Some(var_east) = own.magnetic_variation_deg_east {
            own.true_heading_deg = Some((hdg + var_east).rem_euclid(360.0));
        } else {
            own.true_heading_deg = Some(hdg);
        }
    }

    /// Smooths discrete GNSS fix arrival steps onto the `60-120 Hz` dead-reckoned trajectory.
    pub fn smooth_position(&self, own: &mut OwnshipState, now_ms: u64) {
        if !own.gnss_valid {
            return;
        }
        let Some(pos_ms) = own.clock.timestamp_ms(TelemetryGroup::Position) else {
            return;
        };
        let age_s = (now_ms.saturating_sub(pos_ms) as f64) * 0.001;
        if !(0.0..=1.0).contains(&age_s) {
            return;
        }
        let decay = (-age_s / POS_TAU_S).exp();
        if let Some(lat) = own.latitude_deg {
            own.latitude_deg = Some((lat + self.pos_residual.0 * decay).clamp(-89.999, 89.999));
        }
        if let Some(lon) = own.longitude_deg {
            let raw = lon + self.pos_residual.1 * decay;
            own.longitude_deg = Some((raw + 180.0).rem_euclid(360.0) - 180.0);
        }
        if let Some(alt_m) = own.gnss_altitude_m {
            own.gnss_altitude_m = Some(alt_m + self.pos_residual.2 * decay);
        }
        if let Some(pa_ft) = own.pressure_altitude_ft {
            own.pressure_altitude_ft = Some(pa_ft + self.pos_residual.3 * decay);
        }
    }

    fn observe_velocity(&mut self, own: &OwnshipState, derived_vsi_fpm: Option<f64>) {
        if !own.ground_vector_valid {
            return;
        }
        let gv_ms = own.clock.timestamp_ms(TelemetryGroup::GroundVector);
        let vs_ms = own.clock.timestamp_ms(TelemetryGroup::VerticalSpeed);
        let Some(vel_ms) = gv_ms.into_iter().chain(vs_ms).max() else {
            return;
        };
        let (Some(gs_kt), Some(trk_deg)) = (own.ground_speed_kt, own.ground_track_true_deg) else {
            return;
        };
        let vsi_fpm = own.vertical_speed_fpm.or(derived_vsi_fpm).unwrap_or(0.0);
        let true_hdg_deg = own
            .true_heading_deg
            .or_else(|| self.last_att.map(|a| a.mag_hdg_deg))
            .unwrap_or(trk_deg);
        let pitch_deg = own
            .pitch_deg
            .or_else(|| self.last_att.map(|a| a.pitch_deg))
            .unwrap_or(0.0);
        let roll_deg = own
            .roll_deg
            .or_else(|| self.last_att.map(|a| a.roll_deg))
            .unwrap_or(0.0);
        let sample = VelocityRefSample {
            true_hdg_deg,
            pitch_deg,
            roll_deg,
            gs_kt,
            trk_deg,
            vsi_fpm,
            timestamp_ms: vel_ms,
        };
        if let Some(prev) = self.last_vel {
            if prev.timestamp_ms == vel_ms {
                return;
            }
            let dt_s = (vel_ms.saturating_sub(prev.timestamp_ms) as f64) * 0.001;
            if (0.001..=VEL_LEAD_MAX_AGE_S).contains(&dt_s) && gs_kt >= VEL_LEAD_MIN_GS_KT {
                let (pred_trk, pred_fpa) = self.predict_velocity(&prev, &sample, dt_s);
                let new_fpa = libm::atan2(vsi_fpm * FPM_TO_MPS, gs_kt * KNOTS_TO_MPS).to_degrees();
                self.vel_track_residual_deg =
                    shortest_deg_delta(pred_trk, trk_deg).clamp(-20.0, 20.0);
                self.vel_fpa_residual_deg = (pred_fpa - new_fpa).clamp(-15.0, 15.0);
            } else {
                self.vel_track_residual_deg = 0.0;
                self.vel_fpa_residual_deg = 0.0;
            }
        }
        self.last_vel = Some(sample);
    }

    fn predict_velocity(
        &self,
        vel: &VelocityRefSample,
        cur: &VelocityRefSample,
        age_s: f64,
    ) -> (f64, f64) {
        let res_decay = libm::exp(-age_s / VEL_RESIDUAL_TAU_S);
        let d_hdg = shortest_deg_delta(cur.true_hdg_deg, vel.true_hdg_deg);
        let trk_pred =
            (vel.trk_deg + d_hdg + self.vel_track_residual_deg * res_decay).rem_euclid(360.0);
        let gs_mps = (cur.gs_kt * KNOTS_TO_MPS).max(1.0);
        let fpa_ref_deg =
            libm::atan2(vel.vsi_fpm * FPM_TO_MPS, vel.gs_kt * KNOTS_TO_MPS).to_degrees();
        let d_pitch =
            (cur.pitch_deg - vel.pitch_deg).clamp(-VEL_PITCH_CLAMP_DEG, VEL_PITCH_CLAMP_DEG);
        let fpa_lead = VEL_FPA_LEAD_GAIN * d_pitch * libm::exp(-age_s / VEL_FPA_DECAY_TAU_S);
        let fpa_pred =
            (fpa_ref_deg + fpa_lead + self.vel_fpa_residual_deg * res_decay).clamp(-35.0, 35.0);
        let _ = (gs_mps, cur.roll_deg);
        (trk_pred, fpa_pred)
    }

    /// Applies attitude-aided flight-path velocity lead between GNSS/VSI packets (AC 25-11B §5.9)
    /// while preserving steady-state crosswind crab angle.
    pub fn smooth_velocity(&self, own: &mut OwnshipState, now_ms: u64) {
        let Some(vel) = self.last_vel else {
            return;
        };
        if !own.ground_vector_valid || own.ground_speed_kt.unwrap_or(0.0) < VEL_LEAD_MIN_GS_KT {
            return;
        }
        let age_s = (now_ms.saturating_sub(vel.timestamp_ms) as f64) * 0.001;
        if !(0.0..=VEL_LEAD_MAX_AGE_S).contains(&age_s) {
            return;
        }
        let cur = VelocityRefSample {
            true_hdg_deg: own.true_heading_deg.unwrap_or(vel.true_hdg_deg),
            pitch_deg: own.pitch_deg.unwrap_or(vel.pitch_deg),
            roll_deg: own.roll_deg.unwrap_or(vel.roll_deg),
            gs_kt: own.ground_speed_kt.unwrap_or(vel.gs_kt),
            trk_deg: own.ground_track_true_deg.unwrap_or(vel.trk_deg),
            vsi_fpm: own.vertical_speed_fpm.unwrap_or(vel.vsi_fpm),
            timestamp_ms: now_ms,
        };
        let (trk_pred, fpa_pred_deg) = self.predict_velocity(&vel, &cur, age_s);
        let gs_mps = cur.gs_kt * KNOTS_TO_MPS;
        own.ground_track_true_deg = Some(trk_pred);
        own.vertical_speed_fpm = Some((gs_mps * libm::tan(fpa_pred_deg.to_radians())) / FPM_TO_MPS);
        own.clock.mark(TelemetryGroup::VerticalSpeed, now_ms);
    }
}

fn extrapolate_position(
    prev: &PositionSample,
    planet: &PlanetaryReference,
    dt_s: f64,
) -> (f64, f64, Option<f64>, Option<f64>) {
    if prev.gs_kt < 2.0 {
        return (prev.lat_deg, prev.lon_deg, prev.gnss_alt_m, prev.pa_ft);
    }
    let ahead = planet.sphere().destination(
        LatLon::new(prev.lat_deg, prev.lon_deg),
        prev.trk_deg,
        prev.gs_kt * KNOTS_TO_MPS * dt_s,
    );
    let vz_mps = prev.vsi_fpm * FPM_TO_MPS;
    let gnss_alt = prev.gnss_alt_m.map(|a| a + vz_mps * dt_s);
    let pa = prev.pa_ft.map(|ft| ft + prev.vsi_fpm * (dt_s / 60.0));
    (ahead.lat_deg, ahead.lon_deg, gnss_alt, pa)
}

fn shortest_deg_delta(target_deg: f64, prev_deg: f64) -> f64 {
    ((target_deg - prev_deg) + 540.0).rem_euclid(360.0) - 180.0
}

fn wrap_signed_180(deg: f64) -> f64 {
    ((deg + 180.0).rem_euclid(360.0)) - 180.0
}
