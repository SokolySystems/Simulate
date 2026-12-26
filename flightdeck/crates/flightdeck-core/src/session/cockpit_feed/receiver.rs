//! `CockpitFeed` multi-sender arbitration, EWMA latency estimation, `SO(3)` angular-rate
//! forward prediction, and `TrafficBatch` ingestion into `world::surveillance`.

use super::{
    ACTIVE_SENDER_TIMEOUT_US, CHALLENGER_PROMOTE_FRAMES, DEFAULT_TRANSPORT_LATENCY_US,
    MAX_PREDICT_LEAD_S, MAX_TRANSPORT_LATENCY_US, MIN_TRANSPORT_LATENCY_US,
};
use crate::fusion::math::{Quat64, Vec3};
use crate::session::FlightDeckSession;
use flightdeck_link::cockpit_feed::{
    CockpitFeedError, CockpitFrameHeader, CockpitStatePayload, DecodedCockpitFrame,
    FLAG_HAS_AIRDATA, FLAG_HAS_ATTITUDE, FLAG_HAS_POSITION, FLAG_HAS_RATES, FLAG_MOUNT_CAGED,
    SRC_CAGED_DEVICE_IMU, SRC_CONNEXT_AHRS, SRC_CONNEXT_GNSS, SRC_DEVICE_GNSS, SRC_GDL90_AHRS,
    SRC_GDL90_GNSS, TrafficBatchEntry, decode_frame,
};
use flightdeck_link::traffic::{
    HARDWARE_GDL90_SOURCE_ID, PANEL_CONNEXT_SOURCE_ID, SOURCE_MASK_PANEL,
};
use flightdeck_ownship::telemetry::{
    FPM_TO_MPS, KNOTS_TO_MPS, OwnshipIdentity, OwnshipState, TelemetryGroup,
};
use great_circle::{LatLon, Sphere};
use world::surveillance::{
    AddressNamespace, AirGroundState, Band, Callsign, DeliveryPath, ObservationOrigin,
    ObservationTime, PositionObservation, SourceRef, TimeBasis, TrackKey, TrafficObservation,
    VelocityObservation, VerticalRateSource, Wgs84Position,
};

#[derive(Clone, Copy, Debug)]
pub(super) struct SenderSlot {
    pub(super) sender_id: u64,
    pub(super) priority: u8,
    pub(super) flags: u8,
    pub(super) payload: CockpitStatePayload,
    pub(super) last_rx_mono_us: u64,
    pub(super) last_rx_ms: u64,
    pub(super) rx_rate_hz: f32,
    pub(super) ewma_transport_us: f64,
    pub(super) clock_offset_us: Option<i128>,
}

impl SenderSlot {
    pub(super) const fn source_label(&self) -> &'static str {
        let m = self.payload.source_mask;
        if (m & SRC_CONNEXT_AHRS) != 0 {
            "Panel AHRS"
        } else if (m & SRC_GDL90_AHRS) != 0 {
            "GDL-90 AHRS"
        } else if (m & SRC_CONNEXT_GNSS) != 0 && (m & SRC_CAGED_DEVICE_IMU) != 0 {
            "Panel GNSS + Caged IMU"
        } else if (m & SRC_CONNEXT_GNSS) != 0 {
            "Panel GNSS"
        } else if (m & SRC_GDL90_GNSS) != 0 {
            "GDL-90 GNSS"
        } else if (m & SRC_CAGED_DEVICE_IMU) != 0 {
            "Caged Device IMU"
        } else {
            "Cockpit Link"
        }
    }
}

pub(super) fn ingest_datagram(
    sess: &mut FlightDeckSession,
    raw: &[u8],
    now_mono_us: u64,
    now_ms: u64,
) -> u8 {
    let Some(&key) = sess.cockpit_feed.active_key() else {
        return 0;
    };
    let decoded = match decode_frame(&key, raw, &mut sess.cockpit_feed.replay) {
        Ok(frame) => frame,
        Err(CockpitFeedError::ReplayRejected) => {
            sess.cockpit_feed.replay_rejected = sess.cockpit_feed.replay_rejected.wrapping_add(1);
            return 0;
        }
        Err(_) => {
            sess.cockpit_feed.auth_rejected = sess.cockpit_feed.auth_rejected.wrapping_add(1);
            return 0;
        }
    };
    match decoded {
        DecodedCockpitFrame::State { header, payload } => {
            sess.cockpit_feed.rx_packets = sess.cockpit_feed.rx_packets.wrapping_add(1);
            update_sender_and_arbitrate(sess, header, payload, now_mono_us, now_ms);
            1
        }
        DecodedCockpitFrame::Traffic { payload, .. } => {
            sess.cockpit_feed.rx_packets = sess.cockpit_feed.rx_packets.wrapping_add(1);
            let own_code = payload.ownship_icao24 & 0x00FF_FFFF;
            if own_code != 0
                && !sess
                    .panel_ownship
                    .as_ref()
                    .is_some_and(|p| (p.mode_s_code & 0x00FF_FFFF) == own_code)
            {
                sess.panel_ownship = Some(OwnshipIdentity {
                    mode_s_code: own_code,
                    callsign: None,
                });
            }
            if sess.planet.is_earth_wgs84() {
                for entry in &payload.targets {
                    ingest_traffic_entry(sess, entry, now_ms);
                }
            }
            2
        }
    }
}

fn update_sender_and_arbitrate(
    sess: &mut FlightDeckSession,
    header: CockpitFrameHeader,
    payload: CockpitStatePayload,
    now_mono_us: u64,
    now_ms: u64,
) {
    let cf = &mut sess.cockpit_feed;
    let mut existing_idx = None;
    let mut free_idx = None;
    let mut oldest_idx = 0_usize;
    let mut oldest_rx = u64::MAX;
    for (idx, slot) in cf.senders.iter().enumerate() {
        match slot {
            Some(s) if s.sender_id == header.sender_id => {
                existing_idx = Some(idx);
                break;
            }
            Some(s) if s.last_rx_mono_us < oldest_rx => {
                oldest_rx = s.last_rx_mono_us;
                oldest_idx = idx;
            }
            None if free_idx.is_none() => free_idx = Some(idx),
            _ => {}
        }
    }
    let slot_idx = existing_idx.or(free_idx).unwrap_or(oldest_idx);
    let raw_delta = i128::from(now_mono_us) - i128::from(payload.tx_mono_us);
    let updated = match cf.senders.get(slot_idx).copied().flatten() {
        Some(prev) if prev.sender_id == header.sender_id => {
            let dt_us = now_mono_us.saturating_sub(prev.last_rx_mono_us);
            let rx_rate_hz = if dt_us > 1_000 {
                let inst_hz = (1_000_000.0 / dt_us as f32).clamp(0.1, 240.0);
                prev.rx_rate_hz * 0.7 + inst_hz * 0.3
            } else {
                prev.rx_rate_hz
            };
            let offset = prev.clock_offset_us.map_or(raw_delta, |o| o.min(raw_delta));
            let sample_delay = ((raw_delta - offset) as f64)
                .clamp(MIN_TRANSPORT_LATENCY_US, MAX_TRANSPORT_LATENCY_US);
            let ewma = prev.ewma_transport_us * 0.8 + sample_delay * 0.2;
            SenderSlot {
                sender_id: header.sender_id,
                priority: header.source_priority,
                flags: header.flags,
                payload,
                last_rx_mono_us: now_mono_us,
                last_rx_ms: now_ms,
                rx_rate_hz,
                ewma_transport_us: ewma,
                clock_offset_us: Some(offset),
            }
        }
        _ => SenderSlot {
            sender_id: header.sender_id,
            priority: header.source_priority,
            flags: header.flags,
            payload,
            last_rx_mono_us: now_mono_us,
            last_rx_ms: now_ms,
            rx_rate_hz: 0.0,
            ewma_transport_us: DEFAULT_TRANSPORT_LATENCY_US,
            clock_offset_us: Some(raw_delta),
        },
    };
    if let Some(dst) = cf.senders.get_mut(slot_idx) {
        *dst = Some(updated);
    }
    arbitrate_active_sender(cf, header.sender_id, header.source_priority, now_mono_us);
}

fn arbitrate_active_sender(
    cf: &mut super::CockpitFeedState,
    sender_id: u64,
    priority: u8,
    now_mono_us: u64,
) {
    let active_info = cf
        .active_sender_id
        .and_then(|id| cf.senders.iter().flatten().find(|s| s.sender_id == id))
        .map(|s| (s.sender_id, s.priority, s.last_rx_mono_us));
    match active_info {
        None => {
            cf.active_sender_id = Some(sender_id);
            cf.challenger_sender_id = None;
            cf.challenger_streak = 0;
        }
        Some((active_id, _, _)) if active_id == sender_id => {
            cf.challenger_sender_id = None;
            cf.challenger_streak = 0;
        }
        Some((_, active_prio, active_rx)) => {
            let timed_out = now_mono_us.saturating_sub(active_rx) > ACTIVE_SENDER_TIMEOUT_US;
            if timed_out {
                cf.active_sender_id = Some(sender_id);
                cf.challenger_sender_id = None;
                cf.challenger_streak = 0;
            } else if priority > active_prio {
                if cf.challenger_sender_id == Some(sender_id) {
                    cf.challenger_streak = cf.challenger_streak.saturating_add(1);
                } else {
                    cf.challenger_sender_id = Some(sender_id);
                    cf.challenger_streak = 1;
                }
                if cf.challenger_streak >= CHALLENGER_PROMOTE_FRAMES {
                    cf.active_sender_id = Some(sender_id);
                    cf.challenger_sender_id = None;
                    cf.challenger_streak = 0;
                }
            }
        }
    }
}

pub(super) fn resolve_predicted_ownship(
    sess: &mut FlightDeckSession,
    now_ms: u64,
) -> Option<OwnshipState> {
    let active_id = sess.cockpit_feed.active_sender_id?;
    let slot = sess
        .cockpit_feed
        .senders
        .iter()
        .flatten()
        .find(|s| s.sender_id == active_id)
        .copied()?;
    if now_ms.saturating_sub(slot.last_rx_ms) > 2_500 {
        return None;
    }
    let p = slot.payload;
    let age_us = sess.cockpit_feed.last_render_mono_us.map_or(
        now_ms.saturating_sub(slot.last_rx_ms).saturating_mul(1_000),
        |r| r.saturating_sub(slot.last_rx_mono_us),
    );
    let total_lead_s = ((f64::from(p.rx_to_tx_us) + slot.ewma_transport_us + age_us as f64) * 1e-6)
        .clamp(0.0, MAX_PREDICT_LEAD_S);

    let mut out = sess.ownship.clone();
    let (d_hdg_deg, d_pitch_deg) =
        apply_predicted_attitude(&mut out, slot.flags, &p, total_lead_s, now_ms);
    apply_predicted_position(
        &mut out,
        slot.flags,
        &p,
        sess.planet.sphere(),
        total_lead_s,
        now_ms,
    );
    apply_airdata(&mut out, slot.flags, &p, total_lead_s, now_ms);
    apply_predicted_velocity_lead(&mut out, d_hdg_deg, d_pitch_deg, now_ms);

    let nav_label = if (p.source_mask & (SRC_CONNEXT_GNSS | SRC_GDL90_GNSS | SRC_DEVICE_GNSS)) != 0
    {
        "COCKPIT LINK GNSS"
    } else {
        "NO GNSS"
    };
    let att_label = if (slot.flags & FLAG_MOUNT_CAGED) != 0 {
        "COCKPIT LINK IMU"
    } else if (slot.flags & FLAG_HAS_ATTITUDE) != 0 {
        "COCKPIT LINK AHRS"
    } else {
        "NO AHRS"
    };
    Some(sess.fusion.resolve_cockpit_feed_ownship(
        &out,
        nav_label,
        att_label,
        sess.epoch,
        &sess.planet,
    ))
}

fn apply_predicted_attitude(
    out: &mut OwnshipState,
    flags: u8,
    p: &CockpitStatePayload,
    lead_s: f64,
    now_ms: u64,
) -> (f64, f64) {
    if (flags & FLAG_HAS_ATTITUDE) == 0 {
        return (0.0, 0.0);
    }
    let q_rx = Quat64 {
        w: f64::from(p.att_quat_body_to_enu[0]),
        x: f64::from(p.att_quat_body_to_enu[1]),
        y: f64::from(p.att_quat_body_to_enu[2]),
        z: f64::from(p.att_quat_body_to_enu[3]),
    }
    .normalized();
    let omega = if (flags & FLAG_HAS_RATES) != 0 {
        Vec3::new(
            f64::from(p.body_rates_rps[0]),
            f64::from(p.body_rates_rps[1]),
            f64::from(p.body_rates_rps[2]),
        )
    } else {
        Vec3::default()
    };
    let q_pred = q_rx.integrate_body_rate(omega, lead_s);
    let (rx_hdg, rx_pitch, _) = q_rx.to_aviation_euler();
    let (true_hdg, pitch_deg, roll_deg) = q_pred.to_aviation_euler();
    out.true_heading_deg = Some(true_hdg);
    out.pitch_deg = Some(pitch_deg.clamp(-89.0, 89.0));
    out.roll_deg = Some(roll_deg.clamp(-180.0, 180.0));
    if p.heading_mag_deg.is_finite() {
        out.magnetic_heading_deg = Some(f64::from(p.heading_mag_deg));
    }
    out.clock.mark(TelemetryGroup::Attitude, now_ms);
    let d_hdg = ((true_hdg - rx_hdg) + 540.0).rem_euclid(360.0) - 180.0;
    (d_hdg, pitch_deg - rx_pitch)
}

fn apply_predicted_velocity_lead(
    out: &mut OwnshipState,
    d_hdg_deg: f64,
    d_pitch_deg: f64,
    now_ms: u64,
) {
    let Some(gs_kt) = out
        .ground_speed_kt
        .filter(|&g| out.ground_vector_valid && g >= 25.0)
    else {
        return;
    };
    if let Some(trk) = out.ground_track_true_deg {
        out.ground_track_true_deg = Some((trk + d_hdg_deg).rem_euclid(360.0));
    }
    if let Some(vsi_fpm) = out.vertical_speed_fpm {
        let gs_mps = gs_kt * KNOTS_TO_MPS;
        let fpa_deg = libm::atan2(vsi_fpm * FPM_TO_MPS, gs_mps).to_degrees();
        let fpa_pred = (fpa_deg + 0.85 * d_pitch_deg.clamp(-25.0, 25.0)).clamp(-35.0, 35.0);
        out.vertical_speed_fpm = Some((gs_mps * libm::tan(fpa_pred.to_radians())) / FPM_TO_MPS);
        out.clock.mark(TelemetryGroup::VerticalSpeed, now_ms);
    }
}

fn apply_predicted_position(
    out: &mut OwnshipState,
    flags: u8,
    p: &CockpitStatePayload,
    sphere: Sphere,
    lead_s: f64,
    now_ms: u64,
) {
    if (flags & FLAG_HAS_POSITION) == 0 || !p.lat_deg.is_finite() || !p.lon_deg.is_finite() {
        return;
    }
    let (mut lat, mut lon) = (p.lat_deg, p.lon_deg);
    let gs_kt = f64::from(p.gs_kt);
    let trk_deg = f64::from(p.track_true_deg);
    if gs_kt.is_finite() && trk_deg.is_finite() && gs_kt >= 2.0 {
        let ahead = sphere.destination(
            LatLon::new(lat, lon),
            trk_deg,
            gs_kt * KNOTS_TO_MPS * lead_s,
        );
        (lat, lon) = (ahead.lat_deg, ahead.lon_deg);
        out.ground_speed_kt = Some(gs_kt);
        out.ground_track_true_deg = Some(trk_deg.rem_euclid(360.0));
        out.ground_vector_valid = true;
        out.clock.mark(TelemetryGroup::GroundVector, now_ms);
    }
    out.latitude_deg = Some(lat);
    out.longitude_deg = Some(lon);
    out.gnss_valid = true;
    out.clock.mark(TelemetryGroup::Position, now_ms);
    let vsi_mps = if p.vsi_fpm.is_finite() {
        f64::from(p.vsi_fpm) * FPM_TO_MPS
    } else {
        0.0
    };
    if p.alt_msl_m.is_finite() {
        out.set_geometric_altitude(Some(f64::from(p.alt_msl_m) + vsi_mps * lead_s), now_ms);
    }
}

fn apply_airdata(
    out: &mut OwnshipState,
    flags: u8,
    p: &CockpitStatePayload,
    lead_s: f64,
    now_ms: u64,
) {
    if (flags & FLAG_HAS_AIRDATA) == 0 {
        return;
    }
    if p.baro_alt_ft.is_finite() {
        let vsi = if p.vsi_fpm.is_finite() {
            f64::from(p.vsi_fpm)
        } else {
            0.0
        };
        out.pressure_altitude_ft = Some(f64::from(p.baro_alt_ft) + vsi * (lead_s / 60.0));
        out.clock.mark(TelemetryGroup::PressureAltitude, now_ms);
    }
    if p.ias_kt.is_finite() {
        out.indicated_airspeed_kt = Some(f64::from(p.ias_kt));
        out.clock.mark(TelemetryGroup::Airspeed, now_ms);
    }
    if p.vsi_fpm.is_finite() {
        out.vertical_speed_fpm = Some(f64::from(p.vsi_fpm));
        out.clock.mark(TelemetryGroup::VerticalSpeed, now_ms);
    }
}

fn ingest_traffic_entry(sess: &mut FlightDeckSession, entry: &TrafficBatchEntry, now_ms: u64) {
    if !entry.lat_deg.is_finite() || !entry.lon_deg.is_finite() {
        return;
    }
    let from_panel = (entry.source_mask & SOURCE_MASK_PANEL) != 0;
    let (source_id, delivery, origin) = if from_panel {
        (
            PANEL_CONNEXT_SOURCE_ID,
            DeliveryPath::InstalledAvionics,
            ObservationOrigin::AdsbDirect {
                band: Band::Adsb1090,
            },
        )
    } else {
        (
            HARDWARE_GDL90_SOURCE_ID,
            DeliveryPath::LocalReceiver,
            ObservationOrigin::AdsbDirect {
                band: Band::Adsb1090,
            },
        )
    };
    let now_us = now_ms.saturating_mul(1_000);
    let age_us = u64::from(entry.obs_age_ms).saturating_mul(1_000);
    let observed_at_micros = now_us.saturating_sub(age_us);
    let obs_time = if entry.obs_age_ms > 0 {
        ObservationTime::mapped(now_us, observed_at_micros, 50_000)
    } else {
        ObservationTime {
            received_at_micros: now_us,
            observed_at_micros: now_us,
            basis: TimeBasis::LocalIngress,
        }
    };
    let key = TrackKey::new(AddressNamespace::Icao, entry.icao24 & 0x00FF_FFFF);
    let mut obs = TrafficObservation::new(
        obs_time,
        SourceRef::new(source_id, 0, delivery),
        origin,
        key,
    );
    obs.position = Some(PositionObservation::Decoded(Wgs84Position {
        latitude_deg: entry.lat_deg.clamp(-90.0, 90.0),
        longitude_deg: entry.lon_deg.clamp(-180.0, 180.0),
    }));
    if entry.alt_ft.is_finite() {
        obs.pressure_altitude_ft = Some(entry.alt_ft.round() as i32);
    }
    if entry.gs_kt.is_finite() && entry.track_deg.is_finite() {
        let mut vel = VelocityObservation::default();
        vel.ground_speed_kt = Some(f64::from(entry.gs_kt).max(0.0));
        vel.track_angle_deg_true = Some(f64::from(entry.track_deg).rem_euclid(360.0));
        vel.vertical_rate_fpm = Some(entry.vs_fpm);
        vel.vertical_rate_source = Some(VerticalRateSource::Barometric);
        obs.velocity = Some(vel);
    }
    let cs_end = entry
        .callsign
        .iter()
        .position(|&b| b == 0)
        .unwrap_or(entry.callsign.len());
    if let Some(cs_bytes) = entry.callsign.get(..cs_end)
        && let Ok(cs_str) = core::str::from_utf8(cs_bytes)
    {
        let trimmed = cs_str.trim();
        if !trimmed.is_empty() {
            obs.callsign = Some(Callsign::new(trimmed.to_owned()));
        }
    }
    obs.air_ground = Some(if (entry.flags & 1) != 0 {
        AirGroundState::Airborne
    } else {
        AirGroundState::Ground
    });
    drop(sess.traffic.ingest_observation(obs));
}
