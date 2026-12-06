//! X-Plane & MSFS bridge UDP (`:49002` ForeFlight-compatible `XGPS` / `XATT` / `XTRA` /
//! `XTRAFFIC`) decoder.
//!
//! X-Plane 11/12 natively broadcasts `XGPS`, `XATT`, and `XTRA` datagrams over LAN UDP `:49002`
//! without third-party plugins, and MSFS / P3D / DCS EFB bridges (Flight Events, `fs2ff`,
//! SimBridge) emit `XGPS` / `XATT` / `XTRAFFIC` alongside or instead of GDL-90 (`:4000`).

use crate::gdl90::Gdl90ParticipantReport;
use crate::telemetry::{FEET_TO_METRES, OwnshipState, TelemetryGroup};
use world::surveillance::{AddressNamespace, EmitterCategory};

/// Standard X-Plane / ForeFlight LAN UDP listener port (`XGPS` / `XATT` / `XTRA`).
pub const XPLANE_FOREFLIGHT_UDP_PORT: u16 = 49_002;

const MPS_TO_KNOTS: f64 = 1.943_844_492_440_604_8;

/// Decoded `XGPS<Sim>,<lon>,<lat>,<alt_m>,<track_deg>,<gs_mps>` ownship GNSS report.
#[derive(Clone, Debug, PartialEq)]
pub struct XPlaneGpsReport {
    /// Source simulator identifier stripped of prefix (e.g. `"X-Plane 12"`, `"MSFS"`).
    pub sim_name: String,
    /// WGS-84 longitude in degrees (`-180..=180`).
    pub longitude_deg: f64,
    /// WGS-84 latitude in degrees (`-90..=90`).
    pub latitude_deg: f64,
    /// Altitude above MSL in metres.
    pub altitude_msl_m: f64,
    /// Ground track true in degrees `[0, 360)`.
    pub track_true_deg: f64,
    /// Ground speed in knots.
    pub ground_speed_kt: f64,
}

/// Decoded `XATT<Sim>,<hdg_deg>,<pitch_deg>,<roll_deg>` ownship AHRS attitude report.
#[derive(Clone, Debug, PartialEq)]
pub struct XPlaneAttitudeReport {
    /// Source simulator identifier stripped of prefix.
    pub sim_name: String,
    /// True heading in degrees `[0, 360)`.
    pub true_heading_deg: f64,
    /// Nose-up pitch in degrees (`-90..=90`).
    pub pitch_deg: f64,
    /// Right-wing-down roll in degrees (`-180..=180`).
    pub roll_deg: f64,
}

/// Decoded `XTRA` / `XTRAFFIC<Sim>,<id>,<lat>,<lon>,<alt_ft>,<vs_fpm>,<airborne>,<hdg>,<spd>[,<cs>]`
/// traffic report.
#[derive(Clone, Debug, PartialEq)]
pub struct XPlaneTrafficReport {
    /// Source simulator identifier stripped of prefix.
    pub sim_name: String,
    /// Normalized traffic participant compatible with `TrafficCoordinator`.
    pub participant: Gdl90ParticipantReport,
}

/// One decoded message from a ForeFlight-compatible external simulator UDP datagram.
#[derive(Clone, Debug, PartialEq)]
pub enum XPlaneUdpMessage {
    /// Ownship GNSS position, MSL altitude, track, and groundspeed (`XGPS`).
    Gps(XPlaneGpsReport),
    /// Ownship attitude heading, pitch, and roll (`XATT`).
    Attitude(XPlaneAttitudeReport),
    /// Ambient traffic target (`XTRA`).
    Traffic(XPlaneTrafficReport),
}

/// Parses one raw UDP datagram (single or newline-batched `XGPS` / `XATT` / `XTRA` lines).
#[must_use]
pub fn parse_xplane_udp_datagram(bytes: &[u8]) -> Vec<XPlaneUdpMessage> {
    let trimmed_bytes = match bytes.iter().position(|&b| b == 0) {
        Some(nul) => bytes.get(..nul).unwrap_or(bytes),
        None => bytes,
    };
    let Ok(text) = core::str::from_utf8(trimmed_bytes) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("XGPS") {
            if let Some(msg) = parse_xgps_line(rest) {
                out.push(XPlaneUdpMessage::Gps(msg));
            }
        } else if let Some(rest) = line.strip_prefix("XATT") {
            if let Some(msg) = parse_xatt_line(rest) {
                out.push(XPlaneUdpMessage::Attitude(msg));
            }
        } else if let Some(rest) = line
            .strip_prefix("XTRAFFIC")
            .or_else(|| line.strip_prefix("XTRA"))
            && let Some(msg) = parse_xtra_line(rest)
        {
            out.push(XPlaneUdpMessage::Traffic(msg));
        }
    }
    out
}

/// Applies one decoded [`XPlaneUdpMessage`] to `ownship` at `now_ms`, returning a traffic
/// participant report on `XTRA`.
pub fn apply_xplane_message(
    ownship: &mut OwnshipState,
    msg: &XPlaneUdpMessage,
    now_ms: u64,
) -> Option<Gdl90ParticipantReport> {
    match msg {
        XPlaneUdpMessage::Gps(gps) => {
            ownship.latitude_deg = Some(gps.latitude_deg);
            ownship.longitude_deg = Some(gps.longitude_deg);
            ownship.gnss_altitude_m = Some(gps.altitude_msl_m);
            ownship.pressure_altitude_ft = Some(gps.altitude_msl_m / FEET_TO_METRES);
            ownship.gnss_valid = true;
            ownship.ground_track_true_deg = Some(gps.track_true_deg);
            ownship.ground_speed_kt = Some(gps.ground_speed_kt);
            ownship.ground_vector_valid = true;
            ownship.clock.mark(TelemetryGroup::Position, now_ms);
            ownship.clock.mark(TelemetryGroup::PressureAltitude, now_ms);
            ownship.clock.mark(TelemetryGroup::GroundVector, now_ms);
            None
        }
        XPlaneUdpMessage::Attitude(att) => {
            ownship.true_heading_deg = Some(att.true_heading_deg);
            ownship.magnetic_heading_deg = None;
            ownship.pitch_deg = Some(att.pitch_deg);
            ownship.roll_deg = Some(att.roll_deg);
            ownship.clock.mark(TelemetryGroup::Attitude, now_ms);
            None
        }
        XPlaneUdpMessage::Traffic(tr) => Some(tr.participant.clone()),
    }
}

fn clean_sim_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        "External Sim".to_owned()
    } else {
        trimmed.chars().take(40).collect()
    }
}

fn normalize_deg_360(deg: f64) -> f64 {
    deg.rem_euclid(360.0)
}

fn parse_f64_field(parts: &[&str], idx: usize) -> Option<f64> {
    let val = parts.get(idx)?.trim().parse::<f64>().ok()?;
    val.is_finite().then_some(val)
}

fn parse_xgps_line(rest: &str) -> Option<XPlaneGpsReport> {
    let parts: Vec<&str> = rest.split(',').collect();
    if parts.len() < 6 {
        return None;
    }
    let sim_name = clean_sim_name(parts.first().copied().unwrap_or(""));
    let lon = parse_f64_field(&parts, 1)?;
    let lat = parse_f64_field(&parts, 2)?;
    let alt_m = parse_f64_field(&parts, 3)?;
    let trk = parse_f64_field(&parts, 4)?;
    let gs_mps = parse_f64_field(&parts, 5)?;
    if !(-180.0..=180.0).contains(&lon) || !(-90.0..=90.0).contains(&lat) || gs_mps < -5.0 {
        return None;
    }
    Some(XPlaneGpsReport {
        sim_name,
        longitude_deg: lon,
        latitude_deg: lat,
        altitude_msl_m: alt_m,
        track_true_deg: normalize_deg_360(trk),
        ground_speed_kt: gs_mps.max(0.0) * MPS_TO_KNOTS,
    })
}

fn parse_xatt_line(rest: &str) -> Option<XPlaneAttitudeReport> {
    let parts: Vec<&str> = rest.split(',').collect();
    if parts.len() < 4 {
        return None;
    }
    let sim_name = clean_sim_name(parts.first().copied().unwrap_or(""));
    let hdg = parse_f64_field(&parts, 1)?;
    let pitch = parse_f64_field(&parts, 2)?;
    let roll = parse_f64_field(&parts, 3)?;
    if !(-90.0..=90.0).contains(&pitch) || !(-180.0..=180.0).contains(&roll) {
        return None;
    }
    Some(XPlaneAttitudeReport {
        sim_name,
        true_heading_deg: normalize_deg_360(hdg),
        pitch_deg: pitch,
        roll_deg: roll,
    })
}

fn parse_xtra_line(rest: &str) -> Option<XPlaneTrafficReport> {
    let parts: Vec<&str> = rest.split(',').collect();
    if parts.len() < 9 {
        return None;
    }
    let sim_name = clean_sim_name(parts.first().copied().unwrap_or(""));
    let raw_id = parts.get(1)?.trim();
    let lat = parse_f64_field(&parts, 2)?;
    let lon = parse_f64_field(&parts, 3)?;
    let alt_ft = parse_f64_field(&parts, 4)?;
    let vs_fpm = parse_f64_field(&parts, 5)?;
    let airborne_flag = parts.get(6)?.trim();
    let hdg = parse_f64_field(&parts, 7)?;
    let speed_kt = parse_f64_field(&parts, 8)?;
    if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) || speed_kt < 0.0 {
        return None;
    }
    let callsign = parts
        .get(9)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(8).collect::<String>());
    let (namespace, address) = resolve_traffic_address(raw_id, callsign.as_deref(), &sim_name);
    let airborne = !matches!(airborne_flag, "0" | "false" | "FALSE");
    Some(XPlaneTrafficReport {
        sim_name,
        participant: Gdl90ParticipantReport {
            namespace,
            address,
            latitude_deg: lat,
            longitude_deg: lon,
            pressure_altitude_ft: Some(alt_ft.round().clamp(-2_000.0, 99_900.0) as i32),
            track_or_heading_deg: Some(normalize_deg_360(hdg)),
            horizontal_speed_kt: Some(speed_kt),
            vertical_speed_fpm: Some(vs_fpm),
            airborne,
            nic: 8,
            nac_p: 9,
            emitter_category: Some(EmitterCategory::LightAircraft),
            callsign,
            traffic_alert: false,
        },
    })
}

fn resolve_traffic_address(
    raw_id: &str,
    callsign: Option<&str>,
    sim_name: &str,
) -> (AddressNamespace, u32) {
    let trimmed = raw_id.trim();
    let hex_cand = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"));
    if let Some(hex) = hex_cand
        && let Ok(val) = u32::from_str_radix(hex, 16)
        && val != 0
    {
        return (AddressNamespace::Icao, val & 0x00FF_FFFF);
    }
    if let Ok(val) = trimmed.parse::<u32>()
        && val != 0
    {
        return (AddressNamespace::Icao, val & 0x00FF_FFFF);
    }
    let seed = callsign.unwrap_or(trimmed);
    let mut hash = 0x811c_9dc5_u32;
    for &b in sim_name.as_bytes().iter().chain(seed.as_bytes()) {
        hash ^= u32::from(b);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    let addr = (hash & 0x00FF_FFFF).max(1);
    (AddressNamespace::AdsbNonIcao, addr)
}
