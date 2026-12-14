//! True-to-scale ground-draped IAC runway polygons (casing, usable pavement, displaced
//! thresholds, landing threshold bars, and EMAS/stopway overruns) and surveyed runway segment
//! serialization for FAA Airport Diagram georeferencing.

use flightbag::{AirportRecord, LandingRunwayGeometry, VerticalDatum};
use flightdeck_link::planet::{Geodetic, LocalFrame, ecef_to_geodetic, geodetic_to_ecef};

/// Appends true-to-scale ground-draped IAC polygon features and EMAS/stopway overruns for
/// `airport` into the `airport_runways` GeoJSON feature stream.
pub(crate) fn append_iac_polygon_features(
    out: &mut String,
    first: &mut bool,
    airport: &AirportRecord,
    is_dest: bool,
    datum: VerticalDatum,
) {
    let code = airport.ids.primary.as_str();
    let dest_flag = usize::from(is_dest);
    let towered_flag = usize::from(airport.towered);
    let has_paved = airport.runways.iter().any(|r| !r.surface.is_unpaved());
    if !has_paved {
        return;
    }
    let Some(rwy_tier) = crate::navdata::symbology::airport_runway_crossover_tier(airport) else {
        return;
    };

    let overruns = super::runways_overruns::stopway_overrun_polygons(airport);
    if !overruns.is_empty() {
        for (idx, ring) in overruns.iter().enumerate() {
            append_ring_polygon_feature(
                out,
                first,
                &format!("emas:{code}:{idx}"),
                "emas",
                dest_flag,
                towered_flag,
                ring,
            );
        }
        super::runways_markings::append_emas_chevrons(
            out,
            first,
            airport,
            datum,
            dest_flag,
            towered_flag,
            &overruns,
        );
    }

    for rwy in &airport.runways {
        if rwy.surface.is_unpaved() {
            continue;
        }
        let [end_a, end_b] = &rwy.ends;
        let Some(geom) = airport.landing_runway(end_a.designator.as_str(), datum) else {
            continue;
        };
        append_single_runway_polygons(
            out,
            first,
            (
                code,
                rwy.id.as_str(),
                end_a.designator.as_str(),
                end_b.designator.as_str(),
            ),
            &geom,
            (dest_flag, towered_flag, rwy_tier),
        );
    }
}

fn append_single_runway_polygons(
    out: &mut String,
    first: &mut bool,
    (code, rwy_id, desig_a, desig_b): (&str, &str, &str, &str),
    geom: &LandingRunwayGeometry,
    (dest_flag, towered_flag, rwy_tier): (usize, usize, u8),
) {
    let a_ecef = geodetic_to_ecef(&Geodetic::from_degrees(
        geom.pavement_start.latitude_deg,
        geom.pavement_start.longitude_deg,
        0.0,
    ));
    let b_ecef = geodetic_to_ecef(&Geodetic::from_degrees(
        geom.far_end.latitude_deg,
        geom.far_end.longitude_deg,
        0.0,
    ));
    let chord = b_ecef - a_ecef;
    let len_m = chord.length();
    if len_m < 25.0 {
        return;
    }
    let fwd = chord / len_m;
    let mid = ecef_to_geodetic(0.5 * (a_ecef + b_ecef));
    let right = fwd.cross(LocalFrame::at(&mid).up()).normalize_or_zero();
    let width_m = geom.width_m.max(18.0);
    let half_w = width_m * 0.5;
    let disp_a = geom.displaced_threshold_m.max(0.0);
    let disp_b = geom.reciprocal_displaced_m.max(0.0);
    let has_split = disp_a + disp_b + 10.0 < len_m;
    let (fill_start, fill_end) = if has_split {
        (disp_a, len_m - disp_b)
    } else {
        (0.0, len_m)
    };
    append_runway_casing_and_fill(
        out,
        first,
        (code, rwy_id),
        (a_ecef, fwd, right),
        (len_m, width_m, fill_start, fill_end),
        (dest_flag, towered_flag, rwy_tier),
    );
    if has_split && disp_a > 1.0 {
        append_displaced_end(
            out,
            first,
            (code, rwy_id, "a"),
            (a_ecef, fwd, right),
            (0.0, disp_a, disp_a, (disp_a + 3.0).min(fill_end)),
            (half_w, dest_flag, towered_flag, rwy_tier),
        );
    }
    if has_split && disp_b > 1.0 {
        append_displaced_end(
            out,
            first,
            (code, rwy_id, "b"),
            (a_ecef, fwd, right),
            (
                len_m - disp_b,
                len_m,
                (fill_end - 3.0).max(fill_start),
                fill_end,
            ),
            (half_w, dest_flag, towered_flag, rwy_tier),
        );
    }
    let disp_a = if has_split { disp_a } else { 0.0 };
    let disp_b = if has_split { disp_b } else { 0.0 };
    super::runways_markings::append_runway_markings_for_geom(
        out,
        first,
        (code, rwy_id, desig_a, desig_b, dest_flag, towered_flag),
        (
            a_ecef, fwd, right, len_m, width_m, disp_a, disp_b, fill_start, fill_end,
        ),
        geom,
    );
}

fn append_runway_casing_and_fill(
    out: &mut String,
    first: &mut bool,
    (code, rwy_id): (&str, &str),
    (a_ecef, fwd, right): (glam::DVec3, glam::DVec3, glam::DVec3),
    (len_m, width_m, fill_start, fill_end): (f64, f64, f64, f64),
    (dest_flag, towered_flag, rwy_tier): (usize, usize, u8),
) {
    let half_w = width_m * 0.5;
    let casing = strip_ring(a_ecef, fwd, right, 0.0, len_m, half_w);
    append_ring_polygon_feature_with_tier(
        out,
        first,
        &format!("iac_casing:{code}:{rwy_id}"),
        "iac_casing",
        dest_flag,
        towered_flag,
        Some(rwy_tier),
        &casing,
    );
    let fill = strip_ring(a_ecef, fwd, right, fill_start, fill_end, half_w);
    append_ring_polygon_feature_with_tier(
        out,
        first,
        &format!("iac_fill:{code}:{rwy_id}"),
        "iac_fill",
        dest_flag,
        towered_flag,
        Some(rwy_tier),
        &fill,
    );
    let start_geo = ecef_to_geodetic(a_ecef);
    let end_geo = ecef_to_geodetic(a_ecef + fwd * len_m);
    append_line_feature_with_tier(
        out,
        first,
        &format!("iac_centerline:{code}:{rwy_id}"),
        "iac_centerline",
        dest_flag,
        towered_flag,
        Some(rwy_tier),
        &[
            [
                start_geo.lon_rad.to_degrees(),
                start_geo.lat_rad.to_degrees(),
            ],
            [end_geo.lon_rad.to_degrees(), end_geo.lat_rad.to_degrees()],
        ],
    );
}

fn append_displaced_end(
    out: &mut String,
    first: &mut bool,
    (code, rwy_id, suffix): (&str, &str, &str),
    (origin_ecef, fwd, right): (glam::DVec3, glam::DVec3, glam::DVec3),
    (disp_s, disp_e, bar_s, bar_e): (f64, f64, f64, f64),
    (half_w, dest_flag, towered_flag, rwy_tier): (f64, usize, usize, u8),
) {
    let disp_ring = strip_ring(origin_ecef, fwd, right, disp_s, disp_e, half_w);
    append_ring_polygon_feature_with_tier(
        out,
        first,
        &format!("iac_disp_{suffix}:{code}:{rwy_id}"),
        "iac_displaced",
        dest_flag,
        towered_flag,
        Some(rwy_tier),
        &disp_ring,
    );
    let bar = strip_ring(origin_ecef, fwd, right, bar_s, bar_e, half_w * 0.88);
    append_ring_polygon_feature_with_tier(
        out,
        first,
        &format!("iac_thr_{suffix}:{code}:{rwy_id}"),
        "iac_threshold_bar",
        dest_flag,
        towered_flag,
        Some(rwy_tier),
        &bar,
    );
}

/// Serializes physical surveyed runway segments of `rec` into a JSON array string for airport
/// diagram vector-polygon georeferencing.
pub(crate) fn serialize_runway_segments_json(rec: &AirportRecord) -> String {
    let mut out = String::from("[");
    let mut first = true;
    let has_paved = rec.runways.iter().any(|r| !r.surface.is_unpaved());
    for rwy in &rec.runways {
        if has_paved && rwy.surface.is_unpaved() {
            continue;
        }
        let [end_a, end_b] = &rwy.ends;
        let Some(ga) = rec.landing_runway(end_a.designator.as_str(), VerticalDatum::EllipsoidWgs84)
        else {
            continue;
        };
        let gb = rec.landing_runway(end_b.designator.as_str(), VerticalDatum::EllipsoidWgs84);
        let (thr_b_lon, thr_b_lat) = gb
            .map_or((ga.far_end.longitude_deg, ga.far_end.latitude_deg), |g| {
                (g.threshold.longitude_deg, g.threshold.latitude_deg)
            });
        if first {
            first = false;
        } else {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"end_a\":\"{}\",\"a_lon\":{:.7},\"a_lat\":{:.7},\
             \"end_b\":\"{}\",\"b_lon\":{:.7},\"b_lat\":{:.7},\
             \"thr_a_lon\":{:.7},\"thr_a_lat\":{:.7},\
             \"thr_b_lon\":{:.7},\"thr_b_lat\":{:.7},\
             \"length_m\":{:.2},\"width_m\":{:.2},\"disp_a_m\":{:.2},\"disp_b_m\":{:.2}}}",
            escape_json_str(end_a.designator.as_str()),
            ga.pavement_start.longitude_deg,
            ga.pavement_start.latitude_deg,
            escape_json_str(end_b.designator.as_str()),
            ga.far_end.longitude_deg,
            ga.far_end.latitude_deg,
            ga.threshold.longitude_deg,
            ga.threshold.latitude_deg,
            thr_b_lon,
            thr_b_lat,
            ga.full_length_m,
            ga.width_m.max(12.0),
            ga.displaced_threshold_m.max(0.0),
            ga.reciprocal_displaced_m.max(0.0),
        ));
    }
    out.push(']');
    out
}

pub(crate) fn strip_ring(
    origin_ecef: glam::DVec3,
    fwd: glam::DVec3,
    right: glam::DVec3,
    start_m: f64,
    end_m: f64,
    half_w_m: f64,
) -> [[f64; 2]; 5] {
    let pt = |along: f64, across: f64| {
        let g = ecef_to_geodetic(origin_ecef + fwd * along + right * across);
        [g.lon_deg(), g.lat_deg()]
    };
    let p0 = pt(start_m, -half_w_m);
    [
        p0,
        pt(start_m, half_w_m),
        pt(end_m, half_w_m),
        pt(end_m, -half_w_m),
        p0,
    ]
}

pub(crate) fn append_ring_polygon_feature(
    out: &mut String,
    first: &mut bool,
    fid_key: &str,
    kind: &str,
    dest_flag: usize,
    towered_flag: usize,
    ring: &[[f64; 2]],
) {
    append_ring_polygon_feature_with_tier(
        out,
        first,
        fid_key,
        kind,
        dest_flag,
        towered_flag,
        None,
        ring,
    );
}

#[allow(clippy::too_many_arguments)]
fn append_ring_polygon_feature_with_tier(
    out: &mut String,
    first: &mut bool,
    fid_key: &str,
    kind: &str,
    dest_flag: usize,
    towered_flag: usize,
    rwy_tier: Option<u8>,
    ring: &[[f64; 2]],
) {
    if ring.len() < 4 {
        return;
    }
    if *first {
        *first = false;
    } else {
        out.push(',');
    }
    let fid = stable_fid(fid_key);
    let tier_prop = rwy_tier.map_or_else(String::new, |t| format!(",\"rwy_tier\":{t}"));
    out.push_str(&format!(
        "{{\"type\":\"Feature\",\"id\":{fid},\"properties\":{{\"kind\":\"{kind}\",\"dest\":{dest_flag},\"towered\":{towered_flag}{tier_prop}}},\"geometry\":{{\"type\":\"Polygon\",\"coordinates\":[["
    ));
    for (idx, [lon, lat]) in ring.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&format!("[{lon:.6},{lat:.6}]"));
    }
    out.push_str("]]}}");
}

pub(crate) fn append_line_feature(
    out: &mut String,
    first: &mut bool,
    fid_key: &str,
    kind: &str,
    dest_flag: usize,
    towered_flag: usize,
    coords: &[[f64; 2]],
) {
    append_line_feature_with_tier(
        out,
        first,
        fid_key,
        kind,
        dest_flag,
        towered_flag,
        None,
        coords,
    );
}

#[allow(clippy::too_many_arguments)]
fn append_line_feature_with_tier(
    out: &mut String,
    first: &mut bool,
    fid_key: &str,
    kind: &str,
    dest_flag: usize,
    towered_flag: usize,
    rwy_tier: Option<u8>,
    coords: &[[f64; 2]],
) {
    if coords.len() < 2 {
        return;
    }
    if *first {
        *first = false;
    } else {
        out.push(',');
    }
    let fid = stable_fid(fid_key);
    let tier_prop = rwy_tier.map_or_else(String::new, |t| format!(",\"rwy_tier\":{t}"));
    out.push_str(&format!(
        "{{\"type\":\"Feature\",\"id\":{fid},\"properties\":{{\"kind\":\"{kind}\",\"dest\":{dest_flag},\"towered\":{towered_flag}{tier_prop}}},\"geometry\":{{\"type\":\"LineString\",\"coordinates\":["
    ));
    for (idx, [lon, lat]) in coords.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&format!("[{lon:.6},{lat:.6}]"));
    }
    out.push_str("]}}");
}

fn stable_fid(key: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in key.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (hash & 0x001F_FFFF_FFFF_FFFF) | 1
}

fn escape_json_str(raw: &str) -> String {
    raw.chars()
        .filter(|c| !matches!(c, '"' | '\\' | '\n' | '\r'))
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::terrain::runways::build_airport_runways_geojson;
    use flightdeck_link::planet::PlanetaryReference;

    #[test]
    fn emits_iac_centerline_linestrings_for_paved_midzoom_symbols() {
        let json = build_airport_runways_geojson(
            &PlanetaryReference::earth_wgs84_egm96(),
            40.6925,
            -74.1687,
            30.0,
            &["KEWR".to_owned()],
        );
        let parsed: serde_json::Value = serde_json::from_str(&json).expect("valid geojson");
        let features = parsed["features"].as_array().expect("features array");
        let centerlines: Vec<_> = features
            .iter()
            .filter(|f| f["properties"]["kind"] == "iac_centerline")
            .collect();
        assert!(!centerlines.is_empty(), "expected iac_centerline features");
        for feat in centerlines {
            assert_eq!(feat["geometry"]["type"], "LineString");
            let coords = feat["geometry"]["coordinates"].as_array().expect("coords");
            assert_eq!(coords.len(), 2);
            assert!(feat["properties"]["dest"].is_u64());
            assert!(feat["properties"]["towered"].is_u64());
            assert!(feat["properties"]["rwy_tier"].is_u64());
        }
        let casings: Vec<_> = features
            .iter()
            .filter(|f| f["properties"]["kind"] == "iac_casing")
            .collect();
        assert!(!casings.is_empty(), "expected iac_casing features");
        for feat in casings {
            assert_eq!(feat["geometry"]["type"], "Polygon");
            assert!(feat["properties"]["rwy_tier"].is_u64());
        }
    }
}
