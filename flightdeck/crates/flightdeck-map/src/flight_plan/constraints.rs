//! Altitude constraint parsers (`WaypointAltitudeConstraint` + CIFP tag min/max extractor)
//! and ASCII route identifier normalization.

use super::models::WaypointAltitudeConstraint;

/// Normalizes `raw` to uppercase ASCII route tokens, returning `None` if unsupported characters appear.
#[must_use]
pub fn normalize_ascii_route_ident(raw: &str) -> Option<String> {
    let mut output = String::with_capacity(raw.len());
    for ch in raw.chars() {
        let code = ch as u32;
        match code {
            65..=90 | 48..=57 | 43 | 44 | 45 | 46 | 47 | 64 | 34 | 39 | 60 | 61 | 62 => {
                output.push(ch);
            }
            0x00B0 | 0x00BA => output.push('°'),
            0x201C | 0x201D | 0x2033 => output.push('"'),
            97..=122 => output.push(ch.to_ascii_uppercase()),
            9 | 10 | 13 | 32 => output.push(' '),
            0x2265 => output.push_str(">="),
            0x2264 => output.push_str("<="),
            0x2013 | 0x2014 => output.push('-'),
            0x2018 | 0x2019 | 0x2032 => output.push('\''),
            _ => return None,
        }
    }
    Some(output)
}

/// Parses pilot-entered or wire/FPL-encoded altitude constraints
/// (`2000`, `2000'`, `≥2000'`, `>=2000`, `2000+`, `2000A`, `≤3000'`, `<=3000`, `3000-`, `3000B`, `2000-4000`, `FL180+`).
#[must_use]
pub fn parse_altitude_constraint(raw: &str) -> Option<WaypointAltitudeConstraint> {
    let mut clean = raw
        .trim()
        .to_ascii_uppercase()
        .replace('≥', ">=")
        .replace('≤', "<=")
        .replace(['–', '—'], "-")
        .replace(['’', '′'], "'");
    if let Some(rest) = clean.strip_prefix("ALT:") {
        clean = rest.trim().to_owned();
    }
    if let Some(rest) = clean.strip_prefix('@') {
        clean = rest.trim().to_owned();
    }
    if clean.is_empty() {
        return None;
    }

    if let Some((lo_str, hi_str)) = split_non_leading_delim(&clean, "-")
        && let (Some(lo), Some(hi)) = (parse_altitude_feet(lo_str), parse_altitude_feet(hi_str))
    {
        return Some(WaypointAltitudeConstraint::Between {
            lower_feet: lo.min(hi),
            upper_feet: lo.max(hi),
        });
    }
    if let Some((lo_str, hi_str)) = split_non_leading_delim(&clean, "..")
        && let (Some(lo), Some(hi)) = (parse_altitude_feet(lo_str), parse_altitude_feet(hi_str))
    {
        return Some(WaypointAltitudeConstraint::Between {
            lower_feet: lo.min(hi),
            upper_feet: lo.max(hi),
        });
    }

    for prefix in [">=", ">", "+"] {
        if let Some(rest) = clean.strip_prefix(prefix)
            && let Some(ft) = parse_altitude_feet(rest)
        {
            return Some(WaypointAltitudeConstraint::AtOrAbove { feet: ft });
        }
    }
    if let Some(rest) = clean.strip_suffix('+')
        && let Some(ft) = parse_altitude_feet(rest)
    {
        return Some(WaypointAltitudeConstraint::AtOrAbove { feet: ft });
    }
    if !clean.ends_with("FA")
        && let Some(rest) = clean.strip_suffix('A')
        && let Some(ft) = parse_altitude_feet(rest)
    {
        return Some(WaypointAltitudeConstraint::AtOrAbove { feet: ft });
    }

    for prefix in ["<=", "<", "-"] {
        if let Some(rest) = clean.strip_prefix(prefix)
            && let Some(ft) = parse_altitude_feet(rest)
        {
            return Some(WaypointAltitudeConstraint::AtOrBelow { feet: ft });
        }
    }
    if let Some(rest) = clean.strip_suffix('-').or_else(|| clean.strip_suffix('B'))
        && let Some(ft) = parse_altitude_feet(rest)
    {
        return Some(WaypointAltitudeConstraint::AtOrBelow { feet: ft });
    }

    parse_altitude_feet(&clean).map(|ft| WaypointAltitudeConstraint::At { feet: ft })
}

/// Parses `(min_ft, max_ft)` from CIFP `altitude_constraint_tag` (`+11000 FT`, `-10000 FT`, `6200 FT-10000 FT`, `FL180`, `@2000' · FAF`).
#[must_use]
pub fn parse_altitude_constraint_feet(tag: &str) -> (Option<f64>, Option<f64>) {
    let cleaned = tag.to_ascii_uppercase();
    if cleaned.trim().is_empty() {
        return (None, None);
    }
    let mut min_ft: Option<f64> = None;
    let mut max_ft: Option<f64> = None;

    for raw_seg in cleaned.split('·') {
        let seg = raw_seg.trim();
        if seg.is_empty()
            || matches!(seg, "IAF" | "FAF" | "MAPT" | "MISSED" | "MA")
            || seg.ends_with(" KT")
        {
            continue;
        }
        if !seg.starts_with('-')
            && let Some((left, right)) = seg.split_once('-')
            && let (Some(lo), Some(hi)) = (parse_single_alt_f64(left), parse_single_alt_f64(right))
        {
            let low = lo.min(hi);
            let high = lo.max(hi);
            min_ft = Some(min_ft.map_or(low, |m| m.max(low)));
            max_ft = Some(max_ft.map_or(high, |m| m.min(high)));
            continue;
        }
        if let Some(rest) = seg.strip_prefix('@') {
            if let Some(v) = parse_single_alt_f64(rest) {
                min_ft = Some(v);
                max_ft = Some(v);
            }
        } else if let Some(rest) = seg.strip_prefix('+') {
            if let Some(v) = parse_single_alt_f64(rest) {
                min_ft = Some(min_ft.map_or(v, |m| m.max(v)));
            }
        } else if let Some(rest) = seg.strip_prefix('-') {
            if let Some(v) = parse_single_alt_f64(rest) {
                max_ft = Some(max_ft.map_or(v, |m| m.min(v)));
            }
        } else if let Some(rest) = seg.strip_prefix("MEA ") {
            if let Some(v) = parse_single_alt_f64(rest) {
                min_ft = Some(min_ft.map_or(v, |m| m.max(v)));
            }
        } else if let Some(v) = parse_single_alt_f64(seg) {
            min_ft = Some(min_ft.map_or(v, |m| m.max(v)));
        }
    }
    (min_ft, max_ft)
}

fn split_non_leading_delim<'a>(s: &'a str, delim: &str) -> Option<(&'a str, &'a str)> {
    let idx = s.find(delim)?;
    if idx == 0 {
        return None;
    }
    let left = s.get(..idx)?;
    let right = s.get(idx.wrapping_add(delim.len())..)?;
    Some((left, right))
}

fn parse_altitude_feet(raw: &str) -> Option<i32> {
    let mut body = raw.trim().replace('\'', "");
    if let Some(rest) = body.strip_suffix("FT") {
        body = rest.trim().to_owned();
    }
    if let Some(rest) = body.strip_prefix("FL")
        && let Ok(fl) = rest.parse::<i32>()
        && (0..=999).contains(&fl)
    {
        return Some(fl * 100);
    }
    if let Some(rest) = body.strip_prefix('A')
        && !rest.is_empty()
        && rest.bytes().all(|b| b.is_ascii_digit())
    {
        body = rest.to_owned();
    }
    let ft = body.parse::<i32>().ok()?;
    ((-2_000)..=100_000).contains(&ft).then_some(ft)
}

fn parse_single_alt_f64(raw: &str) -> Option<f64> {
    let upper = raw.to_ascii_uppercase();
    let stripped = upper.replace("FT", "").replace("FL", "").replace('\'', "");
    let val = stripped.trim().parse::<f64>().ok()?;
    if upper.contains("FL") {
        Some(val * 100.0)
    } else {
        Some(val)
    }
}
