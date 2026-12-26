//! Detection of synthetic Q-line bounding circles and non-active TFR Q-codes.

use super::coords::parse_position;
use great_circle::{LatLon, Sphere};

/// Parses the center `(lat, lon)` and radius in NM from an ICAO NOTAM `Q)` line.
///
/// Expects the trailing coordinate/radius field `DDMM[N|S]DDDMM[E|W]<RRR>` where
/// `<RRR>` is a 3-digit nautical-mile radius (`001..=999`).
pub(crate) fn parse_q_line_radius_nm(raw_text: &str) -> Option<(f64, f64, f64)> {
    let q_line = raw_text
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("Q)") || line.starts_with("Q )"))?;
    let field = q_line.rsplit('/').next()?.trim();
    if field.len() < 14 {
        return None;
    }
    let rad_start = field.len().checked_sub(3)?;
    let rad_str = field.get(rad_start..)?;
    if !rad_str.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let radius_nm: f64 = rad_str.parse().ok()?;
    if !(1.0..=999.0).contains(&radius_nm) {
        return None;
    }
    let pos_str = field.get(..rad_start)?;
    let pos = parse_position(pos_str)?;
    Some((pos.lat, pos.lon, radius_nm))
}

/// Computes the arithmetic centroid `[lon, lat]` of a polygon ring (stripping closing duplicate).
pub(crate) fn ring_centroid_lon_lat(ring: &[[f64; 2]]) -> Option<[f64; 2]> {
    let pts = strip_closing_vertex(ring);
    if pts.is_empty() {
        return None;
    }
    let mut sum_lon = 0.0;
    let mut sum_lat = 0.0;
    for &[lon, lat] in pts {
        sum_lon += lon;
        sum_lat += lat;
    }
    let denom = pts.len() as f64;
    Some([sum_lon / denom, sum_lat / denom])
}

/// Returns `true` when `ring` is a synthetic FAA NMS 36-segment Q-line search circle
/// rather than a real drawn airspace polygon.
///
/// Never returns `true` for US `FDC` circular TFRs (which carry no `Q)` line and have
/// `is_intl_or_mil == false`).
pub(crate) fn is_synthetic_q_circle(
    ring: &[[f64; 2]],
    raw_text: &str,
    is_intl_or_mil: bool,
) -> bool {
    let pts = strip_closing_vertex(ring);
    if !(30..=40).contains(&pts.len()) {
        return false;
    }
    let Some([cx, cy]) = ring_centroid_lon_lat(ring) else {
        return false;
    };
    let centre = LatLon::new(cy, cx);
    let mut r_min = f64::INFINITY;
    let mut r_max = 0.0_f64;
    let mut r_sum = 0.0_f64;
    for corner in pts {
        let r = Sphere::EARTH.distance_nm(centre, LatLon::from_lon_lat(*corner));
        r_min = r_min.min(r);
        r_max = r_max.max(r);
        r_sum += r;
    }
    let r_avg = r_sum / pts.len() as f64;
    if r_avg <= 0.1 || (r_max - r_min) / r_avg >= 0.08 {
        return false;
    }
    if let Some((_, _, r_q)) = parse_q_line_radius_nm(raw_text)
        && (r_avg - r_q).abs() <= (r_q * 0.05).max(1.5)
    {
        return true;
    }
    is_intl_or_mil && pts.len() == 36
}

/// Returns `true` for deactivated (`QRTCD`), AIP SUP trigger (`QRTTT`), or text-marked
/// non-active TFR NOTAMs that should not render as active red TFR overlays.
pub(crate) fn is_non_active_tfr_qcode(raw_text: &str, text: &str) -> bool {
    if let Some(qcode) = parse_q_code(raw_text)
        && matches!(qcode.as_str(), "QRTCD" | "QRTTT")
    {
        return true;
    }
    let up = text.to_ascii_uppercase();
    if up.contains("TRIGGER NOTAM") {
        return true;
    }
    up.contains("DEACTIVATED") && !up.contains("ACTIVATED") && !up.contains("ACT ")
}

fn strip_closing_vertex(ring: &[[f64; 2]]) -> &[[f64; 2]] {
    if ring.len() > 1 && ring.first() == ring.last() {
        ring.get(..ring.len().saturating_sub(1)).unwrap_or(ring)
    } else {
        ring
    }
}

fn parse_q_code(raw_text: &str) -> Option<String> {
    let q_line = raw_text
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("Q)") || line.starts_with("Q )"))?;
    let mut parts = q_line.split('/');
    let _fir = parts.next()?;
    let code = parts.next()?.trim().to_ascii_uppercase();
    (code.len() == 5 && code.starts_with('Q')).then_some(code)
}
