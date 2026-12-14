//! Multi-source ADS-B / TIS-B / MLAT traffic fusion (`world::surveillance` + `world::traffic`),
//! RTCA DO-317B-aligned spatial-kinematic ghost deduplication, panel/GDL-90/tail ownship shadow
//! omission, CPA threat classification, and `Indicate` HUD projection.

mod dedup;
pub mod ownship_icao;
pub mod phase;
mod projection;

use crate::connext::nmea::ConnextTrafficTarget;
use crate::error::FlightDeckError;
use crate::gdl90::Gdl90ParticipantReport;
use crate::planet::PlanetaryReference;
use crate::telemetry::{FEET_TO_METRES, OwnshipIdentity, OwnshipState};
use dedup::{ProjectedCandidate, SourceLedger, deduplicate_candidates};
use indicate_instrument_hud::TargetPicture;
use ownship_icao::{
    accumulate_counts, build_participant_observation, is_ownship_track, tuned_engine_config,
    us_n_number_to_icao24,
};
pub use phase::{
    OwnshipFlightPhase, RunwayEnvelope, TrafficContext, TrafficDisplayTier, TrafficFilterMode,
};
use projection::{
    build_connext_velocity, build_display_target, build_hud_and_display_lists,
    build_ownship_reference, estimate_connext_velocity, sanitize_callsign,
};
use world::surveillance::{
    AddressNamespace, AirGroundState, Band, DeliveryPath, ObservationOrigin, ObservationTime,
    PositionObservation, ProducerInstanceId, SourceRef, SurveillanceEngine, TimeBasis, TrackKey,
    TrafficObservation, Wgs84Position,
};
use world::traffic::TrafficRefusal;
use world_core::GeodeticPosition;

const METRES_PER_NM: f64 = 1_852.0;

/// Runtime source ID assigned to installed Garmin Connext panels inside `world::surveillance`.
pub const PANEL_CONNEXT_SOURCE_ID: u32 = 10;
/// Runtime source ID assigned to portable GDL-90 hardware ADS-B receivers inside `world::surveillance`.
pub const HARDWARE_GDL90_SOURCE_ID: u32 = 20;
/// Runtime source ID assigned to external simulator UDP bridges (`X-Plane` / `MSFS` `:49002`).
pub const EXTERNAL_SIM_UDP_SOURCE_ID: u32 = 40;

/// Bitmask bit (`0x01`) indicating corroboration from a local GDL-90 hardware receiver.
pub const SOURCE_MASK_GDL90: u8 = 1 << 0;
/// Bitmask bit (`0x02`) indicating corroboration from an installed Garmin Connext panel.
pub const SOURCE_MASK_PANEL: u8 = 1 << 1;
/// Bitmask bit (`0x04`) indicating corroboration from an Internet ADS-B aggregator.
pub const SOURCE_MASK_INTERNET: u8 = 1 << 2;
/// Bitmask bit (`0x08`) indicating corroboration from simulation or capture replay.
pub const SOURCE_MASK_REPLAY_SIM: u8 = 1 << 3;

/// Cockpit traffic threat tier derived from ownship-relative range, altitude, and CPA closure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum TrafficThreat {
    /// Non-threatening traffic outside proximate bounds (open cyan/white chevron).
    Other = 0,
    /// Within `6 NM` horizontally and `±1,200 ft` vertically (filled cyan chevron).
    Proximate = 1,
    /// Traffic Advisory (`TA`): closing CPA `< 45 s` within `1.2 NM` / `±850 ft` or `< 0.80 NM` (amber ring).
    TrafficAdvisory = 2,
    /// Resolution / Collision Warning (`RA`): closing CPA `< 25 s` within `0.45 NM` / `±600 ft` (red frame).
    ResolutionAdvisory = 3,
}

/// Per-delivery-path active track breakdown inside [`TrafficCoordinator`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SurveillanceSourceCounts {
    /// Total raw tracks held by `SurveillanceEngine` prior to spatial-kinematic ghost suppression.
    pub total_tracks: u32,
    /// Tracks whose authoritative position came from a Garmin panel (`InstalledAvionics`).
    pub panel_tracks: u32,
    /// Tracks whose authoritative position came from hardware ADS-B (`LocalReceiver`).
    pub hardware_adsb_tracks: u32,
    /// Tracks whose authoritative position came from Internet ADS-B (`NetworkProvider`).
    pub internet_adsb_tracks: u32,
    /// Tracks from simulation or capture replay (`Simulator` / `Replay`).
    pub simulated_tracks: u32,
    /// Tracks omitted from display because they matched ownship's ADS-B identity/shadow.
    pub omitted_ownship_tracks: u32,
    /// Duplicate TIS-B / non-ICAO / MLAT ghost tracks suppressed by spatial-kinematic deduplication.
    pub deduped_ghost_tracks: u32,
    /// Displayed tracks corroborated simultaneously by `>= 2` independent live sources (`PNL+GDL+NET`).
    pub multi_source_tracks: u32,
    /// Subset of displayed tracks visible under the active [`TrafficFilterMode`].
    pub visible_tracks: u32,
    /// Classified ownship operational flight phase at snapshot time.
    pub ownship_phase: OwnshipFlightPhase,
}

/// 2D & 3D fused traffic contact with WGS-84 coordinates, ENU relative kinematics, and CPA threat.
#[derive(Clone, Debug, PartialEq)]
pub struct TrafficDisplayTarget {
    /// Stable track ID assigned by [`SurveillanceEngine`].
    pub track_id: u64,
    /// 24-bit ICAO or track address formatted as 6 uppercase hex digits (e.g. `"A8FCAA"`).
    pub address_hex: String,
    /// Display callsign (flight ID such as `"JBU1990"`, or `"A8FCAA"` when callsign not yet broadcast).
    pub callsign: String,
    /// Formatted cockpit placard string (e.g. `"JBU1990 +12↑ 2.4NM"`).
    pub placard: String,
    /// Dead-reckoned WGS-84 latitude at `now_ms` in degrees (`-90..=90`).
    pub latitude_deg: f64,
    /// Dead-reckoned WGS-84 longitude at `now_ms` in degrees (`-180..=180`).
    pub longitude_deg: f64,
    /// Fused altitude above MSL in metres.
    pub altitude_msl_m: f32,
    /// Fused ground speed in knots.
    pub ground_speed_kt: f32,
    /// Offset from ownship (or map reference) in local East-North-Up metres (`[east_m, north_m, up_m]`).
    pub offset_enu_m: [f32; 3],
    /// Velocity in local East-North-Up metres per second (`[ve, vn, vu]`).
    pub velocity_enu_mps: [f32; 3],
    /// True ground track or heading in degrees `[0, 360)` when known.
    pub track_true_deg: Option<f32>,
    /// Slant range from ownship in nautical miles.
    pub slant_range_nm: f32,
    /// Relative altitude (`target - ownship`) rounded to hundreds of feet (`+12` = `+1,200 ft`).
    pub rel_altitude_hundreds_ft: i32,
    /// Vertical rate trend (`+1` climbing `>= +300 fpm`, `-1` descending `<= -300 fpm`, `0` level).
    pub vertical_trend: i8,
    /// Time to horizontal closest point of approach in seconds (`0` if diverging).
    pub time_to_cpa_s: f32,
    /// Horizontal separation at CPA in metres.
    pub cpa_horizontal_m: f32,
    /// Evaluated cockpit threat level.
    pub threat: TrafficThreat,
    /// Whether the target is on the airport surface (`true`) or airborne (`false`).
    pub on_ground: bool,
    /// Whether the track is actively updated (`true`) or coasting (`false`).
    pub active: bool,
    /// Authoritative delivery path code (`1` GDL-90/Local, `2` Panel, `3` Internet, `4` Replay, `5` Sim).
    pub delivery_code: u8,
    /// Bitmask of all active delivery sources corroborating this target (`SOURCE_MASK_*`).
    pub source_mask: u8,
    /// Whether this track matched ownship's ADS-B identity (`true` when `omit_ownship_adsb == false`).
    pub ownship_shadow: bool,
    /// Tactical display tier computed against ownship phase & destination runway.
    pub display_tier: TrafficDisplayTier,
    /// Whether this target passes the active [`TrafficFilterMode`] gate.
    pub visible_in_filter: bool,
    /// Formatted altitude tag (`"+12↑"`, `"FL340"`, or `"GND"`).
    pub altitude_tag: String,
}

/// Multi-source coordinator wrapping [`SurveillanceEngine`] across Panel, GDL-90, Internet, and Sim feeds.
#[derive(Debug)]
pub struct TrafficCoordinator {
    engine: SurveillanceEngine,
    producer_seq: u64,
    omit_ownship_adsb: bool,
    source_ledger: SourceLedger,
    last_counts: SurveillanceSourceCounts,
}

impl TrafficCoordinator {
    /// Creates an empty [`TrafficCoordinator`] with `omit_ownship_adsb = true` by default.
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Surveillance`] if engine configuration validation fails.
    pub fn new() -> Result<Self, FlightDeckError> {
        let producer_seq = 1;
        let engine =
            SurveillanceEngine::new(tuned_engine_config(), ProducerInstanceId::new(producer_seq))
                .map_err(|e| FlightDeckError::Surveillance {
                reason: e.to_string(),
            })?;
        Ok(Self {
            engine,
            producer_seq,
            omit_ownship_adsb: true,
            source_ledger: SourceLedger::default(),
            last_counts: SurveillanceSourceCounts::default(),
        })
    }

    /// Resets all tracked traffic (used when switching celestial bodies).
    pub fn clear(&mut self) {
        let next_seq = self.producer_seq.wrapping_add(1);
        if let Ok(fresh) =
            SurveillanceEngine::new(tuned_engine_config(), ProducerInstanceId::new(next_seq))
        {
            self.producer_seq = next_seq;
            self.engine = fresh;
            self.source_ledger.clear();
            self.last_counts = SurveillanceSourceCounts::default();
        }
    }

    /// Underlying [`SurveillanceEngine`] reference.
    #[must_use]
    pub const fn engine(&self) -> &SurveillanceEngine {
        &self.engine
    }

    /// Whether ownship ADS-B/TIS-B echoes are omitted from 2D/3D displays and HUD contacts.
    #[must_use]
    pub const fn omit_ownship_adsb(&self) -> bool {
        self.omit_ownship_adsb
    }

    /// Enables or disables omitting ownship's own ADS-B shadow from 2D/3D traffic displays.
    pub fn set_omit_ownship_adsb(&mut self, omit: bool) {
        self.omit_ownship_adsb = omit;
    }

    /// Latest per-source track statistics from the most recent [`Self::snapshot`].
    #[must_use]
    pub const fn last_counts(&self) -> SurveillanceSourceCounts {
        self.last_counts
    }

    /// Synchronizes all known ownship identities (Garmin panel slot 0, GDL-90 `0x0A`, manual hex/tail)
    /// into [`SurveillanceEngine::set_ownship_identities`].
    pub fn sync_ownship_identities(&mut self, identities: &[OwnshipIdentity]) {
        let mut keys = Vec::new();
        for id in identities {
            let code = id.mode_s_code & 0x00FF_FFFF;
            if code != 0 {
                for ns in [
                    AddressNamespace::Icao,
                    AddressNamespace::AdsbNonIcao,
                    AddressNamespace::SelfAssigned,
                ] {
                    let key = TrackKey::new(ns, code);
                    if !keys.contains(&key) {
                        keys.push(key);
                    }
                }
            }
            if let Some(cs) = id.callsign.as_deref()
                && let Some(derived) = us_n_number_to_icao24(cs)
            {
                let key = TrackKey::new(AddressNamespace::Icao, derived);
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
        }
        let _res = self.engine.set_ownship_identities(&keys, |_| {});
    }

    /// Ingests one Connext service `0x30` traffic target at monotonic `now_ms`.
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Surveillance`] if coordinates are out of WGS-84 range.
    pub fn ingest_connext_target(
        &mut self,
        target: &ConnextTrafficTarget,
        delivery: DeliveryPath,
        now_ms: u64,
    ) -> Result<(), FlightDeckError> {
        let now_us = now_ms.saturating_mul(1_000);
        let key = TrackKey::new(target.namespace, target.address & 0x00FF_FFFF);
        let alt_m = target
            .pressure_altitude_ft
            .map_or(0.0, |ft| f64::from(ft) * FEET_TO_METRES);
        let new_pos = GeodeticPosition::wgs84(target.latitude_deg, target.longitude_deg, alt_m);
        let velocity = build_connext_velocity(target).or_else(|| {
            estimate_connext_velocity(self.engine.snapshot(key).as_deref(), new_pos, now_us)
        });
        let origin =
            if target.namespace == AddressNamespace::TisbTrackFile || target.address_type == 2 {
                ObservationOrigin::Tisb {
                    band: Band::Adsb1090,
                }
            } else if delivery == DeliveryPath::InstalledAvionics {
                ObservationOrigin::PanelFused
            } else {
                ObservationOrigin::AdsbDirect {
                    band: Band::Adsb1090,
                }
            };

        let mut obs = TrafficObservation::new(
            ObservationTime {
                received_at_micros: now_us,
                observed_at_micros: now_us,
                basis: TimeBasis::LocalIngress,
            },
            SourceRef::new(PANEL_CONNEXT_SOURCE_ID, 0, delivery),
            origin,
            key,
        );
        obs.position = Some(PositionObservation::Decoded(Wgs84Position {
            latitude_deg: target.latitude_deg,
            longitude_deg: target.longitude_deg,
        }));
        obs.pressure_altitude_ft = target.pressure_altitude_ft;
        obs.velocity = velocity;
        obs.callsign = target.callsign.as_deref().and_then(sanitize_callsign);
        obs.emitter_category = target.emitter_category;
        obs.air_ground = Some(if target.airborne {
            AirGroundState::Airborne
        } else {
            AirGroundState::Ground
        });
        if target.traffic_alert {
            self.source_ledger.record_alert(key, now_us);
        }
        self.ingest_observation(obs)
    }

    /// Ingests one GDL-90 `0x14` traffic participant report at monotonic `now_ms`.
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Surveillance`] if coordinates or velocities are malformed.
    pub fn ingest_gdl90_target(
        &mut self,
        report: &Gdl90ParticipantReport,
        now_ms: u64,
    ) -> Result<(), FlightDeckError> {
        self.ingest_participant_target(
            report,
            HARDWARE_GDL90_SOURCE_ID,
            DeliveryPath::LocalReceiver,
            now_ms,
        )
    }

    /// Ingests one external simulator (`X-Plane` / `MSFS` `:49002`) traffic target at `now_ms`.
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Surveillance`] if coordinates or velocities are malformed.
    pub fn ingest_external_sim_target(
        &mut self,
        report: &Gdl90ParticipantReport,
        now_ms: u64,
    ) -> Result<(), FlightDeckError> {
        self.ingest_participant_target(
            report,
            EXTERNAL_SIM_UDP_SOURCE_ID,
            DeliveryPath::Simulator,
            now_ms,
        )
    }

    fn ingest_participant_target(
        &mut self,
        report: &Gdl90ParticipantReport,
        source_id: u32,
        delivery: DeliveryPath,
        now_ms: u64,
    ) -> Result<(), FlightDeckError> {
        let now_us = now_ms.saturating_mul(1_000);
        let (key, obs) = build_participant_observation(report, source_id, delivery, now_us);
        if report.traffic_alert {
            self.source_ledger.record_alert(key, now_us);
        }
        self.ingest_observation(obs)
    }

    /// Ingests a normalized [`TrafficObservation`] directly into [`SurveillanceEngine`].
    ///
    /// # Errors
    ///
    /// Returns [`FlightDeckError::Surveillance`] if rejected by [`SurveillanceEngine`].
    pub fn ingest_observation(&mut self, obs: TrafficObservation) -> Result<(), FlightDeckError> {
        let key = obs.key;
        let delivery = obs.source.delivery;
        let received_us = obs.time.received_at_micros;
        self.engine
            .ingest(obs, |_| {})
            .map(|_| {
                self.source_ledger.record(key, delivery, received_us);
            })
            .map_err(|e| FlightDeckError::Surveillance {
                reason: e.to_string(),
            })
    }

    /// Advances track aging, projects 2D/3D display targets, deduplicates cross-source ghost tracks,
    /// and builds the conformal HUD [`TargetPicture`] on `WGS-84` Earth using default phase context.
    #[must_use]
    pub fn snapshot(
        &mut self,
        ownship: &OwnshipState,
        extra_identities: &[OwnshipIdentity],
        fallback_earth_anchor: Option<(f64, f64, f64)>,
        planet: &PlanetaryReference,
        designated_track_id: Option<u64>,
        now_ms: u64,
    ) -> (Vec<TrafficDisplayTarget>, TargetPicture) {
        self.snapshot_with_context(
            ownship,
            extra_identities,
            fallback_earth_anchor,
            planet,
            designated_track_id,
            None,
            &TrafficContext::default(),
            now_ms,
        )
    }

    /// Advances track aging, classifies ownship operational phase and per-target display tiers,
    /// and returns projected display targets + HUD [`TargetPicture`].
    #[allow(clippy::too_many_arguments)]
    #[must_use]
    pub fn snapshot_with_context(
        &mut self,
        ownship: &OwnshipState,
        extra_identities: &[OwnshipIdentity],
        fallback_earth_anchor: Option<(f64, f64, f64)>,
        planet: &PlanetaryReference,
        designated_track_id: Option<u64>,
        agl_ft: Option<f64>,
        ctx: &TrafficContext,
        now_ms: u64,
    ) -> (Vec<TrafficDisplayTarget>, TargetPicture) {
        if !planet.is_earth_wgs84() {
            self.last_counts = SurveillanceSourceCounts::default();
            return (Vec::new(), TargetPicture::default());
        }
        let now_us = now_ms.saturating_mul(1_000);
        let _adv = self.engine.advance_time(now_us, |_| {});
        self.source_ledger.prune(now_us);
        let all_ids = self.prepare_ownship_sync(ownship, extra_identities);
        let (own_world, own_vel_ned, has_live_own_gnss) =
            build_ownship_reference(ownship, fallback_earth_anchor, planet);
        let own_phase = phase::classify_ownship_phase(ownship, agl_ft, ctx.destination_runway.as_ref());
        let mut counts = SurveillanceSourceCounts {
            ownship_phase: own_phase,
            ..SurveillanceSourceCounts::default()
        };
        let raw_candidates = self.collect_projected_candidates(
            &own_world,
            &all_ids,
            has_live_own_gnss,
            now_us,
            &mut counts,
        );
        let mut survivors =
            deduplicate_candidates(raw_candidates, &mut self.source_ledger, now_us, &mut counts);
        counts.visible_tracks = projection::apply_phase_tiering(&mut survivors, own_phase, ctx);
        let (display_targets, picture) =
            build_hud_and_display_lists(survivors, &own_vel_ned, has_live_own_gnss, designated_track_id);
        self.last_counts = counts;
        (display_targets, picture)
    }

    fn prepare_ownship_sync(
        &mut self,
        ownship: &OwnshipState,
        extra_identities: &[OwnshipIdentity],
    ) -> Vec<OwnshipIdentity> {
        let mut all_ids: Vec<OwnshipIdentity> = extra_identities.to_vec();
        if let Some(own_id) = &ownship.identity {
            all_ids.push(own_id.clone());
        }
        self.sync_ownship_identities(if self.omit_ownship_adsb { &all_ids } else { &[] });
        all_ids
    }

    fn collect_projected_candidates(
        &self,
        own_world: &world::traffic::Ownship,
        all_ids: &[OwnshipIdentity],
        has_live_own_gnss: bool,
        now_us: u64,
        counts: &mut SurveillanceSourceCounts,
    ) -> Vec<ProjectedCandidate> {
        let mut out = Vec::with_capacity(self.engine.track_count());
        for handle in self.engine.snapshots() {
            let track = handle.snapshot();
            let rel = match projection::resolve_relative(own_world, track, now_us) {
                Ok(rel) => rel,
                Err(TrafficRefusal::OwnshipShadow { .. }) => {
                    accumulate_counts(counts, track, true);
                    continue;
                }
                Err(_) => continue,
            };
            let is_shadow = is_ownship_track(track, &rel, all_ids, has_live_own_gnss);
            accumulate_counts(counts, track, is_shadow && self.omit_ownship_adsb);
            if self.omit_ownship_adsb && is_shadow {
                continue;
            }
            let mask = self.source_ledger.active_mask(track, now_us);
            let alert = self.source_ledger.has_active_alert(track, now_us);
            let target = build_display_target(track, &rel, is_shadow, mask, alert);
            out.push(ProjectedCandidate {
                has_explicit_callsign: track.callsign.is_some(),
                has_altitude: track.pressure_altitude_ft.is_some() || track.geometric_altitude_ft.is_some(),
                has_velocity: track.velocity.is_some_and(|v| v.value.ground_speed_kt.is_some()),
                snapshot: track.clone(),
                target,
            });
        }
        out
    }
}
