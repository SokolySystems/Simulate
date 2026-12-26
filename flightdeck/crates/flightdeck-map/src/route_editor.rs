//! Cross-platform EFB route-planning and smart insertion engine shared across native
//! (`simulate-app`, `FlightDeckFFI` / iPadOS / visionOS) and `wasm32` hosts so all
//! clients compute identical insertion order, coordinate labels, and detour geometry.

use great_circle::{LatLon, Sphere};

const AIRPORT_TAIL_DETOUR_RATIO: f64 = 0.72;

/// Classification returned alongside the resolved route insertion index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptimalInsertDisposition {
    /// Route had fewer than 2 waypoints; append to tail.
    Append,
    /// Insert between existing waypoints at `index` (`1..coords.len()`) minimizing detour.
    InsertBetween {
        /// Zero-based insertion index before the successor leg endpoint.
        index: usize,
    },
    /// Destination airport candidate lies well past the final waypoint; append at tail.
    AppendAirportAfterTail,
}

/// Formats decimal degrees as a compact EFB coordinate identifier (e.g. `"40.64N/74.45W"`).
#[must_use]
pub fn format_coordinate_ident(lat_deg: f64, lon_deg: f64) -> String {
    if !lat_deg.is_finite() || !lon_deg.is_finite() {
        return "0.00N/0.00E".to_owned();
    }
    let lat_h = if lat_deg < 0.0 { 'S' } else { 'N' };
    let lon_h = if lon_deg < 0.0 { 'W' } else { 'E' };
    format!(
        "{:.2}{lat_h}/{:.2}{lon_h}",
        lat_deg.clamp(-90.0, 90.0).abs(),
        lon_deg.abs()
    )
}

/// Sanitizes an EFB route chip label while keeping clean coordinate/airport identifiers intact.
#[must_use]
pub fn sanitize_route_ident(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(*c, '_' | '-' | '/' | '.'))
        .take(14)
        .collect::<String>()
        .to_ascii_uppercase();
    if cleaned.is_empty() {
        fallback.to_owned()
    } else {
        cleaned
    }
}

/// Computes the ForeFlight / EFB minimal-detour insertion index for `new`.
///
/// - When `coords.len() < 2`, appends at `coords.len()`.
/// - Otherwise evaluates unsequenced legs from `active_waypoint_index.saturating_sub(1)` onward,
///   picking the leg `(A, B)` minimizing `d(A, P) + d(P, B) - d(A, B)`.
/// - If `is_airport` and tail distance from `coords.last()` is `< best_detour * 0.72`, appends
///   at the tail (`coords.len()`) so destination aerodromes extend past the current terminus.
#[must_use]
pub fn optimal_insertion_index(
    coords: &[LatLon],
    active_waypoint_index: usize,
    new: LatLon,
    is_airport: bool,
    sphere: Sphere,
) -> (usize, OptimalInsertDisposition) {
    if coords.len() < 2 || !new.lat_deg.is_finite() || !new.lon_deg.is_finite() {
        return (coords.len(), OptimalInsertDisposition::Append);
    }
    let start_leg = active_waypoint_index
        .saturating_sub(1)
        .min(coords.len().saturating_sub(2));
    let mut best_idx = coords.len().saturating_sub(1);
    let mut best_detour = f64::INFINITY;
    for (leg_idx, (a, b)) in coords
        .iter()
        .zip(coords.iter().skip(1))
        .enumerate()
        .skip(start_leg)
    {
        let detour =
            sphere.distance_m(*a, new) + sphere.distance_m(new, *b) - sphere.distance_m(*a, *b);
        if detour < best_detour {
            best_detour = detour;
            best_idx = leg_idx.wrapping_add(1);
        }
    }
    if is_airport && let Some(tail) = coords.last() {
        if sphere.distance_m(*tail, new) < best_detour * AIRPORT_TAIL_DETOUR_RATIO {
            return (
                coords.len(),
                OptimalInsertDisposition::AppendAirportAfterTail,
            );
        }
    }
    (
        best_idx,
        OptimalInsertDisposition::InsertBetween { index: best_idx },
    )
}

/// Closest flight-plan leg under a pointer tap/drag in physical texture pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RouteLegHit {
    /// Zero-based leg index (`leg_polylines[leg_index]`).
    pub leg_index: usize,
    /// Insertion index into the route waypoint slice (`leg_index + 1`).
    pub insert_index: usize,
    /// Orthogonal screen distance from the pointer to the leg, in pixels.
    pub distance_px: f32,
    /// Normalized progression along the sampled leg (`0.04..=0.96`).
    pub t: f32,
}

/// Finds the flight-plan leg closest to `cursor_px` within `max_dist_px`, matching the iPad EFB
/// leg-drag hit-test (`t` restricted to `0.04..=0.96` so endpoint fixes still win tap picks).
#[must_use]
pub fn nearest_route_leg_hit(
    leg_polylines: &[Vec<Option<[f32; 2]>>],
    cursor_px: [f32; 2],
    max_dist_px: f32,
) -> Option<RouteLegHit> {
    let [cx, cy] = cursor_px;
    if !cx.is_finite() || !cy.is_finite() || !max_dist_px.is_finite() || max_dist_px <= 0.0 {
        return None;
    }
    let mut best: Option<RouteLegHit> = None;
    for (leg_index, pts) in leg_polylines.iter().enumerate() {
        let sample_count = pts.len().saturating_sub(1);
        if sample_count == 0 {
            continue;
        }
        let denom = sample_count as f32;
        for (step, pair) in pts.windows(2).enumerate() {
            let (Some(&Some([x0, y0])), Some(&Some([x1, y1]))) = (pair.first(), pair.get(1)) else {
                continue;
            };
            let vx = x1 - x0;
            let vy = y1 - y0;
            let len_sq = vx * vx + vy * vy;
            if len_sq < 9.0 {
                continue;
            }
            let local_t = (((cx - x0) * vx + (cy - y0) * vy) / len_sq).clamp(0.0, 1.0);
            let leg_t = (step as f32 + local_t) / denom;
            if !(0.04..=0.96).contains(&leg_t) {
                continue;
            }
            let dist = (cx - (x0 + local_t * vx)).hypot(cy - (y0 + local_t * vy));
            if dist <= max_dist_px && best.is_none_or(|b| dist < b.distance_px) {
                best = Some(RouteLegHit {
                    leg_index,
                    insert_index: leg_index.wrapping_add(1),
                    distance_px: dist,
                    t: leg_t,
                });
            }
        }
    }
    best
}
