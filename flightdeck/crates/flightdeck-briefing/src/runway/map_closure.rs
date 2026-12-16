//! Map-overlay runway closure parsing (whole, partial, daily UTC windows) and line geometry.

use super::parser::normalize_runway_end;
use crate::models::{
    BriefingAttentionItem, BriefingEffectiveTime, BriefingGeoLookup, BriefingHazardCategory,
    BriefingRunwayClosureLine, BriefingRunwaySegment,
};
use serde::{Deserialize, Serialize};

const METRES_PER_FOOT: f64 = 0.3048;
const SECONDS_PER_DAY: i64 = 86_400;

/// Closure shape parsed from an `RWY` or `closedUnsafeNotam` NOTAM for map placement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum MapClosureExtent {
    /// Entire runway closed (`RWY 06/24 CLSD`).
    Whole,
    /// Partial closure shortening the runway from `side` by `length_ft` feet.
    #[serde(rename_all = "camelCase")]
    Partial {
        /// Cardinal side (`N`, `S`, `E`, `W`, `NE`, `NW`, `SE`, `SW`).
        side: String,
        /// Closed distance in feet.
        length_ft: i32,
    },
    /// Closed every day during `[start_minute, end_minute)` UTC minutes of day (wraps past midnight).
    #[serde(rename_all = "camelCase")]
    Daily {
        /// Start minute of day UTC (`0..1440`).
        start_minute: i32,
        /// End minute of day UTC (`0..1440`).
        end_minute: i32,
    },
    /// Partial closure active only during a daily UTC window.
    #[serde(rename_all = "camelCase")]
    PartialDaily {
        /// Cardinal side (`N`, `S`, `E`, `W`, `NE`, `NW`, `SE`, `SW`).
        side: String,
        /// Closed distance in feet.
        length_ft: i32,
        /// Start minute of day UTC (`0..1440`).
        start_minute: i32,
        /// End minute of day UTC (`0..1440`).
        end_minute: i32,
    },
}

/// Paired-runway closure extracted from a NOTAM (`design-briefing-map §5.2`), preserving raw designators.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BriefingMapRunwayClosure {
    /// Source NOTAM item identifier.
    pub item_id: String,
    /// Airport code from the NOTAM.
    pub airport: String,
    /// First runway end token preserving leading zeros (e.g. `"06"`).
    pub end_a: String,
    /// Second runway end token preserving leading zeros (e.g. `"24"`).
    pub end_b: String,
    /// Whole, partial, daily, or partial-daily closure extent.
    pub extent: MapClosureExtent,
}

/// True when two runway end designators refer to the same end (`"06"` == `"6"`, `"6L"` != `"6R"`).
#[must_use]
pub fn same_runway_end(lhs: &str, rhs: &str) -> bool {
    normalize_runway_end(lhs) == normalize_runway_end(rhs)
}

impl BriefingMapRunwayClosure {
    /// Parses a map-overlay runway closure from `encoded_text` or `plain_text` fallback.
    #[must_use]
    pub fn parse(item: &BriefingAttentionItem) -> Option<Self> {
        let eligible = item.notam_keyword.as_deref() == Some("RWY")
            || item.category == BriefingHazardCategory::ClosedUnsafeNotam;
        if !eligible {
            return None;
        }
        parse_closure_text(&item.encoded_text, item)
            .or_else(|| parse_closure_text(&item.plain_text, item))
    }

    /// True when the closure is active at the given Unix timestamp (UTC time-of-day for daily windows).
    #[must_use]
    pub fn is_closed_at_unix(&self, unix_secs: f64) -> bool {
        let (start, end) = match self.extent {
            MapClosureExtent::Daily {
                start_minute,
                end_minute,
            }
            | MapClosureExtent::PartialDaily {
                start_minute,
                end_minute,
                ..
            } => (start_minute, end_minute),
            MapClosureExtent::Whole | MapClosureExtent::Partial { .. } => return true,
        };
        let whole_secs = unix_secs.floor() as i64;
        let now_min = (whole_secs.rem_euclid(SECONDS_PER_DAY) / 60) as i32;
        if start <= end {
            now_min >= start && now_min < end
        } else {
            now_min >= start || now_min < end
        }
    }

    /// Finds the surveyed runway matching `end_a`/`end_b` (in either order, ignoring leading zeros).
    #[must_use]
    pub fn matching_segment<'a>(
        &self,
        segments: &'a [BriefingRunwaySegment],
    ) -> Option<&'a BriefingRunwaySegment> {
        segments.iter().find(|seg| {
            (same_runway_end(&seg.end_a, &self.end_a) && same_runway_end(&seg.end_b, &self.end_b))
                || (same_runway_end(&seg.end_a, &self.end_b)
                    && same_runway_end(&seg.end_b, &self.end_a))
        })
    }

    /// Projects this closure onto a surveyed runway segment at `departure_unix_secs`.
    #[must_use]
    pub fn line_on(
        &self,
        seg: &BriefingRunwaySegment,
        departure_unix_secs: f64,
    ) -> BriefingRunwayClosureLine {
        match &self.extent {
            MapClosureExtent::Whole => BriefingRunwayClosureLine {
                item_id: self.item_id.clone(),
                lon_a: seg.lon_a,
                lat_a: seg.lat_a,
                lon_b: seg.lon_b,
                lat_b: seg.lat_b,
                mark_ends: true,
                scheduled: false,
            },
            MapClosureExtent::Daily { .. } => {
                let closed = self.is_closed_at_unix(departure_unix_secs);
                BriefingRunwayClosureLine {
                    item_id: self.item_id.clone(),
                    lon_a: seg.lon_a,
                    lat_a: seg.lat_a,
                    lon_b: seg.lon_b,
                    lat_b: seg.lat_b,
                    mark_ends: closed,
                    scheduled: !closed,
                }
            }
            MapClosureExtent::Partial { side, length_ft } => {
                partial_line(&self.item_id, seg, side, *length_ft, false)
            }
            MapClosureExtent::PartialDaily {
                side, length_ft, ..
            } => {
                let closed = self.is_closed_at_unix(departure_unix_secs);
                partial_line(&self.item_id, seg, side, *length_ft, !closed)
            }
        }
    }
}

/// Computes placed map closure lines for active (or all) RWY closures via a geo lookup.
#[must_use]
pub fn compute_runway_closure_lines(
    items: &[BriefingAttentionItem],
    departure_unix_secs: f64,
    show_all: bool,
    lookup: &dyn BriefingGeoLookup,
) -> Vec<BriefingRunwayClosureLine> {
    let mut out = Vec::new();
    for item in items {
        let Some(closure) = BriefingMapRunwayClosure::parse(item) else {
            continue;
        };
        if !show_all && !is_effective_at(&item.effective, departure_unix_secs) {
            continue;
        }
        let Some(info) = lookup.lookup_airport(&closure.airport).or_else(|| {
            (closure.airport.len() == 3)
                .then(|| lookup.lookup_airport(&format!("K{}", closure.airport)))
                .flatten()
        }) else {
            continue;
        };
        let Some(seg) = closure.matching_segment(&info.runway_segments) else {
            continue;
        };
        out.push(closure.line_on(seg, departure_unix_secs));
    }
    out
}

fn is_effective_at(effective: &Option<BriefingEffectiveTime>, unix_secs: f64) -> bool {
    let Some(eff) = effective else {
        return true;
    };
    if let Some(start) = eff.start
        && unix_secs < start
    {
        return false;
    }
    if let Some(end) = eff.end
        && unix_secs > end
    {
        return false;
    }
    true
}

fn partial_line(
    item_id: &str,
    seg: &BriefingRunwaySegment,
    side: &str,
    length_ft: i32,
    scheduled: bool,
) -> BriefingRunwayClosureLine {
    let d = core::f64::consts::FRAC_1_SQRT_2;
    let (dx, dy) = match side {
        "N" => (0.0, 1.0),
        "S" => (0.0, -1.0),
        "E" => (1.0, 0.0),
        "W" => (-1.0, 0.0),
        "NE" => (d, d),
        "NW" => (-d, d),
        "SE" => (d, -d),
        _ => (-d, -d),
    };
    let cos_lat = ((seg.lat_a + seg.lat_b) * 0.5).to_radians().cos();
    let ax = seg.lon_a * cos_lat;
    let bx = seg.lon_b * cos_lat;
    let ((from_lon, from_lat), (to_lon, to_lat)) =
        if ax * dx + seg.lat_a * dy >= bx * dx + seg.lat_b * dy {
            ((seg.lon_a, seg.lat_a), (seg.lon_b, seg.lat_b))
        } else {
            ((seg.lon_b, seg.lat_b), (seg.lon_a, seg.lat_a))
        };
    let frac = (f64::from(length_ft) * METRES_PER_FOOT / seg.length_m.max(1.0)).clamp(0.0, 1.0);
    BriefingRunwayClosureLine {
        item_id: item_id.to_owned(),
        lon_a: from_lon,
        lat_a: from_lat,
        lon_b: from_lon + (to_lon - from_lon) * frac,
        lat_b: from_lat + (to_lat - from_lat) * frac,
        mark_ends: false,
        scheduled,
    }
}

fn parse_closure_text(raw: &str, item: &BriefingAttentionItem) -> Option<BriefingMapRunwayClosure> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let upper = trimmed.to_ascii_uppercase();
    if upper.contains("CLSD TO XNG")
        || upper.contains("CLOSED TO XNG")
        || upper.contains("CLSD TO TAXI")
        || upper.contains("CLOSED TO TAXI")
        || upper.contains("CLSD TO TKOF")
        || upper.contains("CLOSED TO TKOF")
        || upper.contains("CLSD TO LDG")
        || upper.contains("CLOSED TO LDG")
    {
        return None;
    }
    let tokens: Vec<String> = upper
        .split_whitespace()
        .map(|s| s.trim_matches([',', ';', '.', '(', ')']).to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    for idx in 0..tokens.len() {
        let Some(tok) = tokens.get(idx) else {
            continue;
        };
        if matches!(tok.as_str(), "RWY" | "RUNWAY")
            && let Some(closure) = try_parse_at(&tokens, idx.wrapping_add(1), item)
        {
            return Some(closure);
        }
    }
    None
}

fn try_parse_at(
    tokens: &[String],
    pair_idx: usize,
    item: &BriefingAttentionItem,
) -> Option<BriefingMapRunwayClosure> {
    let (end_a, end_b) = parse_runway_pair_raw(tokens.get(pair_idx)?)?;
    let after = pair_idx.wrapping_add(1);
    let tok = tokens.get(after)?;
    if matches!(tok.as_str(), "CLSD" | "CLOSED") {
        let extent = parse_daily_after(tokens, after.wrapping_add(1))
            .flatten()
            .map_or(MapClosureExtent::Whole, |(start_minute, end_minute)| {
                MapClosureExtent::Daily {
                    start_minute,
                    end_minute,
                }
            });
        return Some(BriefingMapRunwayClosure {
            item_id: item.id.clone(),
            airport: item.code.clone(),
            end_a,
            end_b,
            extent,
        });
    }
    let side = normalize_compass_side(tok)?;
    let (length_ft, clsd_idx) = parse_partial_length(tokens, after.wrapping_add(1))?;
    if !matches!(
        tokens.get(clsd_idx).map(String::as_str),
        Some("CLSD" | "CLOSED")
    ) {
        return None;
    }
    let extent = match parse_daily_after(tokens, clsd_idx.wrapping_add(1)) {
        Some(Some((start_minute, end_minute))) => MapClosureExtent::PartialDaily {
            side: side.to_owned(),
            length_ft,
            start_minute,
            end_minute,
        },
        Some(None) => return None,
        None => MapClosureExtent::Partial {
            side: side.to_owned(),
            length_ft,
        },
    };
    Some(BriefingMapRunwayClosure {
        item_id: item.id.clone(),
        airport: item.code.clone(),
        end_a,
        end_b,
        extent,
    })
}

fn parse_daily_after(tokens: &[String], idx: usize) -> Option<Option<(i32, i32)>> {
    if tokens.get(idx).map(String::as_str) != Some("DLY") {
        return None;
    }
    let (s, e) = tokens.get(idx.wrapping_add(1))?.split_once('-')?;
    if s.len() != 4 || e.len() != 4 || !s.bytes().chain(e.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    match (minute_of_day(s), minute_of_day(e)) {
        (Some(sm), Some(em)) => Some(Some((sm, em))),
        _ => Some(None),
    }
}

fn minute_of_day(hhmm: &str) -> Option<i32> {
    if hhmm.len() != 4 {
        return None;
    }
    let h = hhmm.get(0..2)?.parse::<i32>().ok()?;
    let m = hhmm.get(2..4)?.parse::<i32>().ok()?;
    ((0..24).contains(&h) && (0..60).contains(&m)).then_some(h * 60 + m)
}

fn parse_partial_length(tokens: &[String], idx: usize) -> Option<(i32, usize)> {
    let tok = tokens.get(idx)?;
    for suffix in ["FEET", "FT"] {
        if let Some(digits) = tok.strip_suffix(suffix)
            && (2..=5).contains(&digits.len())
            && digits.bytes().all(|b| b.is_ascii_digit())
            && let Ok(val) = digits.parse::<i32>()
        {
            return Some((val, idx.wrapping_add(1)));
        }
    }
    if (2..=5).contains(&tok.len())
        && tok.bytes().all(|b| b.is_ascii_digit())
        && tokens
            .get(idx.wrapping_add(1))
            .is_some_and(|u| matches!(u.as_str(), "FT" | "FEET"))
        && let Ok(val) = tok.parse::<i32>()
    {
        return Some((val, idx.wrapping_add(2)));
    }
    None
}

fn normalize_compass_side(tok: &str) -> Option<&'static str> {
    match tok {
        "N" => Some("N"),
        "S" => Some("S"),
        "E" => Some("E"),
        "W" => Some("W"),
        "NE" => Some("NE"),
        "NW" => Some("NW"),
        "SE" => Some("SE"),
        "SW" => Some("SW"),
        _ => None,
    }
}

fn parse_runway_pair_raw(tok: &str) -> Option<(String, String)> {
    let (a, b) = tok.split_once('/')?;
    (is_raw_runway_end(a) && is_raw_runway_end(b)).then(|| (a.to_owned(), b.to_owned()))
}

fn is_raw_runway_end(tok: &str) -> bool {
    let len = tok.len();
    if !(1..=3).contains(&len) {
        return false;
    }
    let digit_len = if tok
        .as_bytes()
        .last()
        .is_some_and(|b| matches!(b, b'L' | b'R' | b'C'))
    {
        len.saturating_sub(1)
    } else {
        len
    };
    if !(1..=2).contains(&digit_len) {
        return false;
    }
    tok.get(0..digit_len)
        .and_then(|d| d.parse::<u8>().ok())
        .is_some_and(|num| (1..=36).contains(&num))
}
