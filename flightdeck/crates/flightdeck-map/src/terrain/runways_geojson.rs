//! Surveyed airport runway GeoJSON `FeatureCollection` builder backed by
//! `flightbag_airports::builtin()` on `WGS-84` Earth.

use crate::airspace::query::{CommFrequencyJson, comm_records_to_json};
use flightbag::{AirportRecord, FrequencyRole, LandingRunwayGeometry, VerticalDatum};
use flightbag_core::{CommFrequencyRecord, CommFrequencyRole, CommIndex};
use flightdeck_ownship::planet::PlanetaryReference;
use great_circle::{LatLon, Sphere};
use world_core::GeodeticPosition;

/// Generates a GeoJSON `FeatureCollection` of surveyed airport runways (surface polygons, perimeter outlines,
/// centerlines, threshold bars, approach lead-in lines, and designator labels) from
/// `AirportDatabase::builtin()`. Returns an empty `FeatureCollection` on non-Earth bodies.
#[must_use]
pub fn build_airport_runways_geojson(
    planet: &PlanetaryReference,
    center_lat_deg: f64,
    center_lon_deg: f64,
    radius_km: f64,
    route_codes: &[String],
) -> String {
    let Some(datum) = planet.vertical_datum_earth() else {
        return "{\"type\":\"FeatureCollection\",\"features\":[]}".to_owned();
    };
    let db = flightbag_airports::builtin();
    let mut airports: Vec<(bool, &AirportRecord)> = Vec::new();
    let mut add = |is_dest: bool, rec: &'static AirportRecord| {
        if !airports
            .iter()
            .any(|(_, r)| r.ids.primary == rec.ids.primary)
        {
            airports.push((is_dest, rec));
        }
    };
    for code in route_codes {
        if let Some((_, rec)) = db.by_code(code) {
            add(true, rec);
        }
    }
    for hub in [
        "N51", "47N", "KEWR", "KJFK", "KLGA", "KTEB", "KORF", "KSNA", "KDCA", "KSEA", "KCOS",
    ] {
        if let Some((_, rec)) = db.by_code(hub) {
            let is_dest = route_codes.iter().any(|c| c == hub);
            add(is_dest, rec);
        }
    }
    let queries: &[(f64, usize)] = if radius_km > 100.0 {
        &[(8.0, 220), (10.5, 180)]
    } else if radius_km > 40.0 {
        &[(10.0, 240), (11.5, 140)]
    } else {
        &[(11.8, 200)]
    };
    for &(zoom, limit) in queries {
        for idx in db.query_globe_visible(center_lat_deg, center_lon_deg, zoom, limit) {
            if let Some(rec) = db.get(idx) {
                add(false, rec);
            }
        }
    }

    let mut out = String::with_capacity(16_384);
    out.push_str("{\"type\":\"FeatureCollection\",\"features\":[");
    let mut first = true;
    for (is_dest, airport) in airports {
        append_airport_runway_features(&mut out, &mut first, airport, is_dest, datum);
        super::runways_iac::append_iac_polygon_features(
            &mut out, &mut first, airport, is_dest, datum,
        );
    }
    out.push_str("]}");
    out
}

fn append_airport_runway_features(
    out: &mut String,
    first: &mut bool,
    airport: &AirportRecord,
    is_dest: bool,
    datum: VerticalDatum,
) {
    let code = airport.ids.primary.as_str();
    let airport_has_paved = airport.runways.iter().any(|r| !r.surface.is_unpaved());
    for rwy in &airport.runways {
        if rwy.surface.is_unpaved() && (airport_has_paved || !is_dest) {
            continue;
        }
        let [end_a, end_b] = &rwy.ends;
        let Some(geom_a) = airport.landing_runway(end_a.designator.as_str(), datum) else {
            continue;
        };
        let (start, end) = (place(&geom_a.pavement_start), place(&geom_a.far_end));
        let (left_a, right_a) = across(&geom_a, start);
        let (left_b, right_b) = across(&geom_a, end);
        let unpaved_flag = usize::from(rwy.surface.is_unpaved());
        let dest_flag = usize::from(is_dest);
        let ring = format!(
            "[{:.6},{:.6}],[{:.6},{:.6}],[{:.6},{:.6}],[{:.6},{:.6}],[{:.6},{:.6}]",
            left_a.lon_deg,
            left_a.lat_deg,
            right_a.lon_deg,
            right_a.lat_deg,
            right_b.lon_deg,
            right_b.lat_deg,
            left_b.lon_deg,
            left_b.lat_deg,
            left_a.lon_deg,
            left_a.lat_deg,
        );
        let fid_pair = format!(
            "{code}:{}:{}",
            end_a.designator.as_str(),
            end_b.designator.as_str()
        );
        let strip_fid = stable_feature_id(&format!("strip:{fid_pair}"));
        let outline_fid = stable_feature_id(&format!("outline:{fid_pair}"));
        let center_fid = stable_feature_id(&format!("centerline:{fid_pair}"));
        push_sep(out, first);
        out.push_str(&format!(
            "{{\"type\":\"Feature\",\"id\":{strip_fid},\"properties\":{{\"kind\":\"strip\",\"dest\":{dest_flag},\"unpaved\":{unpaved_flag}}},\"geometry\":{{\"type\":\"Polygon\",\"coordinates\":[[{ring}]]}}}}"
        ));
        push_sep(out, first);
        out.push_str(&format!(
            "{{\"type\":\"Feature\",\"id\":{outline_fid},\"properties\":{{\"kind\":\"outline\",\"dest\":{dest_flag},\"unpaved\":{unpaved_flag}}},\"geometry\":{{\"type\":\"LineString\",\"coordinates\":[{ring}]}}}}"
        ));
        push_sep(out, first);
        out.push_str(&format!(
            "{{\"type\":\"Feature\",\"id\":{center_fid},\"properties\":{{\"kind\":\"centerline\",\"dest\":{dest_flag},\"unpaved\":{unpaved_flag}}},\"geometry\":{{\"type\":\"LineString\",\"coordinates\":[[{:.6},{:.6}],[{:.6},{:.6}]]}}}}",
            start.lon_deg, start.lat_deg, end.lon_deg, end.lat_deg,
        ));
        for end in [end_a, end_b] {
            append_end_features(
                out,
                first,
                airport,
                end.designator.as_str(),
                code,
                dest_flag,
                datum,
            );
        }
    }
}

fn place(end: &GeodeticPosition) -> LatLon {
    LatLon::new(end.latitude_deg, end.longitude_deg)
}

/// The left and the right edge of the drawn strip beside a point of the centreline.
fn across(runway: &LandingRunwayGeometry, centre: LatLon) -> (LatLon, LatLon) {
    let half_width_m = (runway.width_m * 0.5).max(10.0);
    let right_deg = runway.true_bearing_rad.to_degrees() + 90.0;
    let edge = |along_m| Sphere::EARTH.destination(centre, right_deg, along_m);
    (edge(-half_width_m), edge(half_width_m))
}

fn append_end_features(
    out: &mut String,
    first: &mut bool,
    airport: &AirportRecord,
    desig: &str,
    code: &str,
    dest_flag: usize,
    datum: VerticalDatum,
) {
    let Some(g) = airport.landing_runway(desig, datum) else {
        return;
    };
    let threshold = place(&g.threshold);
    let (left, right) = across(&g, threshold);
    let thresh_fid = stable_feature_id(&format!("threshold:{code}:{desig}"));
    let lead_fid = stable_feature_id(&format!("lead:{code}:{desig}"));
    let label_fid = stable_feature_id(&format!("label:{code}:{desig}"));
    push_sep(out, first);
    out.push_str(&format!(
        "{{\"type\":\"Feature\",\"id\":{thresh_fid},\"properties\":{{\"kind\":\"threshold\",\"dest\":{dest_flag}}},\"geometry\":{{\"type\":\"LineString\",\"coordinates\":[[{:.6},{:.6}],[{:.6},{:.6}]]}}}}",
        left.lon_deg, left.lat_deg, right.lon_deg, right.lat_deg,
    ));
    if !g.surface.is_unpaved() {
        let start = place(&g.pavement_start);
        let lead_m = if dest_flag == 1 { 3_600.0 } else { 1_800.0 };
        let lead = Sphere::EARTH.destination(start, g.true_bearing_rad.to_degrees(), -lead_m);
        push_sep(out, first);
        out.push_str(&format!(
            "{{\"type\":\"Feature\",\"id\":{lead_fid},\"properties\":{{\"kind\":\"lead\",\"dest\":{dest_flag}}},\"geometry\":{{\"type\":\"LineString\",\"coordinates\":[[{:.6},{:.6}],[{:.6},{:.6}]]}}}}",
            start.lon_deg, start.lat_deg, lead.lon_deg, lead.lat_deg,
        ));
    }
    let label = if dest_flag == 1 {
        format!("{code} RWY {desig}")
    } else {
        format!("{code} {desig}")
    };
    push_sep(out, first);
    out.push_str(&format!(
        "{{\"type\":\"Feature\",\"id\":{label_fid},\"properties\":{{\"kind\":\"label\",\"dest\":{dest_flag},\"name\":\"{label}\"}},\"geometry\":{{\"type\":\"Point\",\"coordinates\":[{:.6},{:.6}]}}}}",
        threshold.lon_deg, threshold.lat_deg,
    ));
}

fn stable_feature_id(key: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in key.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (hash & 0x001F_FFFF_FFFF_FFFF) | 1
}

fn push_sep(out: &mut String, first: &mut bool) {
    if *first {
        *first = false;
    } else {
        out.push(',');
    }
}

/// Resolves an airport identifier (`"N51"`, `"KEWR"`, `"KHSV"`, `"EWR"`, etc.) from
/// `AirportDatabase::builtin()` on `WGS-84` Earth, returning UTF-8 JSON metadata with surveyed
/// coordinates, field elevation (`m` above declared datum), towered flag, runway designators,
/// and communication frequencies (`"{}"` when unknown or on a non-Earth body).
#[must_use]
pub fn lookup_airport_json(planet: &PlanetaryReference, query_code: &str) -> String {
    lookup_airport_json_with_comms(planet, query_code, None)
}

/// Resolves an airport identifier with optional NASR [`CommIndex`] frequencies (`FBCOMM01`),
/// falling back to the built-in airport database frequencies when `comms` has no entry.
#[must_use]
pub fn lookup_airport_json_with_comms(
    planet: &PlanetaryReference,
    query_code: &str,
    comms: Option<&CommIndex>,
) -> String {
    if !planet.is_earth_wgs84() {
        return "{}".to_owned();
    }
    let clean: String = query_code
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if clean.len() < 2 || clean.len() > 6 {
        return "{}".to_owned();
    }
    let db = flightbag_airports::builtin();
    let found = db.by_code(&clean).or_else(|| {
        (clean.len() == 3)
            .then(|| format!("K{clean}"))
            .and_then(|k| db.by_code(&k))
    });
    let Some((_, rec)) = found else {
        return "{}".to_owned();
    };
    let msl_geo = PlanetaryReference::earth_wgs84_egm96().geodetic_from_datum(
        rec.lat_deg,
        rec.lon_deg,
        f64::from(rec.elevation_msl_m),
    );
    let elev_datum_m = planet.height_above_datum_m(&msl_geo);
    let mut rwy_list = String::new();
    let mut rwy_first = true;
    for rwy in &rec.runways {
        for end in &rwy.ends {
            let d = escape_json_ascii(end.designator.as_str());
            if !d.is_empty() {
                push_sep(&mut rwy_list, &mut rwy_first);
                rwy_list.push('"');
                rwy_list.push_str(&d);
                rwy_list.push('"');
            }
        }
    }
    let code = escape_json_ascii(rec.ids.primary.as_str());
    let name = escape_json_ascii(&rec.name);
    let city = escape_json_ascii(&rec.municipality);
    let segments_json = super::runways_iac::serialize_runway_segments_json(rec);
    let freqs = resolve_airport_frequencies(rec, &clean, comms);
    let freqs_json = serde_json::to_string(&freqs).unwrap_or_else(|_| String::from("[]"));
    format!(
        "{{\"code\":\"{code}\",\"name\":\"{name}\",\"municipality\":\"{city}\",\
         \"latitude\":{:.6},\"longitude\":{:.6},\"elevation_m\":{:.2},\
         \"towered\":{},\"longest_runway_m\":{:.1},\"runways\":[{rwy_list}],\
         \"runway_segments\":{segments_json},\"frequencies\":{freqs_json}}}",
        rec.lat_deg, rec.lon_deg, elev_datum_m, rec.towered, rec.longest_runway_m,
    )
}

fn resolve_airport_frequencies(
    rec: &AirportRecord,
    clean_query: &str,
    comms: Option<&CommIndex>,
) -> Vec<CommFrequencyJson> {
    if let Some(idx) = comms {
        let candidates = [
            rec.ids.faa_lid.map(|c| c.as_str().to_owned()),
            Some(rec.ids.primary.as_str().to_owned()),
            Some(clean_query.to_owned()),
        ];
        for cand in candidates.into_iter().flatten() {
            let recs = idx.airport_frequencies(&cand);
            if !recs.is_empty() {
                return comm_records_to_json(recs);
            }
        }
    }
    let fallback: Vec<CommFrequencyRecord> = rec
        .frequencies
        .iter()
        .map(|f| {
            let role = match f.role {
                FrequencyRole::Ctaf => CommFrequencyRole::Ctaf,
                FrequencyRole::Unicom => CommFrequencyRole::Unicom,
                FrequencyRole::Atis => CommFrequencyRole::Atis,
                FrequencyRole::Awos => CommFrequencyRole::Awos,
                FrequencyRole::Ground => CommFrequencyRole::Ground,
                FrequencyRole::Tower => CommFrequencyRole::Tower,
                FrequencyRole::Approach => CommFrequencyRole::Approach,
                FrequencyRole::Departure => CommFrequencyRole::Departure,
            };
            CommFrequencyRecord {
                role,
                freq_khz: f.khz,
                callsign: String::new(),
                sector: String::new(),
                hours: String::new(),
                remark: String::new(),
            }
        })
        .collect();
    comm_records_to_json(&fallback)
}

fn escape_json_ascii(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}
