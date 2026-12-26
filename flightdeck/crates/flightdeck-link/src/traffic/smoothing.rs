//! Ingress duplicate/regression guards and critical-damped display smoothing for traffic tracks.

use super::dedup::delivery_precedence;
use super::{METRES_PER_NM, TrafficDisplayTarget};
use flightdeck_ownship::telemetry::KNOTS_TO_MPS;
use great_circle::{LatLon, Sphere};
use std::collections::BTreeMap;
use world::surveillance::{
    AirGroundState, PositionObservation, TimeBasis, TrackSnapshot, TrafficObservation,
};
use world::traffic::Ownship;
use world_core::{GeodeticPosition, LocalTangentPlane};

const DUPLICATE_POS_M: f64 = 3.0;
const DUPLICATE_MAX_AGE_US: u64 = 2_500_000;
const LOWER_DELIVERY_LOCK_US: u64 = 2_500_000;
const REGRESSIVE_WINDOW_US: u64 = 2_000_000;
const REGRESSIVE_ALONG_M: f64 = -8.0;
const REGRESSIVE_CROSS_M: f64 = 60.0;
const MIN_MOVING_GS_KT: f64 = 5.0;
const SMOOTH_MIN_GS_MPS: f64 = 15.0 * KNOTS_TO_MPS;
const SMOOTH_TAU_S: f64 = 0.22;
const SMOOTH_SNAP_ERR_M: f64 = 250.0;
const SMOOTH_CLAMP_ERR_M: f64 = 80.0;
const SMOOTH_MAX_DT_S: f64 = 0.5;
const SMOOTH_PRUNE_MS: u64 = 10_000;
fn track_velocity_en_mps(snap: &TrackSnapshot, obs: &TrafficObservation) -> Option<(f64, f64)> {
    let vel = obs
        .velocity
        .or_else(|| snap.velocity.map(|timed| timed.value))?;
    let gs_kt = vel.ground_speed_kt?;
    let trk_deg = vel.track_angle_deg_true.or(vel.heading_deg)?;
    if !gs_kt.is_finite() || !trk_deg.is_finite() {
        return None;
    }
    let spd_mps = gs_kt.max(0.0) * KNOTS_TO_MPS;
    let rad = trk_deg.to_radians();
    Some((spd_mps * libm::sin(rad), spd_mps * libm::cos(rad)))
}

/// Drops redundant quantized position repeats and stale lower-priority/regressive position
/// updates so `SurveillanceEngine` does not reset extrapolation timestamps backward.
pub(super) fn guard_incoming_position(
    existing: Option<&TrackSnapshot>,
    obs: &mut TrafficObservation,
) {
    let (Some(snap), Some(PositionObservation::Decoded(new_pos))) = (existing, obs.position) else {
        return;
    };
    let Some(prev_pos) = snap.position else {
        return;
    };
    let prev_us = prev_pos.time.observed_at_micros;
    let new_us = obs.time.observed_at_micros;
    let age_us = new_us.saturating_sub(prev_us);

    if delivery_precedence(obs.source.delivery)
        < delivery_precedence(prev_pos.provenance.source.delivery)
        && age_us <= LOWER_DELIVERY_LOCK_US
    {
        obs.position = None;
        return;
    }

    let from = LatLon::new(prev_pos.value.latitude_deg, prev_pos.value.longitude_deg);
    let to = LatLon::new(new_pos.latitude_deg, new_pos.longitude_deg);
    let vel_en = track_velocity_en_mps(snap, obs);
    let gs_mps = vel_en.map_or(0.0, |(ve, vn)| libm::hypot(ve, vn));
    let on_ground = snap.air_ground.map(|ag| ag.value) == Some(AirGroundState::Ground)
        || obs.air_ground == Some(AirGroundState::Ground);

    if !on_ground
        && gs_mps > MIN_MOVING_GS_KT * KNOTS_TO_MPS
        && obs.time.basis == TimeBasis::LocalIngress
        && age_us <= DUPLICATE_MAX_AGE_US
    {
        if Sphere::EARTH.distance_m(from, to) <= DUPLICATE_POS_M {
            obs.position = None;
            return;
        }
    }

    let diff_source = obs.source.id != prev_pos.provenance.source.id
        || obs.source.delivery != prev_pos.provenance.source.delivery;
    if !on_ground
        && diff_source
        && gs_mps > MIN_MOVING_GS_KT * KNOTS_TO_MPS
        && age_us > 0
        && age_us <= REGRESSIVE_WINDOW_US
        && let Some((ve, vn)) = vel_en
    {
        let dt_s = age_us as f64 * 1e-6;
        let expected = Sphere::EARTH.moved(from, vn * dt_s, ve * dt_s);
        let (err_n, err_e) = Sphere::EARTH.leg(expected, to).north_east_m();
        let (ue, un) = (ve / gs_mps, vn / gs_mps);
        let along_m = err_e * ue + err_n * un;
        let cross_m = err_e * (-un) + err_n * ue;
        if along_m < REGRESSIVE_ALONG_M && cross_m.abs() < REGRESSIVE_CROSS_M {
            obs.position = None;
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct SmoothedTrack {
    lat_deg: f64,
    lon_deg: f64,
    last_ms: u64,
}

/// Per-track exponential residual smoother eliminating small ADS-B arrival jitter and
/// quantization step-backs at high display refresh rates (up to 90 Hz).
#[derive(Clone, Debug, Default)]
pub(super) struct TrafficKinematicSmoother {
    entries: BTreeMap<u64, SmoothedTrack>,
}

impl TrafficKinematicSmoother {
    /// Clears all cached smoothed track states.
    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }

    /// Smooths horizontal positions of active display targets consistently relative to `own_world`.
    pub(super) fn smooth_targets(
        &mut self,
        targets: &mut [TrafficDisplayTarget],
        own_world: &Ownship,
        now_ms: u64,
    ) {
        let plane = LocalTangentPlane::new(own_world.position).ok();
        for target in targets.iter_mut() {
            if target.ownship_shadow || !target.active {
                continue;
            }
            if !target.latitude_deg.is_finite() || !target.longitude_deg.is_finite() {
                continue;
            }
            let (sm_lat, sm_lon) = self.step_target(target, now_ms);
            target.latitude_deg = sm_lat;
            target.longitude_deg = sm_lon;
            if let Some(ref ltp) = plane {
                let level = GeodeticPosition::wgs84(
                    sm_lat,
                    sm_lon,
                    own_world.position.ellipsoidal_height_m,
                );
                if let Ok(ned) = ltp.to_ned(level) {
                    let [_, _, raw_up_m] = target.offset_enu_m;
                    let up_m = f64::from(raw_up_m);
                    target.offset_enu_m = [ned.east_m as f32, ned.north_m as f32, up_m as f32];
                    let horiz_m = libm::hypot(ned.north_m, ned.east_m);
                    target.slant_range_nm = (libm::hypot(horiz_m, up_m) / METRES_PER_NM) as f32;
                }
            }
        }
        self.entries
            .retain(|_, entry| now_ms.saturating_sub(entry.last_ms) <= SMOOTH_PRUNE_MS);
    }

    fn step_target(&mut self, target: &TrafficDisplayTarget, now_ms: u64) -> (f64, f64) {
        let Some(prev) = self.entries.get(&target.track_id).copied() else {
            self.entries.insert(
                target.track_id,
                SmoothedTrack {
                    lat_deg: target.latitude_deg,
                    lon_deg: target.longitude_deg,
                    last_ms: now_ms,
                },
            );
            return (target.latitude_deg, target.longitude_deg);
        };
        let dt_s = (now_ms.saturating_sub(prev.last_ms) as f64 * 1e-3).clamp(0.0, SMOOTH_MAX_DT_S);
        let [ve_f, vn_f, _] = target.velocity_enu_mps;
        let ve = f64::from(ve_f);
        let vn = f64::from(vn_f);
        let pred_e = ve * dt_s;
        let pred_n = vn * dt_s;
        let shown = LatLon::new(prev.lat_deg, prev.lon_deg);
        let error = Sphere::EARTH.leg(
            Sphere::EARTH.moved(shown, pred_n, pred_e),
            LatLon::new(target.latitude_deg, target.longitude_deg),
        );
        let err_m = error.distance_m;
        let (err_n, err_e) = error.north_east_m();
        let (out_lat, out_lon) = if !err_m.is_finite() || err_m > SMOOTH_SNAP_ERR_M {
            (target.latitude_deg, target.longitude_deg)
        } else if dt_s <= 0.0 {
            (prev.lat_deg, prev.lon_deg)
        } else {
            let alpha = 1.0 - libm::exp(-dt_s / SMOOTH_TAU_S);
            let mut step_e = pred_e + err_e * alpha;
            let mut step_n = pred_n + err_n * alpha;
            let gs_mps = libm::hypot(ve, vn);
            if !target.on_ground && gs_mps > SMOOTH_MIN_GS_MPS && err_m < SMOOTH_CLAMP_ERR_M {
                let (ue, un) = (ve / gs_mps, vn / gs_mps);
                let along = step_e * ue + step_n * un;
                if along < 0.0 {
                    step_e -= along * ue;
                    step_n -= along * un;
                }
            }
            let next = Sphere::EARTH.moved(shown, step_n, step_e);
            (next.lat_deg, next.lon_deg)
        };
        self.entries.insert(
            target.track_id,
            SmoothedTrack {
                lat_deg: out_lat,
                lon_deg: out_lon,
                last_ms: now_ms,
            },
        );
        (out_lat, out_lon)
    }
}

#[cfg(test)]
mod tests;
