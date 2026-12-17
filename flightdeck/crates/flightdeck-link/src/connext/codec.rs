//! Connext record-frame wire encoders, event-to-ownship state reducer, and TSV capture parser.

#[cfg(test)]
use super::ReplayRow;
use super::auth::encode_fpl_filetype_negotiation;
use super::plan::decode_fpn_route;
use super::{CONTROL_HEADER, CONTROL_KIND, ConnextEvent, DATA_HEADER, DATA_KIND, MARKER};
use crate::connext::nmea::ConnextTrafficTarget;
use crate::error::FlightDeckError;
use crate::telemetry::{OwnshipState, TelemetryGroup};

/// Live packet, CXP, and flight-plan diagnostic counters tracked by [`super::ConnextIngestor`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnextDiagnostics {
    /// Total inner records decoded since creation or last reset.
    pub decoded_records: u64,
    /// Full `FPN/RP` route messages received from `svc 0x50, src 0x02`.
    pub route_rx_count: u64,
    /// Active-leg / Direct-To `FPN/RP` messages received from `svc 0x50, src 0x10`.
    pub active_leg_rx_count: u64,
    /// Outbound `FPN/RI` flight-plan writes encoded toward the panel.
    pub route_tx_count: u64,
    /// NMEA (`svc 0x20`) records decoded.
    pub nmea_rx_count: u64,
    /// AHRS (`svc 0x21`) records decoded.
    pub ahrs_rx_count: u64,
    /// ADS-B traffic (`svc 0x30`) records decoded.
    pub traffic_rx_count: u64,
    /// Latest `svc 0x21` AHRS header word (`0x103F6403` when aligned).
    pub last_ahrs_format: u32,
    /// Truncated last raw `FPN/RP` string received from `svc 0x50, src 0x02`.
    pub last_fpn_raw: String,
    /// Truncated last raw `FPN/RI` string transmitted toward `svc 0x50, src 0x01`.
    pub last_tx_fpn_raw: String,
}

impl ConnextDiagnostics {
    /// Creates zeroed diagnostic counters.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            decoded_records: 0,
            route_rx_count: 0,
            active_leg_rx_count: 0,
            route_tx_count: 0,
            nmea_rx_count: 0,
            ahrs_rx_count: 0,
            traffic_rx_count: 0,
            last_ahrs_format: 0,
            last_fpn_raw: String::new(),
            last_tx_fpn_raw: String::new(),
        }
    }

    /// Zeroes all per-connection counters and raw strings cleanly on reconnect.
    pub fn reset(&mut self) {
        self.decoded_records = 0;
        self.route_rx_count = 0;
        self.active_leg_rx_count = 0;
        self.route_tx_count = 0;
        self.nmea_rx_count = 0;
        self.ahrs_rx_count = 0;
        self.traffic_rx_count = 0;
        self.last_ahrs_format = 0;
        self.last_fpn_raw.clear();
        self.last_tx_fpn_raw.clear();
    }
}

/// Applies a [`ConnextEvent`] to `ownship` at `now_ms`, returning any ADS-B traffic targets.
pub fn apply_connext_event(
    ownship: &mut OwnshipState,
    event: &ConnextEvent,
    now_ms: u64,
) -> Vec<ConnextTrafficTarget> {
    match event {
        ConnextEvent::Position(fix) => apply_position_fix(ownship, fix, now_ms),
        ConnextEvent::GroundVector(vec) => {
            if vec.fix_valid || !ownship.ground_vector_valid {
                ownship.ground_track_true_deg = Some(vec.track_true_deg);
                ownship.ground_speed_kt = Some(vec.speed_kt);
                ownship.ground_vector_valid = vec.fix_valid;
            }
            if vec.magnetic_variation_deg_east.is_some() {
                ownship.magnetic_variation_deg_east = vec.magnetic_variation_deg_east;
            }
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
        ConnextEvent::RouteProcedures {
            departure_tag,
            arrival_tag,
            approach_tag,
        } => {
            ownship.route.departure_tag.clone_from(departure_tag);
            ownship.route.arrival_tag.clone_from(arrival_tag);
            ownship.route.approach_tag.clone_from(approach_tag);
        }
        ConnextEvent::ActiveLeg(wps) => ownship.route.apply_active_leg_waypoints(wps),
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

fn apply_position_fix(
    ownship: &mut OwnshipState,
    fix: &crate::connext::nmea::ConnextPositionFix,
    now_ms: u64,
) {
    let keep_valid = !fix.fix_valid
        && ownship.gnss_valid
        && ownship
            .clock
            .age_ms(TelemetryGroup::Position, now_ms)
            .is_some_and(|a| a <= 2_500.0);
    if !keep_valid {
        ownship.latitude_deg = Some(fix.latitude_deg);
        ownship.longitude_deg = Some(fix.longitude_deg);
        ownship.gnss_valid = fix.fix_valid;
    }
    if fix.reports_altitude {
        ownship.set_geometric_altitude(fix.altitude_m.filter(|_| fix.fix_valid), now_ms);
    } else if !ownship.gnss_valid {
        ownship.set_geometric_altitude(None, now_ms);
    }
    if fix.satellites.is_some() {
        ownship.satellites = fix.satellites;
    }
    if fix.fix_valid {
        ownship.clock.mark(TelemetryGroup::Position, now_ms);
    }
}

pub(super) fn handle_fpl_service_payload(
    stats: &mut ConnextDiagnostics,
    authenticated: bool,
    fpl_negotiation_sent: &mut bool,
    source: u8,
    body: &[u8],
    events: &mut Vec<ConnextEvent>,
    writes: &mut Vec<Vec<u8>>,
) {
    if source == 0x00 {
        if authenticated && !*fpl_negotiation_sent {
            writes.push(encode_fpl_filetype_negotiation());
            *fpl_negotiation_sent = true;
        }
        return;
    }
    if let Ok(ascii) = core::str::from_utf8(body) {
        let trimmed = ascii.trim_matches(|c: char| c.is_whitespace() || c == '\0');
        if source == 0x02 && !trimmed.is_empty() {
            stats.last_fpn_raw = trimmed.chars().take(160).collect();
        }
        if trimmed.starts_with("FPN/RP") || trimmed.starts_with("FPN/RI") {
            let parsed = decode_fpn_route(trimmed.as_bytes());
            match source {
                0x02 => {
                    stats.route_rx_count = stats.route_rx_count.wrapping_add(1);
                    events.push(ConnextEvent::Route(parsed.waypoints));
                    events.push(ConnextEvent::RouteProcedures {
                        departure_tag: parsed.departure_tag,
                        arrival_tag: parsed.arrival_tag,
                        approach_tag: parsed.approach_tag,
                    });
                }
                0x10 => {
                    stats.active_leg_rx_count = stats.active_leg_rx_count.wrapping_add(1);
                    events.push(ConnextEvent::ActiveLeg(parsed.waypoints));
                }
                _ => {}
            }
        }
    }
}

/// Splits NUL-terminated ASCII device identification fields from a `svc 0x10` record body.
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
#[cfg(test)]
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

/// Decodes an even-length hexadecimal string into bytes.
///
/// # Errors
///
/// Returns [`FlightDeckError::ConnextRecord`] on odd length or non-hex characters.
pub fn decode_hex(hex: &str) -> Result<Vec<u8>, FlightDeckError> {
    let trimmed = hex.trim();
    if !trimmed.len().is_multiple_of(2) {
        return Err(FlightDeckError::ConnextRecord {
            reason: "odd hex length".to_owned(),
        });
    }
    let mut out = Vec::with_capacity(trimmed.len() / 2);
    let mut idx = 0usize;
    while let Some(pair) = trimmed.get(idx..idx.saturating_add(2)) {
        let byte = u8::from_str_radix(pair, 16).map_err(|_| FlightDeckError::ConnextRecord {
            reason: format!("invalid hex byte {pair}"),
        })?;
        out.push(byte);
        idx = idx.saturating_add(2);
    }
    Ok(out)
}
