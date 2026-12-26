//! Shared viewport GeoJSON generation and nearest-airport picking over
//! [`flightbag::AirportDatabase`] plus supplemental ad-hoc airports, reusing
//! [`crate::navdata::geojson`].

use std::collections::HashSet;

use flightbag::{AirportDatabase, AirportRecord};
use great_circle::{LatLon, Sphere};

use super::geojson::build_aero_points_geojson;
use super::simwpt::{
    FLAG_APT_CROSS_RUNWAY, FLAG_APT_HARD_SURFACE, FLAG_APT_HAS_BEACON, FLAG_APT_HAS_LIGHTING,
    FLAG_APT_TOWERED, NavPointKind, NavPointRecord,
};
use super::symbology::{
    AeroChartStyle, ClassifiedNavFeature, classify_record, select_viewport_features,
};

/// Nearest airport returned by screen/geodetic EFB picking.
#[derive(Clone, Debug, PartialEq)]
pub struct PickedAirport {
    /// Primary ICAO or FAA identifier.
    pub ident: String,
    /// Descriptive airport name.
    pub name: String,
    /// Reference point latitude in degrees.
    pub lat_deg: f64,
    /// Reference point longitude in degrees.
    pub lon_deg: f64,
    /// Surface distance from query coordinate, metres.
    pub distance_m: f64,
}

/// Converts an [`AirportRecord`] into a [`NavPointRecord`] so [`select_viewport_features`] and
/// [`build_aero_points_geojson`] drive desktop and Web/WASM EFB maps identically to iPad EFB.
#[must_use]
pub fn record_to_nav_point(apt: &AirportRecord) -> NavPointRecord {
    let mut flags = 0_u32;
    if apt.towered {
        flags |= FLAG_APT_TOWERED;
    }
    if apt.hard_surface {
        flags |= FLAG_APT_HARD_SURFACE;
    }
    if apt.towered || (apt.tier as u8) <= 2 {
        flags |= FLAG_APT_HAS_BEACON;
    }
    if apt.runways.iter().any(|r| r.is_lighted()) {
        flags |= FLAG_APT_HAS_LIGHTING;
    }
    let prim = apt
        .runways
        .iter()
        .max_by(|a, b| a.length_m.total_cmp(&b.length_m))
        .and_then(|r| r.ends.first())
        .map(|e| (f64::from(e.true_heading_deg).rem_euclid(180.0).round() as u16) % 180);
    let mut aux0 = prim.unwrap_or(0x1FF);
    if let Some(p) = prim {
        let cross = apt.runways.iter().find_map(|r| {
            let hdg = r
                .ends
                .first()
                .map(|e| (f64::from(e.true_heading_deg).rem_euclid(180.0).round() as u16) % 180)?;
            let diff = hdg.abs_diff(p).min(180_u16.saturating_sub(hdg.abs_diff(p)));
            (diff >= 25).then_some(hdg)
        });
        if let Some(ch) = cross {
            flags |= FLAG_APT_CROSS_RUNWAY;
            let step = (ch.wrapping_add(7) / 15) % 12;
            aux0 |= (step & 0x7F) << 9;
        }
    }
    let longest_ft = (f64::from(apt.longest_runway_m) * 3.280_839_9)
        .round()
        .clamp(0.0, f64::from(u16::MAX)) as u16;
    let aux1 = (longest_ft.wrapping_add(50)) / 100;
    NavPointRecord {
        ident: apt.ids.primary.as_str().to_owned(),
        kind: NavPointKind::Airport,
        state: apt.region_code.as_str().to_owned(),
        name: apt.name.to_string(),
        lat_deg: apt.lat_deg,
        lon_deg: apt.lon_deg,
        flags,
        aux0,
        aux1,
    }
}

/// Builds a zoom-decluttered GeoJSON `FeatureCollection` over built-in and `extra_airports`
/// inside `(min_lat, min_lon, max_lat, max_lon)`.
#[must_use]
pub fn builtin_airports_viewport_geojson(
    bbox: (f64, f64, f64, f64),
    zoom: f64,
    extra_airports: &[AirportRecord],
    chart_style: AeroChartStyle,
    opaque_paper_chart: bool,
) -> String {
    let db = flightbag_airports::builtin();
    let recs = collect_bbox_records(db, extra_airports, bbox);
    let refs: Vec<&NavPointRecord> = recs.iter().collect();
    let kept = select_viewport_features(&refs, zoom, opaque_paper_chart, chart_style, db);
    build_aero_points_geojson(&kept, None, Some(db))
}

/// Picks the most prominent/nearest airport within `max_radius_m` of `point = (lat_deg, lon_deg)`.
#[must_use]
pub fn pick_nearest_builtin_airport(
    point: (f64, f64),
    max_radius_m: f64,
    zoom: f64,
    extra_airports: &[AirportRecord],
) -> Option<PickedAirport> {
    let (lat_deg, lon_deg) = point;
    if !lat_deg.is_finite()
        || !lon_deg.is_finite()
        || !max_radius_m.is_finite()
        || max_radius_m <= 0.0
    {
        return None;
    }
    let here = LatLon::new(lat_deg, lon_deg);
    let around = Sphere::EARTH.bounds(here, max_radius_m.min(super::MAX_PICK_RADIUS_M));
    let (west_deg, east_deg) = around.wrapped_sides_deg();
    let bbox = (around.south_deg, west_deg, around.north_deg, east_deg);
    let db = flightbag_airports::builtin();
    let recs = collect_bbox_records(db, extra_airports, bbox);
    let max_tier = max_tier_for_zoom(zoom);
    let mut best: Option<(ClassifiedNavFeature, f64, f64)> = None;
    for rec in &recs {
        let feat = classify_record(rec, db, AeroChartStyle::Base);
        if feat.tier > max_tier {
            continue;
        }
        let dist_m = Sphere::EARTH.distance_m(here, feat.position());
        if dist_m > max_radius_m {
            continue;
        }
        let score = dist_m + f64::from(feat.priority) * 18.0;
        if best.as_ref().is_none_or(|&(_, _, s)| score < s) {
            best = Some((feat, dist_m, score));
        }
    }
    best.map(|(feat, distance_m, _)| PickedAirport {
        ident: feat.ident,
        name: feat.name,
        lat_deg: feat.lat_deg,
        lon_deg: feat.lon_deg,
        distance_m,
    })
}

fn collect_bbox_records(
    db: &AirportDatabase,
    extra_airports: &[AirportRecord],
    (min_lat, min_lon, max_lat, max_lon): (f64, f64, f64, f64),
) -> Vec<NavPointRecord> {
    let mut seen: HashSet<String> = HashSet::with_capacity(extra_airports.len().wrapping_add(16));
    let mut out = Vec::new();
    for apt in extra_airports {
        let code = apt.ids.primary.as_str().to_ascii_uppercase();
        if in_bbox(apt.lat_deg, apt.lon_deg, min_lat, min_lon, max_lat, max_lon)
            && seen.insert(code)
        {
            out.push(record_to_nav_point(apt));
        }
    }
    for apt in db.records() {
        if !in_bbox(apt.lat_deg, apt.lon_deg, min_lat, min_lon, max_lat, max_lon) {
            continue;
        }
        let code = apt.ids.primary.as_str().to_ascii_uppercase();
        if !seen.contains(&code) {
            out.push(record_to_nav_point(apt));
        }
    }
    out
}

fn in_bbox(lat: f64, lon: f64, min_lat: f64, min_lon: f64, max_lat: f64, max_lon: f64) -> bool {
    if lat < min_lat || lat > max_lat {
        return false;
    }
    if min_lon <= max_lon {
        lon >= min_lon && lon <= max_lon
    } else {
        lon >= min_lon || lon <= max_lon
    }
}

const fn max_tier_for_zoom(zoom: f64) -> u8 {
    if zoom < 6.5 {
        2
    } else if zoom < 8.2 {
        3
    } else {
        4
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn viewport_geojson_includes_kewr_and_kdov_and_nearest_pick_resolves_kdov() {
        let json = builtin_airports_viewport_geojson(
            (38.5, -76.5, 41.2, -73.5),
            10.5,
            &[],
            AeroChartStyle::Base,
            false,
        );
        assert!(json.contains("\"ident\":\"KEWR\""));
        assert!(json.contains("\"ident\":\"KDOV\""));
        assert!(json.contains("\"icon_id\":\"aero:apt_"));
        let picked = pick_nearest_builtin_airport((39.1295, -75.4660), 15_000.0, 10.5, &[]);
        assert_eq!(picked.map(|p| p.ident), Some("KDOV".to_owned()));
    }

    #[test]
    fn an_airport_across_the_date_line_is_picked() {
        let near_the_line: Vec<&AirportRecord> = flightbag_airports::builtin()
            .records()
            .iter()
            .filter(|record| record.lon_deg.abs() > 179.0 && record.lat_deg.abs() < 60.0)
            .collect();
        assert!(!near_the_line.is_empty());
        for record in near_the_line {
            let place = LatLon::new(record.lat_deg, record.lon_deg);
            let other_side = LatLon::new(record.lat_deg, -179.999_f64.copysign(record.lon_deg));
            let beyond = (other_side.lat_deg, -other_side.lon_deg);
            let reach_m = Sphere::EARTH.distance_m(place, LatLon::new(beyond.0, beyond.1)) + 100.0;
            assert!(
                pick_nearest_builtin_airport(beyond, reach_m, 14.0, &[]).is_some(),
                "{} from {beyond:?}",
                record.ids.primary.as_str()
            );
        }
    }
}
