//! Ownship Mode-S 24-bit ICAO address resolution (`Panel`, `GDL-90`, 6-hex, and deterministic
//! FAA US N-number tail calculation) plus ownship shadow matching and per-source track accounting.

use super::SurveillanceSourceCounts;
use super::projection::ProjectedRelative;
use crate::telemetry::{FEET_TO_METRES, OwnshipIdentity};
use world::surveillance::{AddressNamespace, DeliveryPath, TrackSnapshot};

/// Valid 24-letter FAA registration suffix alphabet (excludes `'I'` and `'O'`).
const FAA_SUFFIX_LETTERS: &[u8; 24] = b"ABCDEFGHJKLMNPQRSTUVWXYZ";

/// Converts a US civil aircraft tail number (`"N1"`..`"N99999"`) to its deterministic 24-bit
/// ICAO Mode-S address (`0xA00001`..=`0xADF7C7`), matching Garmin `svc 0x30` slot-0 (`N9758H` ->
/// `0xAD99B0`, `N19880` -> `0xA1896C`).
#[must_use]
pub fn us_n_number_to_icao24(tail: &str) -> Option<u32> {
    let bytes = tail.trim().as_bytes();
    if bytes.len() < 2 || bytes.len() > 6 || !bytes.first()?.eq_ignore_ascii_case(&b'N') {
        return None;
    }
    let rest = bytes.get(1..)?;
    let d0_ch = *rest.first()?;
    if !d0_ch.is_ascii_digit() || d0_ch == b'0' {
        return None;
    }
    let (digits, ndig) = parse_leading_digits(rest)?;
    let suffix = rest.get(ndig..)?;
    let (suf_idx, suf_offset) = compute_suffix_offset(ndig, suffix)?;

    let d0 = digits.first().copied().unwrap_or(1);
    let mut code = 0xA0_0001u32.saturating_add(d0.saturating_sub(1) * 101_711);
    if ndig == 1 {
        return Some(code.saturating_add(suf_offset));
    }
    code = code
        .saturating_add(601)
        .saturating_add(digits.get(1).copied().unwrap_or(0) * 10_111);
    if ndig == 2 {
        return Some(code.saturating_add(suf_offset));
    }
    code = code
        .saturating_add(601)
        .saturating_add(digits.get(2).copied().unwrap_or(0) * 951);
    if ndig == 3 {
        return Some(code.saturating_add(suf_offset));
    }
    code = code
        .saturating_add(601)
        .saturating_add(digits.get(3).copied().unwrap_or(0) * 35);
    if ndig == 4 {
        return Some(if suffix.is_empty() {
            code
        } else {
            code.saturating_add(1)
                .saturating_add(suf_idx.first().copied().unwrap_or(0))
        });
    }
    Some(
        code.saturating_add(25)
            .saturating_add(digits.get(4).copied().unwrap_or(0)),
    )
}

fn parse_leading_digits(rest: &[u8]) -> Option<([u32; 5], usize)> {
    let mut digits = [0u32; 5];
    let mut ndig = 0usize;
    for &b in rest {
        if b.is_ascii_digit() {
            *digits.get_mut(ndig)? = u32::from(b - b'0');
            ndig = ndig.wrapping_add(1);
        } else {
            break;
        }
    }
    (1..=5).contains(&ndig).then_some((digits, ndig))
}

fn compute_suffix_offset(ndig: usize, suffix: &[u8]) -> Option<([u32; 2], u32)> {
    if suffix.len() > 2 || (ndig >= 4 && suffix.len() > 1) || (ndig == 5 && !suffix.is_empty()) {
        return None;
    }
    let mut suf_idx = [0u32; 2];
    for (pos, &ch) in suffix.iter().enumerate() {
        let up = ch.to_ascii_uppercase();
        let idx = FAA_SUFFIX_LETTERS.iter().position(|&c| c == up)?;
        *suf_idx.get_mut(pos)? = idx as u32;
    }
    let offset = match suffix.len() {
        0 => 0,
        1 => 1u32.saturating_add(suf_idx.first().copied().unwrap_or(0) * 25),
        _ => 1u32
            .saturating_add(suf_idx.first().copied().unwrap_or(0) * 25)
            .saturating_add(1)
            .saturating_add(suf_idx.get(1).copied().unwrap_or(0)),
    };
    Some((suf_idx, offset))
}

/// Parses a 6-character hexadecimal Mode-S ICAO24 address (`"AD99B0"`, `"0xAD99B0"`, `"#ad99b0"`).
#[must_use]
pub fn parse_icao24_hex(raw: &str) -> Option<u32> {
    let trimmed = raw.trim();
    let hex = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .or_else(|| trimmed.strip_prefix('#'))
        .unwrap_or(trimmed);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let val = u32::from_str_radix(hex, 16).ok()?;
    (val > 0 && val <= 0x00FF_FFFF).then_some(val)
}

/// Parses either a 6-hex ICAO24 code (`"AD99B0"`) or a US N-number (`"N9758H"`) into `(Option<u32>, Option<String>)`.
#[must_use]
pub fn resolve_ownship_query(query: &str) -> (Option<u32>, Option<String>) {
    let cleaned = query.trim().to_ascii_uppercase();
    if cleaned.is_empty() {
        return (None, None);
    }
    if let Some(code) = parse_icao24_hex(&cleaned) {
        return (Some(code), None);
    }
    if let Some(code) = us_n_number_to_icao24(&cleaned) {
        return (Some(code), Some(cleaned));
    }
    let valid_cs: String = cleaned
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(8)
        .collect();
    (None, (!valid_cs.is_empty()).then_some(valid_cs))
}

pub(super) fn is_ownship_track(
    track: &TrackSnapshot,
    rel: &ProjectedRelative,
    own_ids: &[OwnshipIdentity],
    has_live_own_gnss: bool,
) -> bool {
    if track.ownship_shadow {
        return true;
    }
    let track_addr = track.key.address & 0x00FF_FFFF;
    for id in own_ids {
        let id_addr = id.mode_s_code & 0x00FF_FFFF;
        if id_addr != 0 && track_addr == id_addr {
            return true;
        }
        if let Some(own_cs) = id.callsign.as_deref() {
            if let Some(derived) = us_n_number_to_icao24(own_cs)
                && track_addr == derived
            {
                return true;
            }
            if !own_cs.is_empty()
                && track
                    .callsign
                    .as_ref()
                    .is_some_and(|c| c.value.text.eq_ignore_ascii_case(own_cs.trim()))
            {
                return true;
            }
        }
    }
    if has_live_own_gnss {
        let abs_alt_ft = rel
            .above_ownship_m
            .map_or(9_999.0, |m| (m / FEET_TO_METRES).abs());
        if !own_ids.is_empty() && rel.horizontal_range_m < 65.0 && abs_alt_ft < 150.0 {
            return true;
        }
        // Suppress FAA TIS-B / anonymous / MLAT non-ICAO self-reflections shadowing ownship.
        if track.key.namespace != AddressNamespace::Icao
            && rel.horizontal_range_m < 220.0
            && abs_alt_ft < 200.0
        {
            return true;
        }
    }
    false
}

pub(super) fn accumulate_counts(
    counts: &mut SurveillanceSourceCounts,
    track: &TrackSnapshot,
    omitted: bool,
) {
    counts.total_tracks = counts.total_tracks.wrapping_add(1);
    if omitted {
        counts.omitted_ownship_tracks = counts.omitted_ownship_tracks.wrapping_add(1);
        return;
    }
    match track
        .position
        .as_ref()
        .map_or(DeliveryPath::Unspecified, |p| p.provenance.source.delivery)
    {
        DeliveryPath::InstalledAvionics => {
            counts.panel_tracks = counts.panel_tracks.wrapping_add(1)
        }
        DeliveryPath::LocalReceiver => {
            counts.hardware_adsb_tracks = counts.hardware_adsb_tracks.wrapping_add(1);
        }
        DeliveryPath::NetworkProvider => {
            counts.internet_adsb_tracks = counts.internet_adsb_tracks.wrapping_add(1);
        }
        DeliveryPath::Simulator | DeliveryPath::Replay => {
            counts.simulated_tracks = counts.simulated_tracks.wrapping_add(1);
        }
        _ => {}
    }
}

pub(super) fn tuned_engine_config() -> world::surveillance::EngineConfig {
    let mut cfg = world::surveillance::EngineConfig::default();
    cfg.correlation.associate_after = 2;
    cfg.correlation.max_position_separation_m = 650.0;
    cfg.correlation.max_altitude_difference_ft = 250;
    cfg.freshness.position_fresh_micros = 45_000_000;
    cfg.freshness.velocity_fresh_micros = 45_000_000;
    cfg.freshness.coast_after_micros = 30_000_000;
    cfg.freshness.remove_after_micros = 75_000_000;
    cfg.freshness.extrapolate_max_micros = 30_000_000;
    cfg.freshness.extrapolate_max_distance_m = 8_000;
    cfg
}

pub(super) fn build_participant_observation(
    report: &crate::gdl90::Gdl90ParticipantReport,
    source_id: u32,
    delivery: DeliveryPath,
    now_us: u64,
) -> (
    world::surveillance::TrackKey,
    world::surveillance::TrafficObservation,
) {
    use world::surveillance::{
        AirGroundState, Band, FieldQuality, ObservationOrigin, ObservationTime,
        PositionObservation, SourceRef, TimeBasis, TrafficObservation, Wgs84Position,
    };
    let key = world::surveillance::TrackKey::new(report.namespace, report.address);
    let origin = if report.namespace == AddressNamespace::TisbTrackFile {
        ObservationOrigin::Tisb {
            band: Band::Adsb1090,
        }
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
        SourceRef::new(source_id, 0, delivery),
        origin,
        key,
    );
    obs.position = Some(PositionObservation::Decoded(Wgs84Position {
        latitude_deg: report.latitude_deg,
        longitude_deg: report.longitude_deg,
    }));
    obs.pressure_altitude_ft = report.pressure_altitude_ft;
    obs.velocity = super::projection::build_gdl90_velocity(report);
    obs.callsign = report
        .callsign
        .as_deref()
        .and_then(super::projection::sanitize_callsign);
    obs.emitter_category = report.emitter_category;
    obs.air_ground = Some(if report.airborne {
        AirGroundState::Airborne
    } else {
        AirGroundState::Ground
    });
    obs.quality = FieldQuality::new(
        (report.nic <= 11).then_some(report.nic),
        (report.nac_p <= 11).then_some(report.nac_p),
        None,
        None,
    );
    (key, obs)
}
