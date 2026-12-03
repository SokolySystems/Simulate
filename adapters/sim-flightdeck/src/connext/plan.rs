//! Bidirectional Garmin Connext flight-plan (`svc 0x50`, `sub 0x1000`) codec
//! (`FPN/RP` panel-to-EFB route/active-leg reads and `FPN/RI` EFB-to-panel route writes).

pub mod gfp;

use super::{DATA_KIND, encode_control_record, encode_data_record};
use crate::error::FlightDeckError;
use crate::telemetry::RouteWaypoint;
pub use gfp::{
    ParsedFpnRoute, decode_fpn_route_gfp, parse_raw_fpn_body_json, validate_fpn_ri_body,
};

const TENTHS_PER_DEGREE: i64 = 600;

/// Encodes the hardware-captured 26-byte control poll pair requesting `(0x5002, 0x1000)` full route
/// and `(0x5010, 0x1000)` active leg from the Garmin panel.
#[must_use]
pub fn encode_fpn_poll_pair() -> Vec<u8> {
    let mut out = encode_control_record(b"\x00\x00\x00\x00\x01\x02\x50\x00\x10");
    out.extend_from_slice(&encode_control_record(
        b"\x00\x00\x00\x00\x01\x10\x50\x00\x10",
    ));
    out
}

/// Extracts requested `(identifier, subtype)` pairs from a control poll body.
#[must_use]
pub fn poll_tuples(body: &[u8]) -> Vec<(u16, u16)> {
    let Some(&count) = body.get(4) else {
        return Vec::new();
    };
    let mut tuples = Vec::new();
    for index in 0..usize::from(count) {
        let offset = 5_usize.saturating_add(index.saturating_mul(4));
        let Some(bytes) = body.get(offset..offset.saturating_add(4)) else {
            break;
        };
        if let (Some(&b0), Some(&b1), Some(&b2), Some(&b3)) =
            (bytes.first(), bytes.get(1), bytes.get(2), bytes.get(3))
        {
            tuples.push((u16::from_le_bytes([b0, b1]), u16::from_le_bytes([b2, b3])));
        }
    }
    tuples
}
/// Formats `(latitude_deg, longitude_deg)` into the Connext 13-character coordinate string
/// (`NddmmmWdddmmm`, tenths of an arc-minute without decimal point, e.g. `"N40315W074359"`).
///
/// # Errors
///
/// Returns [`FlightDeckError::ConnextRecord`] if coordinates are non-finite or out of WGS-84 range.
pub fn encode_fpn_coord(latitude_deg: f64, longitude_deg: f64) -> Result<String, FlightDeckError> {
    let lat = encode_axis(latitude_deg, 90.0, 'N', 'S', 2)?;
    let lon = encode_axis(longitude_deg, 180.0, 'E', 'W', 3)?;
    Ok(format!("{lat}{lon}"))
}

fn encode_axis(
    degrees: f64,
    limit: f64,
    pos_hemi: char,
    neg_hemi: char,
    deg_width: usize,
) -> Result<String, FlightDeckError> {
    if !degrees.is_finite() || degrees.abs() > limit {
        return Err(FlightDeckError::ConnextRecord {
            reason: format!("coordinate {degrees} out of ±{limit} range"),
        });
    }
    let hemi = if degrees < 0.0 { neg_hemi } else { pos_hemi };
    let total = (degrees.abs() * (TENTHS_PER_DEGREE as f64)).round() as i64;
    let whole = total / TENTHS_PER_DEGREE;
    let tenths = total % TENTHS_PER_DEGREE;
    Ok(format!("{hemi}{whole:0deg_width$}{tenths:03}"))
}

fn format_waypoint_segment(wp: &RouteWaypoint) -> Result<String, FlightDeckError> {
    let coord = encode_fpn_coord(wp.latitude_deg, wp.longitude_deg)?;
    Ok(match sanitize_fpn_ident(&wp.ident) {
        Some(clean_ident) => format!("{clean_ident},{coord}"),
        None => coord,
    })
}

fn encode_fpn_route_body_with_prefix(
    prefix: &str,
    waypoints: &[RouteWaypoint],
) -> Result<Vec<u8>, FlightDeckError> {
    if waypoints.is_empty() {
        return Err(FlightDeckError::ConnextRecord {
            reason: "cannot encode empty flight plan".to_owned(),
        });
    }
    let mut text = String::from(prefix);
    for wp in waypoints {
        text.push_str(":F:");
        text.push_str(&format_waypoint_segment(wp)?);
    }
    Ok(text.into_bytes())
}

fn is_coordinate_only_ident(raw_ident: &str) -> bool {
    let trimmed = raw_ident.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('.')
        || trimmed.contains('°')
        || trimmed.chars().any(char::is_whitespace)
        || parse_fpn_coord(trimmed).is_some()
    {
        return true;
    }
    let alnum_len = trimmed.chars().filter(char::is_ascii_alphanumeric).count();
    alnum_len == 0 || alnum_len > 6
}

/// Encodes an ordered waypoint list into a Garmin `FPN/RI` ASCII payload.
///
/// Database and named user waypoints (`1..=6` uppercase alphanumeric chars) encode as
/// `:F:<IDENT>,<NddmmmWdddmmm>`, while unnamed/coordinate user waypoints encode directly in
/// Garmin GFP bare-coordinate form `:F:<NddmmmWdddmmm>` so panels never reject long labels.
///
/// # Errors
///
/// Returns [`FlightDeckError::ConnextRecord`] if `waypoints` is empty or contains invalid coords.
pub fn encode_fpn_ri_body(waypoints: &[RouteWaypoint]) -> Result<Vec<u8>, FlightDeckError> {
    encode_fpn_route_body_with_prefix("FPN/RI", waypoints)
}

/// Encodes an ordered waypoint list into an addressed `svc=0x50, src=0x01, sub=0x1000`
/// `FPN/RI` flight-plan write record.
///
/// # Errors
///
/// Returns [`FlightDeckError::ConnextRecord`] if `waypoints` is empty or contains invalid coords.
pub fn encode_fpn_ri_record(waypoints: &[RouteWaypoint]) -> Result<Vec<u8>, FlightDeckError> {
    let body = encode_fpn_ri_body(waypoints)?;
    Ok(encode_data_record(DATA_KIND, 0x01, 0x50, 0x1000, &body))
}

/// Encodes an ordered waypoint list into an `FPN/RP:F:...` full-route ASCII payload.
///
/// # Errors
///
/// Returns [`FlightDeckError::ConnextRecord`] if `waypoints` is empty or contains invalid coords.
pub fn encode_fpn_rp_route_body(waypoints: &[RouteWaypoint]) -> Result<Vec<u8>, FlightDeckError> {
    encode_fpn_route_body_with_prefix("FPN/RP", waypoints)
}

/// Encodes an addressed `svc=0x50, src=0x02, sub=0x1000` `FPN/RP` full-route record.
///
/// # Errors
///
/// Returns [`FlightDeckError::ConnextRecord`] if `waypoints` is empty or contains invalid coords.
pub fn encode_fpn_rp_route_record(waypoints: &[RouteWaypoint]) -> Result<Vec<u8>, FlightDeckError> {
    let body = encode_fpn_rp_route_body(waypoints)?;
    Ok(encode_data_record(DATA_KIND, 0x02, 0x50, 0x1000, &body))
}

/// Encodes an `FPN/RP:ON:...:OF:...` active-leg ASCII payload.
///
/// # Errors
///
/// Returns [`FlightDeckError::ConnextRecord`] if either endpoint contains invalid coordinates.
pub fn encode_fpn_rp_active_leg_body(
    from: &RouteWaypoint,
    to: &RouteWaypoint,
) -> Result<Vec<u8>, FlightDeckError> {
    let from_seg = format_waypoint_segment(from)?;
    let to_seg = format_waypoint_segment(to)?;
    Ok(format!("FPN/RP:ON:{from_seg}:OF:{to_seg}").into_bytes())
}

/// Encodes an addressed `svc=0x50, src=0x10, sub=0x1000` `FPN/RP` active-leg record.
///
/// # Errors
///
/// Returns [`FlightDeckError::ConnextRecord`] if either endpoint contains invalid coordinates.
pub fn encode_fpn_rp_active_leg_record(
    from: &RouteWaypoint,
    to: &RouteWaypoint,
) -> Result<Vec<u8>, FlightDeckError> {
    let body = encode_fpn_rp_active_leg_body(from, to)?;
    Ok(encode_data_record(DATA_KIND, 0x10, 0x50, 0x1000, &body))
}

fn sanitize_fpn_ident(raw_ident: &str) -> Option<String> {
    if is_coordinate_only_ident(raw_ident) {
        return None;
    }
    let cleaned: String = raw_ident
        .trim()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .take(6)
        .collect();
    (!cleaned.is_empty()).then_some(cleaned)
}

/// Decodes Garmin `FPN/RP:` or `FPN/RI:` payloads into [`ParsedFpnRoute`] (waypoints + `:D:/:R:/:A:/:AP:`).
#[must_use]
pub fn decode_fpn_route(body: &[u8]) -> ParsedFpnRoute {
    decode_fpn_route_gfp(body, decode_fpn_token)
}

/// Decodes Garmin `FPN/RP:` or `FPN/RI:` ASCII payloads into ordered [`RouteWaypoint`]s,
/// supporting database fixes (`IDENT,COORD`), unnamed coordinate waypoints (`COORD` / `,COORD`),
/// parenthesized GFP user waypoints (`COORD(NAME)` / `NAME(COORD)`), and variable-precision coords.
#[must_use]
pub fn decode_fpn_waypoints(body: &[u8]) -> Vec<RouteWaypoint> {
    decode_fpn_route(body).waypoints
}

fn decode_fpn_token(token: &str) -> Option<RouteWaypoint> {
    let (base, inline_alt) = gfp::split_altitude_modifier(token);
    if let Some((ident_raw, coord_and_rest)) = base.split_once(',') {
        let (coord_str, third_alt) = match coord_and_rest.split_once(',') {
            Some((coord_part, alt_part)) => (
                coord_part.trim(),
                gfp::normalize_wire_altitude_spec(alt_part),
            ),
            None => (coord_and_rest.trim(), None),
        };
        let (lat, lon) = parse_fpn_coord(coord_str)?;
        let clean_id = ident_raw.trim();
        let ident = if clean_id.is_empty() {
            format_user_coord_ident(lat, lon)
        } else {
            clean_id.to_owned()
        };
        return Some(RouteWaypoint {
            ident,
            latitude_deg: lat,
            longitude_deg: lon,
            has_coords: true,
            altitude_constraint: inline_alt.or(third_alt),
        });
    }
    if let Some((left, right_inner)) = parse_parenthesized_token(base) {
        if let Some((lat, lon)) = parse_fpn_coord(left) {
            let ident = if right_inner.is_empty() {
                format_user_coord_ident(lat, lon)
            } else {
                right_inner.to_owned()
            };
            return Some(RouteWaypoint {
                ident,
                latitude_deg: lat,
                longitude_deg: lon,
                has_coords: true,
                altitude_constraint: inline_alt,
            });
        }
        if let Some((lat, lon)) = parse_fpn_coord(right_inner) {
            let ident = if left.is_empty() {
                format_user_coord_ident(lat, lon)
            } else {
                left.to_owned()
            };
            return Some(RouteWaypoint {
                ident,
                latitude_deg: lat,
                longitude_deg: lon,
                has_coords: true,
                altitude_constraint: inline_alt,
            });
        }
    }
    let (lat, lon) = parse_fpn_coord(base)?;
    Some(RouteWaypoint {
        ident: format_user_coord_ident(lat, lon),
        latitude_deg: lat,
        longitude_deg: lon,
        has_coords: true,
        altitude_constraint: inline_alt,
    })
}

fn parse_parenthesized_token(token: &str) -> Option<(&str, &str)> {
    let open = token.find('(')?;
    let tail = token.get(open.saturating_add(1)..)?;
    let close_rel = tail.find(')')?;
    let left = token.get(..open)?.trim();
    let inner = tail.get(..close_rel)?.trim();
    Some((left, inner))
}

/// Formats coordinates into a concise custom-waypoint identifier (`N4032W07436`).
#[must_use]
pub fn format_user_coord_ident(latitude_deg: f64, longitude_deg: f64) -> String {
    let lat_h = if latitude_deg < 0.0 { 'S' } else { 'N' };
    let lon_h = if longitude_deg < 0.0 { 'W' } else { 'E' };
    let lat_total_min = (latitude_deg.abs() * 60.0).round() as i64;
    let lon_total_min = (longitude_deg.abs() * 60.0).round() as i64;
    format!(
        "{}{:02}{:02}{}{:03}{:02}",
        lat_h,
        lat_total_min / 60,
        lat_total_min % 60,
        lon_h,
        lon_total_min / 60,
        lon_total_min % 60
    )
}

/// Parses Connext/Garmin coordinate tokens (`NddmmWdddmm`, `NddmmmWdddmmm`, `NddmmmmWdddmmmm`,
/// `Nddmm.mWdddmm.m`, or decimal-degree `Ndd.d+Wddd.d+`).
#[must_use]
pub fn parse_fpn_coord(coord: &str) -> Option<(f64, f64)> {
    let clean = coord.trim();
    let ew_idx = clean
        .char_indices()
        .skip(1)
        .find(|&(idx, ch)| idx >= 4 && matches!(ch, 'E' | 'W' | 'e' | 'w'))
        .map(|(idx, _)| idx)?;
    let (lat_part, lon_part) = clean.split_at(ew_idx);
    let lat = parse_fpn_axis(lat_part, 2, 'N', 'S', 90.0)?;
    let lon = parse_fpn_axis(lon_part, 3, 'E', 'W', 180.0)?;
    Some((lat, lon))
}

fn parse_fpn_axis(
    part: &str,
    deg_digits: usize,
    pos_hemi: char,
    neg_hemi: char,
    limit: f64,
) -> Option<f64> {
    let hemi = part.chars().next()?.to_ascii_uppercase();
    let sign = if hemi == pos_hemi {
        1.0
    } else if hemi == neg_hemi {
        -1.0
    } else {
        return None;
    };
    let rest = part.get(1..)?.trim();
    if let Some((deg_s, min_s)) = rest.split_once('.') {
        let value = if deg_s.len() == deg_digits {
            rest.parse::<f64>().ok()?
        } else if deg_s.len() == deg_digits.saturating_add(2) {
            let d: f64 = deg_s.get(..deg_digits)?.parse().ok()?;
            let m_int: f64 = deg_s.get(deg_digits..)?.parse().ok()?;
            let frac: f64 = format!("0.{min_s}").parse().ok()?;
            let minutes = m_int + frac;
            if minutes >= 60.0 {
                return None;
            }
            d + minutes / 60.0
        } else {
            return None;
        };
        return (value.is_finite() && value <= limit).then_some(sign * value);
    }
    if !rest.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let min_digits = rest.len().checked_sub(deg_digits)?;
    if !(2..=5).contains(&min_digits) {
        return None;
    }
    let d: f64 = rest.get(..deg_digits)?.parse().ok()?;
    let m_raw: f64 = rest.get(deg_digits..)?.parse().ok()?;
    let scale = match min_digits {
        2 => 1.0,
        3 => 10.0,
        4 => 100.0,
        5 => 1_000.0,
        _ => return None,
    };
    let minutes = m_raw / scale;
    let value = d + minutes / 60.0;
    (minutes < 60.0 && value.is_finite() && value <= limit).then_some(sign * value)
}

/// Encodes a preformatted Garmin GFP `FPN/RI:...` ASCII body into `svc=0x50, src=0x01, sub=0x1000`.
///
/// # Errors
///
/// Returns [`FlightDeckError::ConnextRecord`] if `fpn_body` is invalid per Garmin `190-01007`.
pub fn encode_fpn_ri_raw_record(fpn_body: &str) -> Result<Vec<u8>, FlightDeckError> {
    let body = validate_fpn_ri_body(fpn_body)?;
    Ok(encode_data_record(DATA_KIND, 0x01, 0x50, 0x1000, &body))
}

/// Parses a compact JSON array of waypoints `[{"ident":"KEWR","lat":40.6925,"lon":-74.1687}, ...]`.
///
/// # Errors
///
/// Returns [`FlightDeckError::ConnextRecord`] if no valid waypoints can be extracted.
pub fn parse_waypoints_json(json: &str) -> Result<Vec<RouteWaypoint>, FlightDeckError> {
    let mut out = Vec::new();
    for chunk in json.split('{').skip(1) {
        let obj = chunk.split('}').next().unwrap_or("");
        let mut ident: Option<String> = None;
        let mut lat: Option<f64> = None;
        let mut lon: Option<f64> = None;
        for part in obj.split(',') {
            let Some((k_raw, v_raw)) = part.split_once(':') else {
                continue;
            };
            let k = k_raw.trim().trim_matches('"');
            let v = v_raw.trim().trim_matches('"');
            match k {
                "ident" | "code" => ident = Some(v.to_owned()),
                "lat" | "latitude" => lat = v.parse().ok(),
                "lon" | "longitude" => lon = v.parse().ok(),
                _ => {}
            }
        }
        if let (Some(la), Some(lo)) = (lat, lon)
            && la.is_finite()
            && lo.is_finite()
        {
            let clean_id = ident
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map_or_else(|| format_user_coord_ident(la, lo), str::to_ascii_uppercase);
            out.push(RouteWaypoint {
                ident: clean_id,
                latitude_deg: la,
                longitude_deg: lo,
                has_coords: true,
                altitude_constraint: None,
            });
        }
    }
    if out.is_empty() {
        return Err(FlightDeckError::ConnextRecord {
            reason: "no valid waypoints in flight plan JSON".to_owned(),
        });
    }
    Ok(out)
}

/// Escapes a string safely for inline JSON serialization.
#[must_use]
pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if !c.is_control() => out.push(c),
            _ => {}
        }
    }
    out
}
