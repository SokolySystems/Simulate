//! Multi-source provenance ledger and RTCA DO-317B-aligned spatial-kinematic deduplicator.
//!
//! Works alongside [`world::surveillance::SurveillanceEngine`] to:
//! 1. Track all active delivery paths (`GDL-90`, `Garmin Panel`, `Internet ADS-B`, `Replay/Sim`)
//!    contributing to each track (`source_mask`), even when [`SurveillanceEngine`] fuses them into
//!    a single [`TrackSnapshot`].
//! 2. Suppress cross-namespace ghost echoes (`TisbTrackFile`, `SelfAssigned`, `AdsbNonIcao` `~hex`
//!    MLAT/TIS-B) and latency-skewed duplicates by comparing time-synchronized dead-reckoned ENU
//!    positions at the same monotonic instant `now_us`, enriching missing callsign/velocity fields
//!    onto the highest-authority surviving target while preserving genuinely distinct ICAO24 aircraft.

use super::{
    SOURCE_MASK_GDL90, SOURCE_MASK_INTERNET, SOURCE_MASK_PANEL, SOURCE_MASK_REPLAY_SIM,
    SurveillanceSourceCounts, TrafficDisplayTarget,
};
use crate::telemetry::FEET_TO_METRES;
use crate::traffic::projection::vertical_trend_arrow;
use std::collections::BTreeMap;
use world::surveillance::{
    AddressNamespace, DeliveryPath, ObservationOrigin, TrackKey, TrackPhase, TrackSnapshot,
};

const SOURCE_ACTIVE_WINDOW_US: u64 = 25_000_000;
const STICKY_MERGE_WINDOW_US: u64 = 12_000_000;
const MAX_LEDGER_KEYS: usize = 4_096;

/// Per-`TrackKey` ledger of recently observed delivery paths (`GDL-90`, `Panel`, `Internet`, `Sim`).
#[derive(Clone, Debug, Default)]
pub(super) struct SourceLedger {
    entries: BTreeMap<TrackKey, [Option<u64>; 4]>,
    alerts: BTreeMap<TrackKey, u64>,
    sticky_merges: BTreeMap<u64, (u64, u64)>,
}

impl SourceLedger {
    /// Clears all recorded source timestamps and sticky dedup associations.
    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.alerts.clear();
        self.sticky_merges.clear();
    }

    /// Returns `true` if `ghost_id` was recently merged into `primary_id`, enabling hysteresis.
    #[must_use]
    pub(super) fn is_sticky_pair(&self, primary_id: u64, ghost_id: u64, now_us: u64) -> bool {
        self.sticky_merges
            .get(&ghost_id)
            .is_some_and(|&(p_id, ts)| {
                p_id == primary_id && now_us.saturating_sub(ts) <= STICKY_MERGE_WINDOW_US
            })
    }

    /// Records a spatial-kinematic ghost merge (`ghost_id -> primary_id`) at `now_us`.
    pub(super) fn record_sticky_merge(&mut self, primary_id: u64, ghost_id: u64, now_us: u64) {
        if self.sticky_merges.len() < MAX_LEDGER_KEYS || self.sticky_merges.contains_key(&ghost_id)
        {
            self.sticky_merges.insert(ghost_id, (primary_id, now_us));
        }
    }

    /// Records a hardware/panel Traffic Alert (`TA`) flag on `key` at `received_at_us`.
    pub(super) fn record_alert(&mut self, key: TrackKey, received_at_us: u64) {
        if self.alerts.len() < MAX_LEDGER_KEYS || self.alerts.contains_key(&key) {
            self.alerts.insert(key, received_at_us);
        }
    }

    /// Whether `track` has an active hardware/panel Traffic Alert (`TA`) within the freshness window.
    #[must_use]
    pub(super) fn has_active_alert(&self, track: &TrackSnapshot, now_us: u64) -> bool {
        if self
            .alerts
            .get(&track.key)
            .is_some_and(|&ts| now_us.saturating_sub(ts) <= 10_000_000)
        {
            return true;
        }
        track.identities.associated().iter().any(|k| {
            self.alerts
                .get(k)
                .is_some_and(|&ts| now_us.saturating_sub(ts) <= 10_000_000)
        })
    }

    /// Records an accepted observation from `delivery` at `received_at_us`.
    pub(super) fn record(&mut self, key: TrackKey, delivery: DeliveryPath, received_at_us: u64) {
        let Some(slot_idx) = delivery_slot_index(delivery) else {
            return;
        };
        if self.entries.len() >= MAX_LEDGER_KEYS && !self.entries.contains_key(&key) {
            self.prune(received_at_us);
            if self.entries.len() >= MAX_LEDGER_KEYS {
                return;
            }
        }
        let slots = self.entries.entry(key).or_default();
        if let Some(cell) = slots.get_mut(slot_idx) {
            *cell = Some(cell.map_or(received_at_us, |prev| prev.max(received_at_us)));
        }
    }

    /// Prunes expired delivery entries older than `SOURCE_ACTIVE_WINDOW_US` relative to `now_us`.
    pub(super) fn prune(&mut self, now_us: u64) {
        self.alerts
            .retain(|_, ts| now_us.saturating_sub(*ts) <= SOURCE_ACTIVE_WINDOW_US);
        self.sticky_merges
            .retain(|_, &mut (_, ts)| now_us.saturating_sub(ts) <= STICKY_MERGE_WINDOW_US);
        self.entries.retain(|_, slots| {
            let mut any_live = false;
            for slot in slots.iter_mut() {
                if let Some(ts) = *slot {
                    if now_us.saturating_sub(ts) <= SOURCE_ACTIVE_WINDOW_US {
                        any_live = true;
                    } else {
                        *slot = None;
                    }
                }
            }
            any_live
        });
    }

    /// Computes the active `source_mask` across `track.key` and `track.associated_keys` at `now_us`.
    #[must_use]
    pub(super) fn active_mask(&self, track: &TrackSnapshot, now_us: u64) -> u8 {
        let mut mask = self.key_mask(track.key, now_us);
        for &assoc in track.identities.associated() {
            mask |= self.key_mask(assoc, now_us);
        }
        if let Some(pos) = &track.position {
            mask |= delivery_bit(pos.provenance.source.delivery);
        }
        mask
    }

    fn key_mask(&self, key: TrackKey, now_us: u64) -> u8 {
        let Some(slots) = self.entries.get(&key) else {
            return 0;
        };
        let bits = [
            SOURCE_MASK_GDL90,
            SOURCE_MASK_PANEL,
            SOURCE_MASK_INTERNET,
            SOURCE_MASK_REPLAY_SIM,
        ];
        let mut mask = 0u8;
        for (slot, &bit) in slots.iter().zip(bits.iter()) {
            if slot.is_some_and(|ts| now_us.saturating_sub(ts) <= SOURCE_ACTIVE_WINDOW_US) {
                mask |= bit;
            }
        }
        mask
    }
}

/// Candidate projected track awaiting cross-key spatial-kinematic deduplication.
#[derive(Clone, Debug)]
pub(super) struct ProjectedCandidate {
    pub(super) snapshot: TrackSnapshot,
    pub(super) target: TrafficDisplayTarget,
    pub(super) has_explicit_callsign: bool,
    pub(super) has_altitude: bool,
    pub(super) has_velocity: bool,
}

/// Deduplicates projected candidates at `now_us`, enriching surviving primary tracks from merged
/// ghost tracks, recording sticky associations for borderline hysteresis, updating `counts`, and
/// sorting survivors by threat descending then range ascending.
#[must_use]
pub(super) fn deduplicate_candidates(
    mut candidates: Vec<ProjectedCandidate>,
    ledger: &mut SourceLedger,
    now_us: u64,
    counts: &mut SurveillanceSourceCounts,
) -> Vec<ProjectedCandidate> {
    candidates.sort_by(|a, b| {
        authority_rank(b)
            .cmp(&authority_rank(a))
            .then_with(|| a.target.track_id.cmp(&b.target.track_id))
    });

    let mut survivors: Vec<ProjectedCandidate> = Vec::with_capacity(candidates.len());
    for cand in candidates {
        let best_idx = survivors
            .iter()
            .enumerate()
            .filter_map(|(idx, surv)| {
                let sticky =
                    ledger.is_sticky_pair(surv.target.track_id, cand.target.track_id, now_us);
                ghost_match_score_m(surv, &cand, sticky).map(|dist| (idx, dist))
            })
            .min_by(|(_, d1), (_, d2)| d1.total_cmp(d2))
            .map(|(idx, _)| idx);
        if let Some(idx) = best_idx
            && let Some(primary) = survivors.get_mut(idx)
        {
            ledger.record_sticky_merge(primary.target.track_id, cand.target.track_id, now_us);
            merge_ghost_into_primary(primary, &cand);
            counts.deduped_ghost_tracks = counts.deduped_ghost_tracks.wrapping_add(1);
        } else {
            survivors.push(cand);
        }
    }

    for surv in &survivors {
        if !surv.target.ownship_shadow && surv.target.source_mask.count_ones() >= 2 {
            counts.multi_source_tracks = counts.multi_source_tracks.wrapping_add(1);
        }
    }

    survivors.sort_by(|a, b| {
        a.target
            .ownship_shadow
            .cmp(&b.target.ownship_shadow)
            .then_with(|| b.target.threat.cmp(&a.target.threat))
            .then_with(|| a.target.slant_range_nm.total_cmp(&b.target.slant_range_nm))
            .then_with(|| a.target.track_id.cmp(&b.target.track_id))
    });
    survivors
}

pub(super) const fn delivery_bit(delivery: DeliveryPath) -> u8 {
    match delivery {
        DeliveryPath::LocalReceiver => SOURCE_MASK_GDL90,
        DeliveryPath::InstalledAvionics => SOURCE_MASK_PANEL,
        DeliveryPath::NetworkProvider => SOURCE_MASK_INTERNET,
        DeliveryPath::Replay | DeliveryPath::Simulator => SOURCE_MASK_REPLAY_SIM,
        _ => 0,
    }
}

const fn delivery_slot_index(delivery: DeliveryPath) -> Option<usize> {
    match delivery {
        DeliveryPath::LocalReceiver => Some(0),
        DeliveryPath::InstalledAvionics => Some(1),
        DeliveryPath::NetworkProvider => Some(2),
        DeliveryPath::Replay | DeliveryPath::Simulator => Some(3),
        _ => None,
    }
}

fn authority_rank(c: &ProjectedCandidate) -> (u8, u8, u8, u8, u8, u8) {
    let active = u8::from(c.snapshot.phase == TrackPhase::Active);
    let ns_rank = namespace_rank(c.snapshot.key.namespace);
    let (orig_rank, deliv_rank) = c.snapshot.position.as_ref().map_or((0, 0), |p| {
        (
            origin_precedence(p.provenance.origin),
            delivery_precedence(p.provenance.source.delivery),
        )
    });
    (
        active,
        ns_rank,
        orig_rank,
        deliv_rank,
        u8::from(c.has_explicit_callsign),
        u8::from(c.has_velocity),
    )
}

const fn namespace_rank(ns: AddressNamespace) -> u8 {
    match ns {
        AddressNamespace::Icao => 5,
        AddressNamespace::SurfaceVehicle => 4,
        AddressNamespace::SelfAssigned => 3,
        AddressNamespace::AdsbNonIcao => 2,
        AddressNamespace::TisbTrackFile | AddressNamespace::TisbModeATrackFile => 1,
        _ => 0,
    }
}

const fn origin_precedence(origin: ObservationOrigin) -> u8 {
    match origin {
        ObservationOrigin::AdsbDirect { .. } => 9,
        ObservationOrigin::ModeSReply => 8,
        ObservationOrigin::AdsR { .. } => 7,
        ObservationOrigin::Mlat => 6,
        ObservationOrigin::Radar => 5,
        ObservationOrigin::Tisb { .. } => 4,
        ObservationOrigin::PanelFused => 3,
        ObservationOrigin::ProviderFused => 2,
        ObservationOrigin::Replay => 1,
        _ => 0,
    }
}

const fn delivery_precedence(delivery: DeliveryPath) -> u8 {
    match delivery {
        DeliveryPath::LocalReceiver => 4,
        DeliveryPath::InstalledAvionics => 3,
        DeliveryPath::NetworkProvider => 2,
        DeliveryPath::Replay | DeliveryPath::Simulator => 1,
        _ => 0,
    }
}

fn ghost_match_score_m(
    primary: &ProjectedCandidate,
    cand: &ProjectedCandidate,
    sticky: bool,
) -> Option<f64> {
    if primary.target.ownship_shadow != cand.target.ownship_shadow {
        return None;
    }
    if primary.has_explicit_callsign
        && cand.has_explicit_callsign
        && !primary
            .target
            .callsign
            .eq_ignore_ascii_case(&cand.target.callsign)
    {
        return None;
    }
    let same_callsign = primary.has_explicit_callsign && cand.has_explicit_callsign;
    let both_icao = primary.snapshot.key.namespace == AddressNamespace::Icao
        && cand.snapshot.key.namespace == AddressNamespace::Icao;
    if both_icao && !same_callsign {
        return None;
    }

    let horiz_sep_m = enu_horizontal_sep_m(&primary.target.offset_enu_m, &cand.target.offset_enu_m);
    let alt_diff_ft = if primary.has_altitude && cand.has_altitude {
        (f64::from(primary.target.altitude_msl_m - cand.target.altitude_msl_m) / FEET_TO_METRES)
            .abs()
    } else {
        0.0
    };
    let max_vel_sep_mps = if sticky && !both_icao { 28.0 } else { 20.0 };
    let vel_compatible = if primary.has_velocity && cand.has_velocity {
        enu_horizontal_sep_m(
            &primary.target.velocity_enu_mps,
            &cand.target.velocity_enu_mps,
        ) <= max_vel_sep_mps
    } else {
        true
    };
    if !vel_compatible {
        return None;
    }

    if same_callsign {
        let max_cs_sep_m = if both_icao { 450.0 } else { 1_852.0 };
        let max_cs_alt_ft = if both_icao { 250.0 } else { 400.0 };
        if horiz_sep_m <= max_cs_sep_m && alt_diff_ft <= max_cs_alt_ft {
            return Some(horiz_sep_m);
        }
    }
    if both_icao {
        return None;
    }
    let (max_kinematic_sep_m, max_alt_diff_ft) =
        if primary.target.on_ground && cand.target.on_ground {
            (if sticky { 200.0 } else { 120.0 }, 250.0)
        } else if sticky {
            (720.0, 400.0)
        } else {
            (450.0, 250.0)
        };
    (horiz_sep_m <= max_kinematic_sep_m && alt_diff_ft <= max_alt_diff_ft)
        .then_some(horiz_sep_m + alt_diff_ft * 0.5)
}

fn enu_horizontal_sep_m(a: &[f32; 3], b: &[f32; 3]) -> f64 {
    let ae = f64::from(a.first().copied().unwrap_or(0.0));
    let an = f64::from(a.get(1).copied().unwrap_or(0.0));
    let be = f64::from(b.first().copied().unwrap_or(0.0));
    let bn = f64::from(b.get(1).copied().unwrap_or(0.0));
    libm::hypot(ae - be, an - bn)
}

fn merge_ghost_into_primary(primary: &mut ProjectedCandidate, ghost: &ProjectedCandidate) {
    primary.target.source_mask |= ghost.target.source_mask;
    primary.target.threat = primary.target.threat.max(ghost.target.threat);
    let mut refresh_placard = false;

    if !primary.has_explicit_callsign && ghost.has_explicit_callsign {
        primary.target.callsign.clone_from(&ghost.target.callsign);
        primary.has_explicit_callsign = true;
        refresh_placard = true;
    }
    if !primary.has_velocity && ghost.has_velocity {
        primary.target.ground_speed_kt = ghost.target.ground_speed_kt;
        primary.target.velocity_enu_mps = ghost.target.velocity_enu_mps;
        primary.target.track_true_deg = ghost.target.track_true_deg;
        primary.target.vertical_trend = ghost.target.vertical_trend;
        primary.target.time_to_cpa_s = ghost.target.time_to_cpa_s;
        primary.target.cpa_horizontal_m = ghost.target.cpa_horizontal_m;
        primary.has_velocity = true;
        refresh_placard = true;
    }
    if !primary.has_altitude && ghost.has_altitude {
        primary.target.altitude_msl_m = ghost.target.altitude_msl_m;
        primary.target.rel_altitude_hundreds_ft = ghost.target.rel_altitude_hundreds_ft;
        primary.has_altitude = true;
        refresh_placard = true;
    }
    if refresh_placard {
        let arrow = vertical_trend_arrow(primary.target.vertical_trend);
        primary.target.placard = format!(
            "{} {:+03}{} {:.1}NM",
            primary.target.callsign,
            primary.target.rel_altitude_hundreds_ft,
            arrow,
            primary.target.slant_range_nm
        );
    }
}
