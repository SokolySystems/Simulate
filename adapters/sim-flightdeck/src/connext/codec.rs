//! Connext record-frame wire encoders, event-to-ownship state reducer, and TSV capture parser.

use super::{CONTROL_HEADER, CONTROL_KIND, ConnextEvent, DATA_HEADER, DATA_KIND, MARKER};
use crate::connext::nmea::ConnextTrafficTarget;
use crate::error::FlightDeckError;
use crate::telemetry::{OwnshipState, TelemetryGroup};

/// Timed capture row parsed from `.tsv` (`time_ms\tdirection\trecords_hex`).
#[derive(Clone, Debug)]
pub struct ReplayRow {
    /// Relative timestamp in milliseconds.
    pub time_ms: u64,
    /// Raw inner-record bytes emitted from device to controller.
    pub bytes: Vec<u8>,
}

pub(super) fn parse_device_fields(body: &[u8]) -> Vec<String> {
    let mut rem = body.get(2..).unwrap_or(&[]);
    let mut fields = Vec::new();
    while fields.len() < 4 {
        let Some(nul_pos) = rem.iter().position(|&b| b == 0) else {
            break;
        };
        if let Some(slice) = rem.get(..nul_pos)
            && let Ok(s) = core::str::from_utf8(slice)
        {
            fields.push(s.to_owned());
        }
        rem = rem.get(nul_pos.saturating_add(1)..).unwrap_or(&[]);
    }
    fields
}

/// Applies a [`ConnextEvent`] to `ownship` at `now_ms`, returning any ADS-B traffic targets.
pub fn apply_connext_event(
    ownship: &mut OwnshipState,
    event: &ConnextEvent,
    now_ms: u64,
) -> Vec<ConnextTrafficTarget> {
    match event {
        ConnextEvent::Position(fix) => {
            ownship.latitude_deg = Some(fix.latitude_deg);
            ownship.longitude_deg = Some(fix.longitude_deg);
            if fix.altitude_m.is_some() {
                ownship.gnss_altitude_m = fix.altitude_m;
            }
            if fix.satellites.is_some() {
                ownship.satellites = fix.satellites;
            }
            ownship.gnss_valid = fix.fix_valid;
            if fix.fix_valid {
                ownship.clock.mark(TelemetryGroup::Position, now_ms);
            }
        }
        ConnextEvent::GroundVector(vec) => {
            ownship.ground_track_true_deg = Some(vec.track_true_deg);
            ownship.ground_speed_kt = Some(vec.speed_kt);
            if vec.magnetic_variation_deg_east.is_some() {
                ownship.magnetic_variation_deg_east = vec.magnetic_variation_deg_east;
            }
            ownship.ground_vector_valid = vec.fix_valid;
            if vec.fix_valid {
                ownship.clock.mark(TelemetryGroup::GroundVector, now_ms);
            }
        }
        ConnextEvent::Attitude(att) => {
            ownship.raw_ahrs_axes_456 = Some(att.raw_axes_456);
            if let (Some(hdg), Some(pitch), Some(roll)) =
                (att.magnetic_heading_deg, att.pitch_deg, att.roll_deg)
            {
                ownship.magnetic_heading_deg = Some(hdg);
                ownship.pitch_deg = Some(pitch);
                ownship.roll_deg = Some(roll);
                ownship.clock.mark(TelemetryGroup::Attitude, now_ms);
            }
        }
        ConnextEvent::PressureAltitudeFeet(feet) => {
            ownship.pressure_altitude_ft = Some(*feet);
            ownship.clock.mark(TelemetryGroup::PressureAltitude, now_ms);
        }
        ConnextEvent::Traffic {
            ownship: id,
            targets,
        } => {
            if let Some(ident) = id {
                ownship.identity = Some(ident.clone());
            }
            return targets.clone();
        }
        ConnextEvent::Route(wps) => ownship.route.waypoints.clone_from(wps),
        ConnextEvent::ActiveLeg(wps) => {
            if let (Some(from), Some(to)) = (wps.first(), wps.get(1)) {
                ownship.route.active_leg = Some((from.clone(), to.clone()));
            }
        }
        ConnextEvent::DeviceInfo(_) | ConnextEvent::Control(_) => {}
    }
    if ownship
        .clock
        .age_ms(TelemetryGroup::Airspeed, now_ms)
        .is_none_or(|age| age > 3_000.0)
    {
        ownship.indicated_airspeed_kt = None;
    }
    if ownship
        .clock
        .age_ms(TelemetryGroup::VerticalSpeed, now_ms)
        .is_none_or(|age| age > 3_000.0)
    {
        ownship.vertical_speed_fpm = None;
    }
    Vec::new()
}

/// Encodes one Connext addressed data record.
#[must_use]
pub fn encode_data_record(
    kind_wire: u8,
    source: u8,
    service: u8,
    subtype: u16,
    body: &[u8],
) -> Vec<u8> {
    let total = DATA_HEADER.saturating_add(body.len());
    let mut out = Vec::with_capacity(total);
    out.push(MARKER);
    out.extend_from_slice(&(total as u16).to_le_bytes());
    out.push(kind_wire);
    out.push(source);
    out.push(service);
    out.extend_from_slice(&subtype.to_le_bytes());
    out.extend_from_slice(body);
    out
}

/// Encodes one Connext control record (`0x02`).
#[must_use]
pub fn encode_control_record(body: &[u8]) -> Vec<u8> {
    let total = CONTROL_HEADER.saturating_add(body.len());
    let mut out = Vec::with_capacity(total);
    out.push(MARKER);
    out.extend_from_slice(&(total as u16).to_le_bytes());
    out.push(CONTROL_KIND);
    out.extend_from_slice(body);
    out
}

/// Encodes a confirmed Flight Stream AHRS `0x21` record (`0x103f6403`).
#[must_use]
pub fn encode_ahrs_record(mag_heading_deg: f64, pitch_deg: f64, roll_deg: f64) -> Vec<u8> {
    let scale = 32_768.0 / 180.0;
    let wrapped = if mag_heading_deg >= 180.0 {
        mag_heading_deg - 360.0
    } else {
        mag_heading_deg
    };
    let hdg_cnt = (wrapped * scale).round().clamp(-32_768.0, 32_767.0) as i16;
    let pitch_cnt = (pitch_deg * scale).round().clamp(-32_768.0, 32_767.0) as i16;
    let roll_cnt = (roll_deg * scale).round().clamp(-32_768.0, 32_767.0) as i16;
    let mut body = Vec::with_capacity(16);
    body.extend_from_slice(&0x103f_6403u32.to_le_bytes());
    body.extend_from_slice(&hdg_cnt.to_le_bytes());
    body.extend_from_slice(&pitch_cnt.to_le_bytes());
    body.extend_from_slice(&roll_cnt.to_le_bytes());
    body.extend_from_slice(&0i16.to_le_bytes());
    body.extend_from_slice(&0i16.to_le_bytes());
    body.extend_from_slice(&0i16.to_le_bytes());
    encode_data_record(DATA_KIND, 0, 0x21, 0, &body)
}

/// Parses `device_to_controller` rows from a `real-session.tsv` capture text.
///
/// # Errors
///
/// Returns [`FlightDeckError::ConnextRecord`] if a row contains malformed hexadecimal bytes.
pub fn parse_capture_tsv(tsv: &str) -> Result<Vec<ReplayRow>, FlightDeckError> {
    let mut rows = Vec::new();
    for line in tsv.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split('\t');
        let (Some(time_str), Some(direction), Some(hex_str)) =
            (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        if direction != "device_to_controller" {
            continue;
        }
        let time_ms: u64 = time_str
            .parse()
            .map_err(|_| FlightDeckError::ConnextRecord {
                reason: format!("invalid timestamp {time_str}"),
            })?;
        rows.push(ReplayRow {
            time_ms,
            bytes: decode_hex(hex_str)?,
        });
    }
    Ok(rows)
}

pub(crate) fn decode_hex(hex: &str) -> Result<Vec<u8>, FlightDeckError> {
    if !hex.len().is_multiple_of(2) {
        return Err(FlightDeckError::ConnextRecord {
            reason: "odd hex length".to_owned(),
        });
    }
    let mut out = Vec::with_capacity(hex.len() / 2);
    let mut idx = 0usize;
    while let Some(pair) = hex.get(idx..idx.saturating_add(2)) {
        let byte = u8::from_str_radix(pair, 16).map_err(|_| FlightDeckError::ConnextRecord {
            reason: format!("invalid hex byte {pair}"),
        })?;
        out.push(byte);
        idx = idx.saturating_add(2);
    }
    Ok(out)
}
