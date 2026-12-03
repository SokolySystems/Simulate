//! Garmin `190-01007` / ARINC 702A-3 GFP (`:DA:/:D:/:R:/:F:/:AA:/:A:/:AP:`) route parser
//! and raw `FPN/RI` validation helpers.

use super::parse_fpn_coord;
use crate::error::FlightDeckError;
use crate::telemetry::RouteWaypoint;

/// Structured route and procedure tags decoded from a Garmin `FPN/RP:` or `FPN/RI:` payload.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedFpnRoute {
    /// Ordered route waypoints (airports, navaids, fixes, user coordinates).
    pub waypoints: Vec<RouteWaypoint>,
    /// Departure procedure and/or runway designator (`:D:` / `:R:`).
    pub departure_tag: Option<String>,
    /// Arrival (STAR) procedure tag (`:A:`).
    pub arrival_tag: Option<String>,
    /// Instrument approach procedure tag (`:AP:`, omitting transition when Vectors-to-Final).
    pub approach_tag: Option<String>,
}

/// Decodes Garmin `FPN/RP:` or `FPN/RI:` payloads into [`ParsedFpnRoute`] across both standard
/// Connext (`:F:IDENT,COORD`) and full Garmin `190-01007` GFP syntax (`:DA:`, `:D:`, `:R:`, `:A:`, `:AP:`).
#[must_use]
pub fn decode_fpn_route_gfp(
    body: &[u8],
    decode_wp: fn(&str) -> Option<RouteWaypoint>,
) -> ParsedFpnRoute {
    let Ok(text) = core::str::from_utf8(body) else {
        return ParsedFpnRoute::default();
    };
    let clean = text.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    let Some(rest) = clean
        .strip_prefix("FPN/RP:")
        .or_else(|| clean.strip_prefix("FPN/RI:"))
    else {
        return ParsedFpnRoute::default();
    };

    let segments: Vec<&str> = rest.split(':').map(str::trim).collect();
    let mut out = ParsedFpnRoute::default();
    let mut dep_proc: Option<String> = None;
    let mut dep_rwy: Option<String> = None;

    let mut idx = 0usize;
    while idx < segments.len() {
        let seg = segments.get(idx).copied().unwrap_or("");
        if matches!(seg, "DA" | "AA" | "F" | "ON" | "OF")
            && let Some(&val) = segments.get(idx.saturating_add(1))
        {
            push_gfp_segment_waypoints(&mut out.waypoints, seg, val, decode_wp);
            idx = idx.saturating_add(2);
            continue;
        }
        if let Some(&val) = segments.get(idx.saturating_add(1))
            && apply_gfp_tag(seg, val, &mut out, &mut dep_proc, &mut dep_rwy)
        {
            idx = idx.saturating_add(2);
            continue;
        }
        if !seg.is_empty()
            && !is_known_tag(seg)
            && let Some(wp) = decode_wp(seg)
        {
            out.waypoints.push(wp);
        }
        idx = idx.saturating_add(1);
    }

    out.departure_tag = match (dep_proc, dep_rwy) {
        (Some(proc_id), Some(rwy)) => Some(format!("{proc_id} (RWY {rwy})")),
        (Some(proc_id), None) => Some(proc_id),
        (None, Some(rwy)) => Some(format!("RWY {rwy}")),
        (None, None) => None,
    };
    out
}

fn apply_gfp_tag(
    seg: &str,
    val: &str,
    out: &mut ParsedFpnRoute,
    dep_proc: &mut Option<String>,
    dep_rwy: &mut Option<String>,
) -> bool {
    match seg {
        "AL" => {
            if let Some(alt) = normalize_wire_altitude_spec(val)
                && let Some(last) = out.waypoints.last_mut()
                && last.altitude_constraint.is_none()
            {
                last.altitude_constraint = Some(alt);
            }
            true
        }
        "D" if !val.is_empty() => {
            *dep_proc = Some(val.to_owned());
            true
        }
        "R" if !val.is_empty() => {
            *dep_rwy = Some(val.to_owned());
            true
        }
        "A" if !val.is_empty() => {
            out.arrival_tag = Some(val.to_owned());
            true
        }
        "AP" if !val.is_empty() => {
            out.approach_tag = Some(val.to_owned());
            true
        }
        _ => false,
    }
}

fn push_gfp_segment_waypoints(
    out: &mut Vec<RouteWaypoint>,
    tag: &str,
    val: &str,
    decode_wp: fn(&str) -> Option<RouteWaypoint>,
) {
    if val.is_empty() {
        return;
    }
    if let Some(wp) = decode_wp(val) {
        out.push(wp);
        return;
    }
    // Support chained `:F:YKM.V448.GEG` or `:F:KTEB..LENDY` and bare ident `:DA:KPDX` / `:AA:KHIO`.
    if tag == "F" && val.contains('.') {
        for part in val.split('.').map(str::trim).filter(|s| !s.is_empty()) {
            if let Some(wp) = decode_wp(part) {
                out.push(wp);
            } else {
                let (base, alt) = split_altitude_modifier(part);
                if is_clean_bare_ident(base) {
                    out.push(ident_only_waypoint(base, alt));
                }
            }
        }
        return;
    }
    let (base, alt) = split_altitude_modifier(val);
    if is_clean_bare_ident(base) {
        out.push(ident_only_waypoint(base, alt));
    }
}

fn ident_only_waypoint(raw: &str, altitude_constraint: Option<String>) -> RouteWaypoint {
    RouteWaypoint {
        ident: raw.trim().to_ascii_uppercase(),
        latitude_deg: 0.0,
        longitude_deg: 0.0,
        has_coords: false,
        altitude_constraint,
    }
}

/// Splits optional trailing `@...` or `/A...` altitude modifier off a waypoint token.
#[must_use]
pub(super) fn split_altitude_modifier(raw: &str) -> (&str, Option<String>) {
    let trimmed = raw.trim();
    if let Some((base, alt_raw)) = trimmed.split_once('@')
        && !base.trim().is_empty()
        && let Some(alt) = normalize_wire_altitude_spec(alt_raw)
    {
        return (base.trim(), Some(alt));
    }
    if let Some((base, alt_raw)) = trimmed.split_once('/')
        && !base.trim().is_empty()
        && let Some(alt) = normalize_wire_altitude_spec(alt_raw)
    {
        return (base.trim(), Some(alt));
    }
    (trimmed, None)
}

/// Normalizes an EFB or ARINC-style altitude constraint (`2000`, `2000+`, `A2000B`, `2000-4000`, `FL180+`)
/// into canonical form (`"@2000"`, `">=2000"`, `"<=3000"`, `"2000-4000"`).
#[must_use]
pub(super) fn normalize_wire_altitude_spec(raw: &str) -> Option<String> {
    let clean = raw.trim().trim_matches('\'').to_ascii_uppercase();
    if clean.is_empty() {
        return None;
    }
    if let Some((lo_s, hi_s)) = clean.split_once('-').filter(|(a, _)| !a.is_empty())
        && let (Some(lo), Some(hi)) = (parse_altitude_feet(lo_s), parse_altitude_feet(hi_s))
    {
        let (a, b) = if lo <= hi { (lo, hi) } else { (hi, lo) };
        return Some(format!("{a}-{b}"));
    }
    if let Some(feet) = clean
        .strip_prefix(">=")
        .or_else(|| clean.strip_prefix('>'))
        .or_else(|| clean.strip_prefix('+'))
        .or_else(|| clean.strip_suffix('+'))
        .and_then(parse_altitude_feet)
    {
        return Some(format!(">={feet}"));
    }
    if let Some(feet) = clean
        .strip_prefix("<=")
        .or_else(|| clean.strip_prefix('<'))
        .or_else(|| clean.strip_prefix('-'))
        .or_else(|| clean.strip_suffix('-'))
        .or_else(|| clean.strip_suffix('B'))
        .and_then(parse_altitude_feet)
    {
        return Some(format!("<={feet}"));
    }
    if let Some(body) = clean.strip_suffix('A')
        && !body.ends_with('F')
        && let Some(feet) = parse_altitude_feet(body)
    {
        return Some(format!(">={feet}"));
    }
    parse_altitude_feet(&clean).map(|feet| format!("@{feet}"))
}

fn parse_altitude_feet(raw: &str) -> Option<i32> {
    let clean = raw
        .trim()
        .trim_end_matches("FT")
        .trim_end_matches('\'')
        .trim();
    if let Some(fl_str) = clean.strip_prefix("FL") {
        let fl: i32 = fl_str.parse().ok()?;
        return (0..=999).contains(&fl).then_some(fl.saturating_mul(100));
    }
    let body = clean.strip_prefix('A').unwrap_or(clean);
    let feet: i32 = body.parse().ok()?;
    (-2_000..=100_000).contains(&feet).then_some(feet)
}

fn is_clean_bare_ident(token: &str) -> bool {
    let t = token.trim();
    !t.is_empty()
        && t.len() <= 12
        && t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
        && parse_fpn_coord(t).is_none()
}

fn is_known_tag(token: &str) -> bool {
    matches!(
        token,
        "F" | "D" | "A" | "AL" | "ON" | "OF" | "DA" | "AA" | "AP" | "R" | "V" | "N" | "SN" | "C"
    )
}

/// Validates a raw Garmin `FPN/RI:...` payload string per Garmin `190-01007` single-line rules.
///
/// # Errors
///
/// Returns [`FlightDeckError::ConnextRecord`] if `fpn_body` is empty, lacks `FPN/RI:`, or contains
/// control characters / spaces / non-GFP characters.
pub fn validate_fpn_ri_body(fpn_body: &str) -> Result<Vec<u8>, FlightDeckError> {
    let trimmed = fpn_body.trim();
    if !trimmed.starts_with("FPN/RI:") || trimmed.len() <= 7 {
        return Err(FlightDeckError::ConnextRecord {
            reason: "raw GFP flight plan must start with 'FPN/RI:'".to_owned(),
        });
    }
    let valid_chars = trimmed.bytes().all(|b| {
        b.is_ascii_uppercase()
            || b.is_ascii_digit()
            || matches!(b, b':' | b'.' | b',' | b'(' | b')' | b'/' | b'-')
    });
    if !valid_chars {
        return Err(FlightDeckError::ConnextRecord {
            reason: "FPN/RI contains disallowed characters (expected uppercase GFP ASCII)"
                .to_owned(),
        });
    }
    Ok(trimmed.as_bytes().to_vec())
}

/// Extracts an optional `{"fpn_body":"FPN/RI:..."}` field from a UTF-8 JSON object string.
#[must_use]
pub fn parse_raw_fpn_body_json(json: &str) -> Option<String> {
    let trimmed = json.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    let key_idx = trimmed.find("\"fpn_body\"")?;
    let after_key = trimmed.get(key_idx.saturating_add(10)..)?;
    let colon_idx = after_key.find(':')?;
    let after_colon = after_key.get(colon_idx.saturating_add(1)..)?.trim_start();
    let rest = after_colon.strip_prefix('"')?;
    let mut out = String::new();
    let mut escaped = false;
    for ch in rest.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == '"' {
            return (!out.is_empty()).then_some(out);
        }
        out.push(ch);
    }
    None
}
