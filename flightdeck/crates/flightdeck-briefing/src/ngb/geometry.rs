//! Geometry, altitude, passing-window, effective-time, and geodetic helpers for Leidos NGB.

use crate::models::{
    BriefingAltitudeDatum, BriefingAltitudeRange, BriefingAltitudeReference as Reference,
    BriefingEffectiveTime, BriefingGeometry, BriefingPassing,
};
use serde_json::Value;

const EARTH_RADIUS_NM: f64 = 3440.065;

/// Parses a `GeodeticGeometryWS` JSON object into a `BriefingGeometry`.
#[must_use]
pub fn parse_geometry(geom: Option<&Value>) -> Option<BriefingGeometry> {
    let map = geom?.as_object()?;
    if let Some(loc) = map.get("location").and_then(Value::as_object)
        && let (Some(lat), Some(lon)) = (
            double_value(loc.get("latitude")),
            double_value(loc.get("longitude")),
        )
    {
        return Some(BriefingGeometry::Point {
            latitude_deg: lat,
            longitude_deg: lon,
        });
    }
    let shapes = map.get("shape").and_then(Value::as_array)?;
    for shape in shapes {
        if let Some(parsed) = parse_shape(shape.as_object()?) {
            return Some(parsed);
        }
    }
    None
}

fn parse_shape(shape: &serde_json::Map<String, Value>) -> Option<BriefingGeometry> {
    if let Some(points) = shape.get("point").and_then(Value::as_array) {
        let mut ring = Vec::with_capacity(points.len());
        for pt in points {
            if let (Some(lat), Some(lon)) = (
                double_value(pt.get("latitude")),
                double_value(pt.get("longitude")),
            ) {
                ring.push([lon, lat]);
            }
        }
        if ring.len() >= 3 {
            return Some(BriefingGeometry::Polygon { ring_lon_lat: ring });
        }
        if let Some(&[lon, lat]) = ring.first() {
            return Some(BriefingGeometry::Point {
                latitude_deg: lat,
                longitude_deg: lon,
            });
        }
    }
    let center = shape.get("center").and_then(Value::as_object)?;
    let lat = double_value(center.get("latitude"))?;
    let lon = double_value(center.get("longitude"))?;
    let radius_nm = double_value(shape.get("radius")).unwrap_or(3.0);
    Some(BriefingGeometry::Circle {
        center_latitude_deg: lat,
        center_longitude_deg: lon,
        radius_nm,
    })
}

/// Parses UOA geometry (`{center, radius}` in metres at the top level, or standard shape fallback).
#[must_use]
pub fn parse_uoa_geometry(geom: Option<&Value>) -> Option<BriefingGeometry> {
    if let Some(map) = geom.and_then(Value::as_object)
        && let Some(center) = map.get("center").and_then(Value::as_object)
        && let (Some(lat), Some(lon), Some(radius_m)) = (
            double_value(center.get("latitude")),
            double_value(center.get("longitude")),
            double_value(map.get("radius")),
        )
    {
        return Some(BriefingGeometry::Circle {
            center_latitude_deg: lat,
            center_longitude_deg: lon,
            radius_nm: radius_m / 1852.0,
        });
    }
    parse_geometry(geom)
}

/// Returns `(latitude_deg, longitude_deg)` centroid of a `BriefingGeometry`.
#[must_use]
pub fn centroid(geometry: Option<&BriefingGeometry>) -> Option<(f64, f64)> {
    let geometry = geometry?;
    match geometry {
        BriefingGeometry::Point {
            latitude_deg,
            longitude_deg,
        } => Some((*latitude_deg, *longitude_deg)),
        BriefingGeometry::Circle {
            center_latitude_deg,
            center_longitude_deg,
            ..
        } => Some((*center_latitude_deg, *center_longitude_deg)),
        BriefingGeometry::Polygon { ring_lon_lat } => {
            if ring_lon_lat.is_empty() {
                return None;
            }
            let (mut sum_lat, mut sum_lon) = (0.0_f64, 0.0_f64);
            for &[lon, lat] in ring_lon_lat {
                sum_lat += lat;
                sum_lon += lon;
            }
            let count = ring_lon_lat.len() as f64;
            Some((sum_lat / count, sum_lon / count))
        }
    }
}

/// Closes a polygon ring or approximates a circle with `circle_segments` vertices in `[lon, lat]`.
#[must_use]
pub fn closed_polygon_ring_lon_lat(
    geometry: &BriefingGeometry,
    circle_segments: usize,
) -> Option<Vec<[f64; 2]>> {
    match geometry {
        BriefingGeometry::Point { .. } => None,
        BriefingGeometry::Polygon { ring_lon_lat } => {
            if ring_lon_lat.len() < 3 {
                return None;
            }
            let mut ring = ring_lon_lat.clone();
            if ring.first() != ring.last()
                && let Some(&first) = ring.first()
            {
                ring.push(first);
            }
            Some(ring)
        }
        BriefingGeometry::Circle {
            center_latitude_deg,
            center_longitude_deg,
            radius_nm,
        } => {
            let segments = circle_segments.max(8);
            let lat_rad = center_latitude_deg.to_radians();
            let dlat_deg = radius_nm / 60.0;
            let dlon_deg = (radius_nm / 60.0) / lat_rad.cos().abs().max(0.15);
            let mut ring = Vec::with_capacity(segments.wrapping_add(1));
            for step in 0..=segments {
                let theta = (step as f64 / segments as f64) * 2.0 * std::f64::consts::PI;
                let lon = center_longitude_deg + dlon_deg * theta.cos();
                let lat = center_latitude_deg + dlat_deg * theta.sin();
                ring.push([lon, lat]);
            }
            Some(ring)
        }
    }
}

/// Parses `altitudeRange` in numeric UOA form or G-AIRMET `conditionBase`/`conditionTop` form.
#[must_use]
pub fn parse_altitude(val: Option<&Value>) -> Option<BriefingAltitudeRange> {
    let dict = val?.as_object()?;
    if dict.contains_key("minimum") || dict.contains_key("maximum") {
        let qualifier = match dict.get("qualifier") {
            Some(text) => text.as_str()?.trim().to_ascii_uppercase(),
            None => String::new(),
        };
        let datum = match qualifier.as_str() {
            "AGL" => BriefingAltitudeDatum::Agl,
            "" | "MSL" | "AMSL" => BriefingAltitudeDatum::Msl,
            _ => return None,
        };
        let (lower_ft, lower_reference) = limit(dict.get("minimum"), &qualifier, false);
        let (upper_ft, upper_reference) = limit(dict.get("maximum"), &qualifier, true);
        if lower_ft.is_none() && upper_ft.is_none() && upper_reference != Some(Reference::Unl) {
            return None;
        }
        return Some(BriefingAltitudeRange {
            lower_ft,
            upper_ft,
            datum,
            lower_reference,
            upper_reference,
            lower_upper_ft: None,
        });
    }
    let cond_text = |key: &str| -> Option<String> {
        let obj = dict.get(key)?.as_object()?;
        let raw = obj
            .get("encodedText")
            .and_then(Value::as_str)
            .or_else(|| obj.get("plainText").and_then(Value::as_str))?;
        Some(raw.trim().to_ascii_uppercase())
    };
    let floor = cond_text("conditionBase");
    let base = floor.as_deref().map(parse_hundreds);
    let ceiling = cond_text("conditionTop");
    let upper_unlimited = ceiling.as_deref().is_some_and(unlimited);
    let top = ceiling.as_deref().map(parse_hundreds);
    let base_low = base.as_ref().and_then(|b| b.0);
    let top_low = top.as_ref().and_then(|t| t.0);
    if base_low.is_none() && top_low.is_none() && !upper_unlimited {
        return None;
    }
    Some(BriefingAltitudeRange {
        lower_ft: base_low,
        lower_reference: floor.as_deref().and_then(encoded_reference),
        upper_reference: ceiling.as_deref().and_then(encoded_reference),
        upper_ft: top.as_ref().and_then(|t| t.1.or(t.0)),
        datum: BriefingAltitudeDatum::Msl,
        lower_upper_ft: base.and_then(|b| b.1),
    })
}

fn limit(raw: Option<&Value>, qualifier: &str, upper: bool) -> (Option<i32>, Option<Reference>) {
    if let Some(ft) = double_value(raw)
        .filter(|v| (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(v))
        .map(|v| v.round() as i32)
    {
        return match qualifier {
            "AGL" if ft < 0 => (None, None),
            "AGL" | "" if ft == 0 => (Some(0), None),
            "AGL" => (Some(ft), None),
            _ => (Some(ft), Some(Reference::Msl)),
        };
    }
    let Some(value) = raw.and_then(Value::as_str) else {
        return (None, None);
    };
    let value = value.trim().to_ascii_uppercase();
    match encoded_reference(&value) {
        Some(Reference::Sfc) if !upper => (Some(0), Some(Reference::Sfc)),
        Some(Reference::Unl) if upper => (None, Some(Reference::Unl)),
        Some(Reference::Fl) if !value.contains('-') => {
            (parse_hundreds(&value).0, Some(Reference::Fl))
        }
        _ => (None, None),
    }
}

fn encoded_reference(value: &str) -> Option<Reference> {
    match value {
        "SFC" | "SURFACE" | "GND" => Some(Reference::Sfc),
        s if unlimited(s) => Some(Reference::Unl),
        s if s.starts_with("FL") => Some(Reference::Fl),
        _ => None,
    }
}

fn unlimited(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_uppercase().as_str(),
        "UNL" | "UNLTD" | "UNLIMITED"
    )
}

/// Parses `SFC` -> `(Some(0), None)`, `190` -> `(Some(19000), None)`, `050-090` -> `(Some(5000), Some(9000))`.
#[must_use]
pub fn parse_hundreds(raw: &str) -> (Option<i32>, Option<i32>) {
    let trimmed = raw.trim().to_ascii_uppercase();
    if matches!(trimmed.as_str(), "SFC" | "SURFACE" | "GND") {
        return (Some(0), None);
    }
    let parts: Vec<&str> = trimmed.split('-').collect();
    if parts.len() > 2 {
        return (None, None);
    }
    let mut values = Vec::with_capacity(parts.len());
    for part in &parts {
        let level = part.trim().strip_prefix("FL").unwrap_or(part).trim();
        if level.len() > 3 || !level.bytes().all(|c| c.is_ascii_digit()) {
            return (None, None);
        }
        let Some(v) = level.parse::<i32>().ok().and_then(|v| v.checked_mul(100)) else {
            return (None, None);
        };
        values.push(v);
    }
    let Some(&first) = values.first() else {
        return (None, None);
    };
    let second = if values.len() > 1 {
        values.last().copied()
    } else {
        None
    };
    if second.is_some_and(|last| last < first) {
        return (None, None);
    }
    (Some(first), second)
}

/// Parses `ngbSummarizationInformation.passingInformation`.
#[must_use]
pub fn parse_passing(entry: &Value) -> Option<BriefingPassing> {
    let info = entry
        .get("ngbSummarizationInformation")?
        .get("passingInformation")?;
    let earliest = epoch_ms_to_secs(info.get("earliestPassingTime"))?;
    let latest = epoch_ms_to_secs(info.get("latestPassingTime"))?;
    let pos = |key: &str| -> (Option<f64>, Option<f64>) {
        let loc = info.get(key).and_then(|v| v.get("location"));
        (
            double_value(loc.and_then(|l| l.get("latitude"))),
            double_value(loc.and_then(|l| l.get("longitude"))),
        )
    };
    let e = pos("earliestPassingPosition");
    let l = pos("latestPassingPosition");
    let summary = info
        .get("flightAffectedBySummary")
        .and_then(Value::as_str)
        .map(decode_html_entities);
    Some(BriefingPassing {
        earliest,
        latest,
        earliest_latitude_deg: e.0,
        earliest_longitude_deg: e.1,
        latest_latitude_deg: l.0,
        latest_longitude_deg: l.1,
        summary,
    })
}

/// Parses `notamStartDate`/`notamEndDate` or `startTime`/`endTime` (epoch milliseconds -> seconds).
#[must_use]
pub fn parse_effective(val: Option<&Value>) -> Option<BriefingEffectiveTime> {
    let dict = val?;
    let start = epoch_ms_to_secs(dict.get("notamStartDate"))
        .or_else(|| epoch_ms_to_secs(dict.get("startTime")));
    let end = epoch_ms_to_secs(dict.get("notamEndDate"))
        .or_else(|| epoch_ms_to_secs(dict.get("endTime")));
    if start.is_none() && end.is_none() {
        return None;
    }
    Some(BriefingEffectiveTime { start, end })
}

fn epoch_ms_to_secs(raw: Option<&Value>) -> Option<f64> {
    let ms = double_value(raw)?;
    if ms > 0.0 { Some(ms / 1000.0) } else { None }
}

/// Extracts a finite `f64` from JSON number or numeric string.
#[must_use]
pub fn double_value(raw: Option<&Value>) -> Option<f64> {
    let val = raw?;
    if let Some(d) = val.as_f64() {
        return d.is_finite().then_some(d);
    }
    if let Some(s) = val.as_str()
        && let Ok(d) = s.trim().parse::<f64>()
    {
        return d.is_finite().then_some(d);
    }
    None
}

/// Decodes HTML entities and Leidos `_NL_` tokens and trims surrounding whitespace.
#[must_use]
pub fn decode_html_entities(raw: &str) -> String {
    raw.replace("&#176;", "°")
        .replace("&deg;", "°")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("_NL_", "\n")
        .trim()
        .to_owned()
}

/// Truncates `raw` cleanly by Unicode character count, appending an ellipsis if shortened.
#[must_use]
pub fn truncated(raw: &str, max_chars: usize) -> String {
    if raw.chars().count() <= max_chars {
        return raw.to_owned();
    }
    let take = max_chars.saturating_sub(1);
    let mut out: String = raw.chars().take(take).collect();
    out.push('…');
    out
}

/// Great-circle distance in NM and initial true bearing `[0, 360)` from `(lat1, lon1)` to `(lat2, lon2)`.
#[must_use]
pub fn great_circle_nm_and_bearing(
    lat1_deg: f64,
    lon1_deg: f64,
    lat2_deg: f64,
    lon2_deg: f64,
) -> (f64, f64) {
    let lat1 = lat1_deg.to_radians();
    let lon1 = lon1_deg.to_radians();
    let lat2 = lat2_deg.to_radians();
    let lon2 = lon2_deg.to_radians();
    let dlat = lat2 - lat1;
    let dlon = lon2 - lon1;
    let sin_dlat = (dlat * 0.5).sin();
    let sin_dlon = (dlon * 0.5).sin();
    let a = sin_dlat * sin_dlat + lat1.cos() * lat2.cos() * sin_dlon * sin_dlon;
    let c = 2.0 * a.clamp(0.0, 1.0).sqrt().atan2((1.0 - a).max(0.0).sqrt());
    let dist_nm = EARTH_RADIUS_NM * c;

    let y = dlon.sin() * lat2.cos();
    let x = lat1.cos() * lat2.sin() - lat1.sin() * lat2.cos() * dlon.cos();
    let brg = (y.atan2(x).to_degrees() + 360.0) % 360.0;
    (dist_nm, brg)
}
