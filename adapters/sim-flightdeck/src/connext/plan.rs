//! Bidirectional Garmin Connext flight-plan (`svc 0x50`, `sub 0x1000`) codec
//! (`FPN/RP` panel-to-EFB route/active-leg reads and `FPN/RI` EFB-to-panel route writes).

use super::{DATA_KIND, encode_control_record, encode_data_record};
use crate::error::FlightDeckError;
use crate::telemetry::RouteWaypoint;

const TENTHS_PER_DEGREE: i64 = 600;

/// Encodes the 26-byte control poll pair requesting `(0x5002, 0x1000)` full route
/// and `(0x5010, 0x1000)` active leg from the panel.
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

/// Encodes an ordered waypoint list into an `FPN/RI:F:...` ASCII payload.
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
    let trimmed = raw_ident.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('.')
        || trimmed.contains('°')
        || trimmed.chars().any(char::is_whitespace)
    {
        return None;
    }
    let cleaned: String = trimmed
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .take(6)
        .collect();
    (!cleaned.is_empty()).then_some(cleaned)
}
