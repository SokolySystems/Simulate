//! Display target and HUD contact projection from [`TrackSnapshot`] records.

use super::dedup::ProjectedCandidate;
use super::phase::{
    OwnshipFlightPhase, TrafficContext, TrafficDisplayTier, classify_target_tier,
    evaluate_visibility, format_altitude_tag,
};
use super::{METRES_PER_NM, TrafficDisplayTarget, TrafficThreat};
use crate::connext::nmea::ConnextTrafficTarget;
use crate::gdl90::Gdl90ParticipantReport;
use crate::planet::PlanetaryReference;
use crate::telemetry::{FEET_TO_METRES, FPM_TO_MPS, KNOTS_TO_MPS, OwnshipState};
use indicate_instrument_hud::{Contact, Domain, Identity, MAX_CONTACTS, TargetPicture};
use indicate_instrument_state::SignalStatus;
use world::surveillance::{
    Callsign, DeliveryPath, TrackPhase, TrackSnapshot, VelocityObservation, VerticalRateSource,
};
use world::traffic::{Ownship, TrafficRefusal, relative_to_ownship};
use world_core::{GeodeticPosition, LocalTangentPlane, Ned};

/// Projected ownship-relative target geometry supporting active extrapolation and coasting fallback.
pub(super) struct ProjectedRelative {
    pub(super) lat_deg: f64,
    pub(super) lon_deg: f64,
    pub(super) pressure_altitude_ft: Option<i32>,
    pub(super) north_m: f64,
    pub(super) east_m: f64,
    pub(super) horizontal_range_m: f64,
    pub(super) above_ownship_m: Option<f64>,
    pub(super) cpa: Option<(f64, f64)>,
    pub(super) active: bool,
}

/// Resolves relative target geometry via `world::traffic::relative_to_ownship`, falling back to the
/// track's last reported position when the target is coasting or beyond `extrapolate_max_micros`.
pub(super) fn resolve_relative(
    own_world: &Ownship,
    track: &TrackSnapshot,
    now_us: u64,
) -> Result<ProjectedRelative, TrafficRefusal> {
    match relative_to_ownship(own_world, track, now_us) {
        Ok(rel) => Ok(ProjectedRelative {
            lat_deg: rel.fix.position.latitude_deg,
            lon_deg: rel.fix.position.longitude_deg,
            pressure_altitude_ft: rel.fix.pressure_altitude_ft,
            north_m: rel.north_m,
            east_m: rel.east_m,
            horizontal_range_m: rel.horizontal_range_m,
            above_ownship_m: rel.relative_altitude.map(|a| a.above_ownship_m),
            cpa: rel.cpa.map(|c| (c.time_to_cpa_s, c.horizontal_miss_m)),
            active: track.phase == TrackPhase::Active,
        }),
        Err(TrafficRefusal::Coasting { .. } | TrafficRefusal::PositionStale { .. }) => {
            coasting_fallback_relative(own_world, track)
        }
        Err(refusal) => Err(refusal),
    }
}

fn coasting_fallback_relative(
    own_world: &Ownship,
    track: &TrackSnapshot,
) -> Result<ProjectedRelative, TrafficRefusal> {
    let pos = track
        .position
        .as_ref()
        .ok_or(TrafficRefusal::NoPosition { id: track.id })?;
    let plane = LocalTangentPlane::new(own_world.position)
        .map_err(|_| TrafficRefusal::ReferenceNotUsable)?;
    let level_with_own = GeodeticPosition::wgs84(
        pos.value.latitude_deg,
        pos.value.longitude_deg,
        own_world.position.ellipsoidal_height_m,
    );
    let offset = plane
        .to_ned(level_with_own)
        .map_err(|_| TrafficRefusal::ReferenceNotUsable)?;
    let pressure_altitude_ft = track.pressure_altitude_ft.map(|a| a.value);
    let above_ownship_m =
        if let (Some(t_ft), Some(o_ft)) = (pressure_altitude_ft, own_world.pressure_altitude_ft) {
            Some((f64::from(t_ft) - o_ft) * FEET_TO_METRES)
        } else {
            track.geometric_altitude_ft.map(|g| {
                f64::from(g.value) * FEET_TO_METRES - own_world.position.ellipsoidal_height_m
            })
        };
    Ok(ProjectedRelative {
        lat_deg: pos.value.latitude_deg,
        lon_deg: pos.value.longitude_deg,
        pressure_altitude_ft,
        north_m: offset.north_m,
        east_m: offset.east_m,
        horizontal_range_m: libm::hypot(offset.north_m, offset.east_m),
        above_ownship_m,
        cpa: None,
        active: false,
    })
}

pub(super) fn build_ownship_reference(
    ownship: &OwnshipState,
    fallback_earth_anchor: Option<(f64, f64, f64)>,
    planet: &PlanetaryReference,
) -> (Ownship, Ned, bool) {
    let has_live_own_gnss = ownship.valid_earth_wgs84_position(planet).is_some();
    let own_geo = if let Some(mut pos) = ownship.valid_earth_wgs84_position(planet) {
        if let Some(best_alt_m) = ownship.best_altitude_m() {
            pos.ellipsoidal_height_m = best_alt_m;
        }
        pos
    } else if let Some((lat, lon, alt_m)) = fallback_earth_anchor {
        GeodeticPosition::wgs84(lat, lon, alt_m)
    } else {
        GeodeticPosition::wgs84(40.6925, -74.1687, 0.0)
    };
    let own_vel_ned = ownship_velocity_ned(ownship);
    let own_world = Ownship {
        position: own_geo,
        velocity_ned_m_s: own_vel_ned,
        pressure_altitude_ft: ownship.pressure_altitude_ft,
    };
    (own_world, own_vel_ned, has_live_own_gnss)
}

fn ownship_velocity_ned(ownship: &OwnshipState) -> Ned {
    let (vn, ve) = if ownship.ground_vector_valid
        && let (Some(trk_deg), Some(gs_kt)) =
            (ownship.ground_track_true_deg, ownship.ground_speed_kt)
    {
        let spd = gs_kt * KNOTS_TO_MPS;
        let rad = trk_deg.to_radians();
        (spd * libm::cos(rad), spd * libm::sin(rad))
    } else {
        (0.0, 0.0)
    };
    Ned {
        north_m: vn,
        east_m: ve,
        down_m: -ownship.vertical_speed_fpm.unwrap_or(0.0) * FPM_TO_MPS,
    }
}

pub(super) const fn delivery_code(delivery: DeliveryPath) -> u8 {
    match delivery {
        DeliveryPath::LocalReceiver => 1,
        DeliveryPath::InstalledAvionics => 2,
        DeliveryPath::NetworkProvider => 3,
        DeliveryPath::Replay => 4,
        DeliveryPath::Simulator => 5,
        _ => 0,
    }
}

pub(super) fn build_display_target(
    track: &TrackSnapshot,
    rel: &ProjectedRelative,
    is_ownship_shadow: bool,
    source_mask: u8,
    panel_ta_override: bool,
) -> TrafficDisplayTarget {
    let address_hex = format!("{:06X}", track.key.address & 0x00FF_FFFF);
    let callsign = track
        .callsign
        .as_ref()
        .map_or_else(|| address_hex.clone(), |cs| cs.value.text.clone());
    let delivery = track
        .position
        .as_ref()
        .map_or(DeliveryPath::Unspecified, |p| p.provenance.source.delivery);
    let lat_deg = rel.lat_deg;
    let lon_deg = rel.lon_deg;
    let alt_msl_m = rel
        .pressure_altitude_ft
        .or_else(|| track.geometric_altitude_ft.map(|a| a.value))
        .map_or(0.0, |ft| f64::from(ft) * FEET_TO_METRES);
    let up_m = rel.above_ownship_m.unwrap_or(0.0);
    let slant_range_nm = (libm::hypot(rel.horizontal_range_m, up_m) / METRES_PER_NM) as f32;
    let rel_altitude_hundreds_ft = ((up_m / FEET_TO_METRES) / 100.0).round() as i32;
    let vel_ned = snapshot_velocity_ned(track);
    let gs_kt = track
        .velocity
        .and_then(|v| v.value.ground_speed_kt)
        .unwrap_or_else(|| libm::hypot(vel_ned.north_m, vel_ned.east_m) / KNOTS_TO_MPS);
    let (vertical_trend, placard) =
        format_placard_and_trend(&callsign, rel_altitude_hundreds_ft, slant_range_nm, -vel_ned.down_m);
    let base_threat = if is_ownship_shadow { TrafficThreat::Other } else { classify_threat(rel) };
    let threat = if !is_ownship_shadow && panel_ta_override {
        base_threat.max(TrafficThreat::TrafficAdvisory)
    } else {
        base_threat
    };
    let (time_to_cpa_s, cpa_horizontal_m) = rel.cpa.unwrap_or((0.0, rel.horizontal_range_m));

    TrafficDisplayTarget {
        track_id: track.id.get(),
        address_hex,
        callsign,
        placard,
        latitude_deg: lat_deg,
        longitude_deg: lon_deg,
        altitude_msl_m: alt_msl_m as f32,
        ground_speed_kt: gs_kt as f32,
        offset_enu_m: [rel.east_m as f32, rel.north_m as f32, up_m as f32],
        velocity_enu_mps: [vel_ned.east_m as f32, vel_ned.north_m as f32, (-vel_ned.down_m) as f32],
        track_true_deg: track
            .velocity
            .and_then(|v| v.value.track_angle_deg_true.or(v.value.heading_deg))
            .map(|deg| deg.rem_euclid(360.0) as f32),
        slant_range_nm,
        rel_altitude_hundreds_ft,
        vertical_trend,
        time_to_cpa_s: time_to_cpa_s as f32,
        cpa_horizontal_m: cpa_horizontal_m as f32,
        threat,
        on_ground: track.air_ground.and_then(|ag| ag.value.is_airborne()) == Some(false),
        active: rel.active,
        delivery_code: delivery_code(delivery),
        source_mask,
        ownship_shadow: is_ownship_shadow,
        display_tier: TrafficDisplayTier::BackgroundTraffic,
        visible_in_filter: true,
        altitude_tag: String::new(),
    }
}

pub(super) fn apply_phase_tiering(
    survivors: &mut [ProjectedCandidate],
    own_phase: OwnshipFlightPhase,
    ctx: &TrafficContext,
) -> u32 {
    let mut visible_count = 0_u32;
    let runway = ctx.destination_runway.as_ref();
    for cand in survivors {
        let tier = classify_target_tier(&cand.target, own_phase, runway);
        let visible = evaluate_visibility(tier, &cand.target, own_phase, ctx);
        let alt_tag = format_altitude_tag(&cand.target, own_phase);
        cand.target.display_tier = tier;
        cand.target.visible_in_filter = visible;
        cand.target.altitude_tag = alt_tag;
        if visible {
            visible_count = visible_count.wrapping_add(1);
        }
    }
    visible_count
}

pub(super) const fn vertical_trend_arrow(trend: i8) -> &'static str {
    if trend > 0 {
        "↑"
    } else if trend < 0 {
        "↓"
    } else {
        ""
    }
}

fn format_placard_and_trend(
    callsign: &str,
    rel_alt_hundreds: i32,
    range_nm: f32,
    up_mps: f64,
) -> (i8, String) {
    let climb_fpm = up_mps / FPM_TO_MPS;
    let trend = if climb_fpm >= 300.0 {
        1
    } else if climb_fpm <= -300.0 {
        -1
    } else {
        0
    };
    let arrow = vertical_trend_arrow(trend);
    (
        trend,
        format!("{callsign} {rel_alt_hundreds:+03}{arrow} {range_nm:.1}NM"),
    )
}

pub(super) fn to_hud_contact_from_target(
    target: &TrafficDisplayTarget,
    own_vel_ned: &Ned,
) -> Contact {
    let pe = target.offset_enu_m.first().copied().unwrap_or(0.0);
    let pn = target.offset_enu_m.get(1).copied().unwrap_or(0.0);
    let pu = target.offset_enu_m.get(2).copied().unwrap_or(0.0);
    let ve = f64::from(target.velocity_enu_mps.first().copied().unwrap_or(0.0));
    let vn = f64::from(target.velocity_enu_mps.get(1).copied().unwrap_or(0.0));
    let vu = f64::from(target.velocity_enu_mps.get(2).copied().unwrap_or(0.0));
    Contact {
        relative_position_m: [pn, pe, -pu],
        relative_velocity_mps: [
            (vn - own_vel_ned.north_m) as f32,
            (ve - own_vel_ned.east_m) as f32,
            ((-vu) - own_vel_ned.down_m) as f32,
        ],
        identity: if target.threat >= TrafficThreat::TrafficAdvisory {
            Identity::Hostile
        } else {
            Identity::Friendly
        },
        domain: if target.on_ground {
            Domain::Surface
        } else {
            Domain::Air
        },
        status: if target.active {
            SignalStatus::Valid
        } else {
            SignalStatus::Stale
        },
    }
}

fn snapshot_velocity_ned(track: &TrackSnapshot) -> Ned {
    let Some(vel) = track.velocity.as_ref().map(|v| v.value) else {
        return Ned {
            north_m: 0.0,
            east_m: 0.0,
            down_m: 0.0,
        };
    };
    let spd_mps = vel.ground_speed_kt.unwrap_or(0.0) * KNOTS_TO_MPS;
    let angle_deg = vel.track_angle_deg_true.or(vel.heading_deg);
    let (vn, ve) = angle_deg.map_or((0.0, 0.0), |deg| {
        let rad = deg.to_radians();
        (spd_mps * libm::cos(rad), spd_mps * libm::sin(rad))
    });
    let vd = -vel
        .vertical_rate_fpm
        .map_or(0.0, |f| f64::from(f) * FPM_TO_MPS);
    Ned {
        north_m: vn,
        east_m: ve,
        down_m: vd,
    }
}

fn classify_threat(rel: &ProjectedRelative) -> TrafficThreat {
    let horiz_nm = rel.horizontal_range_m / METRES_PER_NM;
    let abs_alt_ft = rel
        .above_ownship_m
        .map_or(0.0, |m| (m / FEET_TO_METRES).abs());
    let (time_to_cpa_s, cpa_nm) = rel
        .cpa
        .map_or((0.0, horiz_nm), |(t, m)| (t, m / METRES_PER_NM));

    if (horiz_nm <= 0.45 && abs_alt_ft <= 600.0)
        || (time_to_cpa_s > 0.0 && time_to_cpa_s <= 25.0 && cpa_nm <= 0.45 && abs_alt_ft <= 600.0)
    {
        TrafficThreat::ResolutionAdvisory
    } else if (horiz_nm <= 0.80 && abs_alt_ft <= 850.0)
        || (time_to_cpa_s > 0.0 && time_to_cpa_s <= 45.0 && cpa_nm <= 1.20 && abs_alt_ft <= 850.0)
    {
        TrafficThreat::TrafficAdvisory
    } else if horiz_nm <= 6.0 && abs_alt_ft <= 1_200.0 {
        TrafficThreat::Proximate
    } else {
        TrafficThreat::Other
    }
}

pub(super) fn build_hud_and_display_lists(
    survivors: Vec<ProjectedCandidate>,
    own_vel_ned: &Ned,
    has_live_own_gnss: bool,
    designated_track_id: Option<u64>,
) -> (Vec<TrafficDisplayTarget>, TargetPicture) {
    let mut display_targets = Vec::with_capacity(survivors.len());
    let mut picture = TargetPicture::default();
    let mut designated_hud_idx: Option<usize> = None;

    for surv in survivors {
        let target = surv.target;
        if has_live_own_gnss && !target.ownship_shadow && picture.contacts().len() < MAX_CONTACTS {
            let contact = to_hud_contact_from_target(&target, own_vel_ned);
            if let Some(idx) = picture.push(contact)
                && (designated_track_id == Some(target.track_id)
                    || (designated_hud_idx.is_none()
                        && target.threat >= TrafficThreat::TrafficAdvisory))
            {
                designated_hud_idx = Some(idx);
            }
        }
        display_targets.push(target);
    }
    picture.designate(designated_hud_idx);
    (display_targets, picture)
}

pub(super) fn estimate_connext_velocity(
    prev: Option<&TrackSnapshot>,
    new_pos: GeodeticPosition,
    now_us: u64,
) -> Option<VelocityObservation> {
    let prev = prev?;
    let prev_pos = prev.position.as_ref()?;
    let dt_us = now_us.saturating_sub(prev.last_observed_at_micros);
    if !(200_000..=15_000_000).contains(&dt_us) {
        return prev.velocity.map(|v| v.value);
    }
    let prev_alt_m = prev
        .pressure_altitude_ft
        .or(prev.geometric_altitude_ft)
        .map_or(0.0, |a| f64::from(a.value) * FEET_TO_METRES);
    let prev_geo = GeodeticPosition::wgs84(
        prev_pos.value.latitude_deg,
        prev_pos.value.longitude_deg,
        prev_alt_m,
    );
    let plane = LocalTangentPlane::new(prev_geo).ok()?;
    let delta = plane.to_ned(new_pos).ok()?;
    let dt_s = dt_us as f64 * 1e-6;
    let vn = (delta.north_m / dt_s).clamp(-400.0, 400.0);
    let ve = (delta.east_m / dt_s).clamp(-400.0, 400.0);
    let vd = (delta.down_m / dt_s).clamp(-80.0, 80.0);
    let gs_mps = libm::hypot(vn, ve);
    let mut vel = VelocityObservation::default();
    vel.ground_speed_kt = Some(gs_mps / KNOTS_TO_MPS);
    vel.track_angle_deg_true = if gs_mps > 2.0 {
        normalize_deg_360(libm::atan2(ve, vn).to_degrees())
    } else {
        prev.velocity.and_then(|v| v.value.track_angle_deg_true)
    };
    vel.vertical_rate_fpm = Some(((-vd) / FPM_TO_MPS).round() as i32);
    vel.vertical_rate_source = Some(VerticalRateSource::Barometric);
    Some(vel)
}

pub(super) fn build_connext_velocity(target: &ConnextTrafficTarget) -> Option<VelocityObservation> {
    let gs = target
        .ground_speed_kt
        .filter(|v| v.is_finite() && *v >= 0.0);
    let trk = target.track_true_deg.and_then(normalize_deg_360);
    if gs.is_none() && trk.is_none() && target.vertical_speed_fpm.is_none() {
        return None;
    }
    let mut vel = VelocityObservation::default();
    vel.ground_speed_kt = gs;
    vel.track_angle_deg_true = trk;
    vel.vertical_rate_fpm = target.vertical_speed_fpm;
    vel.vertical_rate_source = vel
        .vertical_rate_fpm
        .map(|_| VerticalRateSource::Barometric);
    Some(vel)
}

pub(super) fn build_gdl90_velocity(report: &Gdl90ParticipantReport) -> Option<VelocityObservation> {
    if report.horizontal_speed_kt.is_none()
        && report.track_or_heading_deg.is_none()
        && report.vertical_speed_fpm.is_none()
    {
        return None;
    }
    let mut vel = VelocityObservation::default();
    vel.ground_speed_kt = report
        .horizontal_speed_kt
        .filter(|v| v.is_finite() && *v >= 0.0);
    vel.track_angle_deg_true = report.track_or_heading_deg.and_then(normalize_deg_360);
    vel.vertical_rate_fpm = report.vertical_speed_fpm.map(|f| f.round() as i32);
    vel.vertical_rate_source = vel
        .vertical_rate_fpm
        .map(|_| VerticalRateSource::Barometric);
    Some(vel)
}

fn normalize_deg_360(deg: f64) -> Option<f64> {
    if !deg.is_finite() {
        return None;
    }
    let wrapped = deg.rem_euclid(360.0);
    Some(if (0.0..360.0).contains(&wrapped) {
        wrapped
    } else {
        0.0
    })
}

pub(super) fn sanitize_callsign(raw: &str) -> Option<Callsign> {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .take(8)
        .collect();
    (!cleaned.is_empty()).then(|| Callsign::new(cleaned))
}
