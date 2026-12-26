//! Fallback lateral geometry extraction from ICAO NOTAM Item E text.
//!
//! When an upstream feed provides only a Q-line `Point` or a synthetic 36-segment
//! Q-line bounding circle (common for international `QRT..` TFR NOTAMs), this module
//! extracts polygons, corridors, multi-polygons, or circles stated in Item E.

mod circles;
mod coords;
mod corridor;
mod qcircle;

use crate::{NmsGeometry, NmsLatLon};
use coords::{parse_position, parse_position_pair};
pub(super) use great_circle::METRES_PER_NM as METERS_PER_NM;
use great_circle::Sphere;
pub(crate) use qcircle::{is_non_active_tfr_qcode, is_synthetic_q_circle, ring_centroid_lon_lat};

const METERS_PER_KM: f64 = 1000.0;
const METERS_PER_SM: f64 = 1609.344;
const MIN_CIRCLE_RADIUS_M: f64 = 50.0;
const MAX_CIRCLE_RADIUS_M: f64 = 500.0 * METERS_PER_NM;
const MAX_POLY_EDGE_NM: f64 = 5000.0;

#[derive(Debug, Clone)]
pub(super) struct Tok {
    pub(super) raw: String,
    pub(super) break_after: bool,
}

fn tokenize(text: &str) -> Vec<Tok> {
    let upper = text.to_ascii_uppercase();
    let mut out = Vec::new();
    let mut cur = String::new();
    for ch in upper.chars() {
        if ch.is_whitespace() {
            flush_tok(&mut cur, &mut out);
        } else if matches!(ch, '-' | '–' | '—' | ',' | ';' | '(' | ')' | ':') {
            flush_tok(&mut cur, &mut out);
            out.push(Tok {
                raw: ch.to_string(),
                break_after: ch == ';',
            });
        } else {
            cur.push(ch);
        }
    }
    flush_tok(&mut cur, &mut out);
    out
}

fn flush_tok(cur: &mut String, out: &mut Vec<Tok>) {
    if cur.is_empty() {
        return;
    }
    let break_after = cur.ends_with('.') && parse_position(cur.trim_end_matches('.')).is_some();
    let cleaned = if break_after {
        cur.trim_end_matches('.').to_owned()
    } else {
        core::mem::take(cur)
    };
    cur.clear();
    if !cleaned.is_empty() {
        out.push(Tok {
            raw: cleaned,
            break_after,
        });
    }
}

pub(super) fn is_ordinal_marker(tok: &str) -> bool {
    let core = tok.strip_suffix('.').unwrap_or(tok);
    (1..=2).contains(&core.len()) && tok.ends_with('.') && core.bytes().all(|b| b.is_ascii_digit())
}

pub(super) fn parse_pos_at(toks: &[Tok], idx: usize) -> Option<(NmsLatLon, usize, bool)> {
    let tok = toks.get(idx)?;
    if let Some(p) = parse_position(&tok.raw) {
        return Some((p, 1, tok.break_after));
    }
    let next = toks.get(idx.saturating_add(1))?;
    if let Some(p) = parse_position_pair(&tok.raw, &next.raw) {
        return Some((p, 2, next.break_after));
    }
    if next.raw == "-"
        && let Some(third) = toks.get(idx.saturating_add(2))
        && let Some(p) = parse_position_pair(&tok.raw, &third.raw)
    {
        return Some((p, 3, third.break_after));
    }
    None
}

fn is_polygon_connector(tok: &str) -> bool {
    matches!(
        tok,
        "-" | "–"
            | "—"
            | ","
            | "TO"
            | "THEN"
            | "THENCE"
            | "AND"
            | "LINE"
            | "JOINING"
            | "PT"
            | "POINT"
            | "POINTS"
            | "OF"
    ) || is_ordinal_marker(tok)
}

fn is_closure_word(tok: &str) -> bool {
    matches!(
        tok.trim_end_matches('.'),
        "ORIGIN" | "BEGINNING" | "START" | "FIRST"
    )
}

pub(super) fn is_excluded_before(toks: &[Tok], start_idx: usize) -> bool {
    let lower = start_idx.saturating_sub(8);
    let mut i = start_idx;
    while i > lower {
        let prev = i.saturating_sub(1);
        let Some(tok) = toks.get(prev) else {
            break;
        };
        if tok.break_after || tok.raw == ";" {
            break;
        }
        if matches!(tok.raw.as_str(), "EXC" | "EXCLUDING" | "EXCEPT") {
            return true;
        }
        i = prev;
    }
    false
}

fn has_area_context(text: &str) -> bool {
    let up = text.to_ascii_uppercase();
    [
        "AREA",
        "BOUNDED",
        "WI ",
        "WITHIN",
        "POLYGON",
        "SECTOR",
        "ZONE",
        "TFR",
        "TEMPORARY FLIGHT RESTRICTION",
        "RESTRICTED",
        "PROHIBITED",
        "DANGER",
        "AIRSPACE",
        "UAS",
        "PJE",
        "TEMPO",
        "TRA ",
        "TSA ",
        "ED-R",
        "LATERAL",
        "BOUNDARY",
    ]
    .iter()
    .any(|kw| up.contains(kw))
}

pub(super) fn close_enough(a: NmsLatLon, b: NmsLatLon, tol_deg: f64) -> bool {
    (a.lat - b.lat).abs() <= tol_deg && (a.lon - b.lon).abs() <= tol_deg
}

fn shoelace_area_deg2(ring: &[NmsLatLon]) -> f64 {
    let Some(first) = ring.first().copied() else {
        return 0.0;
    };
    let mut sum = 0.0;
    for (idx, a) in ring.iter().copied().enumerate() {
        let b = ring.get(idx.saturating_add(1)).copied().unwrap_or(first);
        sum += a.lon * b.lat - b.lon * a.lat;
    }
    (sum * 0.5).abs()
}

fn finalize_ring(
    run: &mut Vec<NmsLatLon>,
    mut explicit_closed: bool,
    allow_unclosed: bool,
    excluded: bool,
) -> Option<Vec<[f64; 2]>> {
    if run.is_empty() {
        return None;
    }
    let mut ring = core::mem::take(run);
    if excluded {
        return None;
    }
    if ring.len() >= 4
        && let (Some(&first), Some(&last)) = (ring.first(), ring.last())
        && close_enough(first, last, 0.002)
    {
        ring.pop();
        explicit_closed = true;
    }
    if ring.len() < 3 || (!explicit_closed && !allow_unclosed) {
        return None;
    }
    let (mut min_lat, mut max_lat) = (90.0_f64, -90.0_f64);
    let (mut min_lon, mut max_lon) = (180.0_f64, -180.0_f64);
    for (idx, v) in ring.iter().copied().enumerate() {
        min_lat = min_lat.min(v.lat);
        max_lat = max_lat.max(v.lat);
        min_lon = min_lon.min(v.lon);
        max_lon = max_lon.max(v.lon);
        let next = ring
            .get(idx.saturating_add(1))
            .copied()
            .or_else(|| ring.first().copied())?;
        if Sphere::EARTH.distance_nm(v.position(), next.position()) > MAX_POLY_EDGE_NM {
            return None;
        }
    }
    if (max_lat - min_lat).max(max_lon - min_lon) <= 1e-4 || shoelace_area_deg2(&ring) <= 1e-8 {
        return None;
    }
    let mut closed: Vec<[f64; 2]> = ring.iter().map(|p| [p.lon, p.lat]).collect();
    if let (Some(first), Some(last)) = (closed.first().copied(), closed.last().copied())
        && first != last
    {
        closed.push(first);
    }
    Some(closed)
}

fn find_polygons(toks: &[Tok], text: &str) -> Vec<Vec<[f64; 2]>> {
    let allow_unclosed = has_area_context(text);
    let mut polygons = Vec::new();
    let mut run: Vec<NmsLatLon> = Vec::new();
    let mut run_excluded = false;
    let mut idx = 0_usize;

    while idx < toks.len() {
        if let Some((pt, consumed, break_after)) = parse_pos_at(toks, idx) {
            if run.is_empty() {
                run_excluded = is_excluded_before(toks, idx);
            }
            if run.len() >= 3
                && run
                    .first()
                    .is_some_and(|first| close_enough(*first, pt, 0.002))
            {
                if let Some(poly) = finalize_ring(&mut run, true, allow_unclosed, run_excluded) {
                    polygons.push(poly);
                }
                idx = idx.saturating_add(consumed);
                continue;
            }
            if !run.last().is_some_and(|prev| close_enough(*prev, pt, 1e-5)) {
                run.push(pt);
            }
            if break_after
                && let Some(poly) = finalize_ring(&mut run, false, allow_unclosed, run_excluded)
            {
                polygons.push(poly);
            }
            idx = idx.saturating_add(consumed);
            continue;
        }
        let word = toks.get(idx).map(|t| t.raw.as_str()).unwrap_or_default();
        if !run.is_empty() && is_closure_word(word) {
            if let Some(poly) = finalize_ring(&mut run, true, allow_unclosed, run_excluded) {
                polygons.push(poly);
            }
        } else if (toks.get(idx).is_some_and(|t| t.break_after) || !is_polygon_connector(word))
            && let Some(poly) = finalize_ring(&mut run, false, allow_unclosed, run_excluded)
        {
            polygons.push(poly);
        }
        idx = idx.saturating_add(1);
    }
    if let Some(poly) = finalize_ring(&mut run, false, allow_unclosed, run_excluded) {
        polygons.push(poly);
    }
    polygons
}

fn unit_scale_m(raw_unit: &str) -> Option<f64> {
    match raw_unit.trim_end_matches('.') {
        "NM" => Some(METERS_PER_NM),
        "KM" => Some(METERS_PER_KM),
        "M" | "METER" | "METERS" | "METRE" | "METRES" => Some(1.0),
        "SM" | "MI" | "MILE" | "MILES" => Some(METERS_PER_SM),
        _ => None,
    }
}

fn valid_radius_m(radius_m: f64) -> Option<f64> {
    (radius_m.is_finite() && (MIN_CIRCLE_RADIUS_M..=MAX_CIRCLE_RADIUS_M).contains(&radius_m))
        .then_some(radius_m)
}

pub(super) fn parse_distance_at(toks: &[Tok], idx: usize) -> Option<(f64, usize)> {
    let raw = toks.get(idx)?.raw.trim_end_matches(',');
    for suffix in [
        "NM", "KM", "SM", "MILES", "MILE", "MI", "METRES", "METRE", "METERS", "METER", "M",
    ] {
        if let Some(num_str) = raw.strip_suffix(suffix)
            && !num_str.is_empty()
            && let (Ok(val), Some(scale)) = (num_str.parse::<f64>(), unit_scale_m(suffix))
        {
            return valid_radius_m(val * scale).map(|m| (m, 1));
        }
    }
    let val: f64 = raw.parse().ok()?;
    let unit = toks.get(idx.saturating_add(1))?.raw.as_str();
    let scale = unit_scale_m(unit)?;
    valid_radius_m(val * scale).map(|m| (m, 2))
}

/// Extracts polygon, corridor, multi-polygon, or circle geometry from ICAO Item E text.
pub(crate) fn extract_text_geometry(text: &str) -> Option<NmsGeometry> {
    let toks = tokenize(text);
    let corridors = corridor::find_corridors(&toks);
    let has_either_side = text.to_ascii_uppercase().contains("EITHER SIDE");
    let mut rings = if !corridors.is_empty() && has_either_side {
        corridors
    } else {
        let mut r = find_polygons(&toks, text);
        r.extend(corridors);
        r
    };
    let circles = circles::find_circles(&toks);
    if rings.is_empty() && circles.len() == 1 {
        let (center, circle_m) = *circles.first()?;
        return Some(NmsGeometry::Circle {
            coordinates: [center.lon, center.lat],
            circle_m,
        });
    }
    for (center, circle_m) in circles {
        let circle_geom = NmsGeometry::Circle {
            coordinates: [center.lon, center.lat],
            circle_m,
        };
        rings.extend(circle_geom.polygon_rings_lon_lat(72));
    }
    if rings.len() > 1 {
        let polys = rings.into_iter().map(|r| vec![r]).collect();
        return Some(NmsGeometry::MultiPolygon { coordinates: polys });
    }
    rings.pop().map(|ring| NmsGeometry::Polygon {
        coordinates: vec![ring],
    })
}
