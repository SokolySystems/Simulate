//! Spatial anchoring (surveyed runway + airport/navdata fallback), route projection, and factual badges.

use crate::geojson::airport_key;
use crate::models::{
    BriefingAirportInfo, BriefingAttentionItem, BriefingFlightPhase, BriefingGeoLookup,
    BriefingGeometry, BriefingHazardCategory, BriefingProjectedItem, BriefingRouteWaypoint,
    BriefingRunwaySegment, BriefingStopAnchor,
};
use crate::ngb::geometry::great_circle_nm_and_bearing;
use crate::ngb::notam::same_airport;

/// Extracts a normalized runway designator token (e.g. `"11/29"`, `"04R"`, `"22L"`) from NOTAM text.
#[must_use]
pub fn extract_runway_token(text: &str) -> Option<String> {
    let upper = text.to_ascii_uppercase();
    let tokens: Vec<&str> = upper
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '/')
        .filter(|s| !s.is_empty())
        .collect();
    for (idx, &tok) in tokens.iter().enumerate() {
        if matches!(tok, "RWY" | "RWYS")
            && let Some(&next) = tokens.get(idx.wrapping_add(1))
            && is_runway_designator(next)
        {
            return Some(next.to_owned());
        }
    }
    None
}

fn is_runway_designator(tok: &str) -> bool {
    if let Some((a, b)) = tok.split_once('/') {
        return is_single_end_designator(a) && is_single_end_designator(b);
    }
    is_single_end_designator(tok)
}

fn is_single_end_designator(tok: &str) -> bool {
    if !(2..=3).contains(&tok.len()) {
        return false;
    }
    let Some(digits) = tok.get(0..2) else {
        return false;
    };
    let Ok(num) = digits.parse::<u8>() else {
        return false;
    };
    if !(1..=36).contains(&num) {
        return false;
    }
    matches!(tok.as_bytes().get(2), None | Some(b'L' | b'R' | b'C'))
}

/// Resolves a deterministic 3D camera anchor for `item`, preferring surveyed runway segments.
#[must_use]
pub fn anchor_item(
    item: &BriefingAttentionItem,
    lookup: &dyn BriefingGeoLookup,
) -> Option<BriefingStopAnchor> {
    if !item.code.is_empty()
        && let Some(airport) = lookup.lookup_airport(&item.code)
        && let Some(anchor) = try_anchor_on_runway(item, &airport)
    {
        return Some(anchor);
    }

    if let (Some(lat), Some(lon)) = (item.latitude_deg, item.longitude_deg) {
        let radius_nm = match &item.geometry {
            Some(BriefingGeometry::Circle { radius_nm, .. }) => Some(*radius_nm),
            Some(BriefingGeometry::Polygon { ring_lon_lat }) => {
                Some(polygon_radius_nm(lat, lon, ring_lon_lat))
            }
            _ => None,
        };
        return Some(BriefingStopAnchor {
            latitude_deg: lat,
            longitude_deg: lon,
            radius_nm,
            preferred_bearing_deg: None,
            is_runway_anchor: false,
            matched_runway_label: None,
        });
    }

    if !item.code.is_empty() {
        if let Some(airport) = lookup.lookup_airport(&item.code) {
            return Some(BriefingStopAnchor {
                latitude_deg: airport.latitude_deg,
                longitude_deg: airport.longitude_deg,
                radius_nm: Some(2.0),
                preferred_bearing_deg: None,
                is_runway_anchor: false,
                matched_runway_label: None,
            });
        }
        if let Some((lat, lon)) = lookup.lookup_point(&item.code) {
            return Some(BriefingStopAnchor {
                latitude_deg: lat,
                longitude_deg: lon,
                radius_nm: Some(3.0),
                preferred_bearing_deg: None,
                is_runway_anchor: false,
                matched_runway_label: None,
            });
        }
    }
    None
}

fn try_anchor_on_runway(
    item: &BriefingAttentionItem,
    airport: &BriefingAirportInfo,
) -> Option<BriefingStopAnchor> {
    let rwy_tok = extract_runway_token(&item.encoded_text)
        .or_else(|| extract_runway_token(&item.plain_text))?;
    let seg = find_matching_runway(&rwy_tok, &airport.runway_segments)?;
    let mid_lat = 0.5 * (seg.lat_a + seg.lat_b);
    let mid_lon = 0.5 * (seg.lon_a + seg.lon_b);
    let (_, bearing) = great_circle_nm_and_bearing(seg.lat_a, seg.lon_a, seg.lat_b, seg.lon_b);
    let radius_nm = (seg.length_m / 1852.0).max(0.6) * 0.75;
    Some(BriefingStopAnchor {
        latitude_deg: mid_lat,
        longitude_deg: mid_lon,
        radius_nm: Some(radius_nm),
        preferred_bearing_deg: Some(bearing),
        is_runway_anchor: true,
        matched_runway_label: Some(format!("{}/{}", seg.end_a, seg.end_b)),
    })
}

fn find_matching_runway<'a>(
    token: &str,
    segments: &'a [BriefingRunwaySegment],
) -> Option<&'a BriefingRunwaySegment> {
    if let Some((a, b)) = token.split_once('/') {
        for seg in segments {
            let ea = seg.end_a.to_ascii_uppercase();
            let eb = seg.end_b.to_ascii_uppercase();
            if (ea == a && eb == b) || (ea == b && eb == a) {
                return Some(seg);
            }
        }
    }
    let single = token.split('/').next().unwrap_or(token);
    segments.iter().find(|seg| {
        seg.end_a.eq_ignore_ascii_case(single) || seg.end_b.eq_ignore_ascii_case(single)
    })
}

fn polygon_radius_nm(center_lat: f64, center_lon: f64, ring: &[[f64; 2]]) -> f64 {
    let mut max_nm = 2.0_f64;
    for &[lon, lat] in ring {
        let (d, _) = great_circle_nm_and_bearing(center_lat, center_lon, lat, lon);
        if d > max_nm {
            max_nm = d;
        }
    }
    max_nm.clamp(1.5, 45.0)
}

/// Anchors every item, preserving order.
#[must_use]
pub fn anchor_all(
    items: &[BriefingAttentionItem],
    lookup: &dyn BriefingGeoLookup,
) -> Vec<(String, Option<BriefingStopAnchor>)> {
    items
        .iter()
        .map(|item| (item.id.clone(), anchor_item(item, lookup)))
        .collect()
}

/// Projects all parsed briefing items onto the planned route and builds authoritative `factual_badges`.
#[must_use]
pub fn project_items(
    items: &[BriefingAttentionItem],
    route: &[BriefingRouteWaypoint],
    key_airports: &[String],
    cruise_altitude_ft: Option<i32>,
    lookup: &dyn BriefingGeoLookup,
) -> Vec<BriefingProjectedItem> {
    let dep = key_airports.first().map(String::as_str);
    let dest = key_airports.get(1).map(String::as_str);
    let total_route_nm = total_route_length_nm(route);

    items
        .iter()
        .map(|item| {
            let anchor = anchor_item(item, lookup);
            let mut best_along = None;
            let mut best_cross = None;
            let mut best_brg = None;

            if let Some(anch) = &anchor
                && route.len() >= 2
            {
                let proj = project_point_onto_route(anch.latitude_deg, anch.longitude_deg, route);
                best_along = Some(proj.0);
                best_cross = Some(proj.1);
                best_brg = Some(proj.2);
            }

            let mut enriched_anchor = anchor;
            let allow_leg_bearing = !matches!(
                item.category,
                BriefingHazardCategory::Metar
                    | BriefingHazardCategory::Taf
                    | BriefingHazardCategory::WeatherAdvisory
                    | BriefingHazardCategory::Tfr
            ) && !item.sections.iter().any(|s| s == "uoa")
                && !crate::runway::is_special_security_airspace(item);
            if let Some(anch) = &mut enriched_anchor
                && anch.preferred_bearing_deg.is_none()
                && allow_leg_bearing
            {
                anch.preferred_bearing_deg = best_brg;
            }

            let phase = classify_phase(item, dep, dest, best_along, total_route_nm);
            let altitude_conflict = has_altitude_conflict(item, cruise_altitude_ft);
            let factual_badges =
                extract_factual_badges(item, enriched_anchor.as_ref(), altitude_conflict);
            let (decoded_text, decoded_fields) =
                crate::decode::decode_briefing_item(item, best_along, best_cross);

            BriefingProjectedItem {
                item: item.clone(),
                anchor: enriched_anchor,
                phase,
                along_track_nm: best_along,
                cross_track_nm: best_cross,
                leg_bearing_deg: best_brg,
                altitude_conflict,
                factual_badges,
                decoded_text,
                decoded_fields,
            }
        })
        .collect()
}

fn total_route_length_nm(route: &[BriefingRouteWaypoint]) -> f64 {
    let mut sum = 0.0_f64;
    for pair in route.windows(2) {
        if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
            sum += great_circle_nm_and_bearing(
                a.latitude_deg,
                a.longitude_deg,
                b.latitude_deg,
                b.longitude_deg,
            )
            .0;
        }
    }
    sum
}

fn project_point_onto_route(
    lat: f64,
    lon: f64,
    route: &[BriefingRouteWaypoint],
) -> (f64, f64, f64) {
    let mut cum_nm = 0.0_f64;
    let mut best_abs_cross = f64::MAX;
    let mut best_along = 0.0_f64;
    let mut best_brg = 0.0_f64;

    let cos_ref = lat.to_radians().cos().abs().max(0.2);
    for pair in route.windows(2) {
        let (Some(a), Some(b)) = (pair.first(), pair.get(1)) else {
            continue;
        };
        let (seg_len, seg_brg) = great_circle_nm_and_bearing(
            a.latitude_deg,
            a.longitude_deg,
            b.latitude_deg,
            b.longitude_deg,
        );
        if seg_len < 1e-4 {
            continue;
        }
        let ax = (a.longitude_deg - lon) * 60.0 * cos_ref;
        let ay = (a.latitude_deg - lat) * 60.0;
        let bx = (b.longitude_deg - lon) * 60.0 * cos_ref;
        let by = (b.latitude_deg - lat) * 60.0;
        let vx = bx - ax;
        let vy = by - ay;
        let denom = vx * vx + vy * vy;
        let t = if denom > 1e-8 {
            (-(ax * vx + ay * vy) / denom).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let px = ax + t * vx;
        let py = ay + t * vy;
        let cross_nm = (px * px + py * py).sqrt();
        if cross_nm < best_abs_cross {
            best_abs_cross = cross_nm;
            best_along = cum_nm + t * seg_len;
            best_brg = seg_brg;
        }
        cum_nm += seg_len;
    }
    (best_along, best_abs_cross, best_brg)
}

fn classify_phase(
    item: &BriefingAttentionItem,
    dep: Option<&str>,
    dest: Option<&str>,
    along_nm: Option<f64>,
    total_nm: f64,
) -> BriefingFlightPhase {
    if let Some(d) = dep
        && !item.code.is_empty()
        && same_airport(d, &item.code)
        && item.category != BriefingHazardCategory::Taf
    {
        return BriefingFlightPhase::Departure;
    }
    if let Some(d) = dest
        && !item.code.is_empty()
        && same_airport(d, &item.code)
    {
        return BriefingFlightPhase::Destination;
    }
    if let Some(along) = along_nm
        && total_nm > 1.0
    {
        let frac = (along / total_nm).clamp(0.0, 1.0);
        return if frac <= 0.12 {
            BriefingFlightPhase::Departure
        } else if frac <= 0.28 {
            BriefingFlightPhase::Climb
        } else if frac >= 0.90 {
            BriefingFlightPhase::Destination
        } else if frac >= 0.78 {
            BriefingFlightPhase::Approach
        } else if frac >= 0.65 {
            BriefingFlightPhase::Descent
        } else {
            BriefingFlightPhase::Enroute
        };
    }
    BriefingFlightPhase::Enroute
}

/// True when `cruise_altitude_ft` overlaps the item's vertical extent within `±1,000 ft`.
#[must_use]
pub fn has_altitude_conflict(
    item: &BriefingAttentionItem,
    cruise_altitude_ft: Option<i32>,
) -> bool {
    let Some(cruise) = cruise_altitude_ft else {
        return false;
    };
    let Some(alt) = &item.altitude else {
        return false;
    };
    // A partially reported band cannot rule out a cruise-level encounter on its open side.
    alt.lower_ft
        .is_none_or(|lower| cruise >= lower.saturating_sub(1000))
        && alt
            .upper_ft
            .is_none_or(|upper| cruise <= upper.saturating_add(1000))
}

/// Extracts tamper-proof deterministic badges for display in tour stops and Q&A.
#[must_use]
pub fn extract_factual_badges(
    item: &BriefingAttentionItem,
    anchor: Option<&BriefingStopAnchor>,
    altitude_conflict: bool,
) -> Vec<String> {
    let mut badges = Vec::new();
    badges.push(item.category.short_label().to_owned());
    if !item.code.is_empty() {
        badges.push(airport_key(&item.code));
    }
    if let Some(anch) = anchor
        && let Some(rwy) = &anch.matched_runway_label
    {
        badges.push(format!("RWY {rwy}"));
    } else if let Some(rwy) = extract_runway_token(&item.encoded_text) {
        badges.push(format!("RWY {rwy}"));
    }
    let upper = item.encoded_text.to_ascii_uppercase();
    for flag in ["CLSD", "U/S", "NOT AVBL", "THR DSPLCD", "FICON", "OTS"] {
        if upper.contains(flag) {
            badges.push(flag.to_owned());
            break;
        }
    }
    if let Some(cat) = &item.flight_category {
        badges.push(cat.clone());
    }
    if let Some(alt_label) = &item.altitude_label {
        badges.push(alt_label.clone());
    }
    if altitude_conflict {
        badges.push("ALT CONFLICT".to_owned());
    }
    badges
}
