//! Zero-dependency JSON & GeoJSON encoders for Rust-classified aeronautical features.

use sim_scenery::{AirportDatabase, CatalogVerticalDatum};

use super::cycle::NavdataCycleWindow;
use super::symbology::{ClassifiedNavFeature, lookup_airport};

/// Empty GeoJSON `FeatureCollection` returned on fail-closed cycle expiration or missing data.
pub const EMPTY_FEATURE_COLLECTION: &str = "{\"type\":\"FeatureCollection\",\"features\":[]}";

/// Builds the MapLibre GeoJSON `FeatureCollection` driving `"aero-point-*"` symbol & true-runway layers.
#[must_use]
pub fn build_aero_points_geojson(
    features: &[ClassifiedNavFeature],
    cycle: Option<&NavdataCycleWindow>,
    airport_db: Option<&AirportDatabase>,
) -> String {
    if features.is_empty() {
        return EMPTY_FEATURE_COLLECTION.to_owned();
    }
    let airac = cycle.map_or("", |c| c.airac_code.as_str());
    let eff = cycle.map_or("", |c| c.effective_date.as_str());
    let airac_esc = escape_json(airac);
    let eff_esc = escape_json(eff);

    let mut out = String::with_capacity(features.len() * 320 + 64);
    out.push_str("{\"type\":\"FeatureCollection\",\"features\":[");
    for (i, feat) in features.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        append_feature_json(&mut out, feat, &airac_esc, &eff_esc);
    }
    if let Some(db) = airport_db {
        for feat in features.iter().filter(|f| f.use_true_runway_pattern) {
            append_true_runways_geojson(&mut out, feat, db);
        }
    }
    out.push_str("]}");
    out
}

/// Serializes one picked feature into compact JSON for tap-to-inspect details sheets.
#[must_use]
pub fn build_picked_point_json(
    feat: &ClassifiedNavFeature,
    distance_m: f64,
    cycle: Option<&NavdataCycleWindow>,
) -> String {
    let airac = escape_json(cycle.map_or("", |c| c.airac_code.as_str()));
    let eff = escape_json(cycle.map_or("", |c| c.effective_date.as_str()));
    let mut out = String::with_capacity(360);
    out.push('{');
    append_point_fields(&mut out, feat);
    out.push_str(&format!(
        ",\"distance_m\":{distance_m:.1},\"airac_code\":\"{airac}\",\"effective_date\":\"{eff}\"}}"
    ));
    out
}

/// Serializes ordered search candidates as a JSON array (`[{...}, ...]`).
#[must_use]
pub fn build_search_results_json(features: &[ClassifiedNavFeature]) -> String {
    if features.is_empty() {
        return "[]".to_owned();
    }
    let mut out = String::with_capacity(features.len() * 240 + 8);
    out.push('[');
    for (i, feat) in features.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('{');
        append_point_fields(&mut out, feat);
        out.push('}');
    }
    out.push(']');
    out
}

fn stable_feature_id(key: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in key.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    (hash & 0x001F_FFFF_FFFF_FFFF) | 1
}

fn feature_key(feat: &ClassifiedNavFeature) -> String {
    format!(
        "{}:{}:{}:{}:{}",
        feat.kind.as_str(),
        feat.ident,
        feat.region,
        (feat.lat_deg * 1_000_000.0).round() as i64,
        (feat.lon_deg * 1_000_000.0).round() as i64
    )
}

fn append_feature_json(
    out: &mut String,
    feat: &ClassifiedNavFeature,
    airac_esc: &str,
    eff_esc: &str,
) {
    let fid = stable_feature_id(&feature_key(feat));
    let sym = escape_json(&feat.symbol_id);
    let icon_id = if feat.light_halo {
        format!("{sym}_lh")
    } else {
        sym
    };
    let label_esc = escape_json(&feat.tag_label);
    let pal = feat.tag_palette;
    let tag_spec = if feat.lighting_code.is_empty() {
        format!("aero_tag:{pal}|{label_esc}")
    } else {
        format!("aero_tag:{pal}|{label_esc}|{}", feat.lighting_code)
    };
    let hdg = feat.rwy_hdg_deg.unwrap_or(0.0);

    let has_mag_rose = matches!(
        feat.kind,
        super::simwpt::NavPointKind::Vortac
            | super::simwpt::NavPointKind::VorDme
            | super::simwpt::NavPointKind::Vor
            | super::simwpt::NavPointKind::Tacan
    ) && feat.mag_var_deg.is_some();
    let mag_var_deg = feat.mag_var_deg.unwrap_or(0.0);

    let north_lat_field = feat
        .beacon_north_lat_deg
        .map_or_else(String::new, |lat| format!(",\"beacon_north_lat\":{lat:.6}"));
    let display_name_field = if matches!(
        feat.kind,
        super::simwpt::NavPointKind::Airport
            | super::simwpt::NavPointKind::Heliport
            | super::simwpt::NavPointKind::SeaplaneBase
    ) {
        let base_name = feat.name.split(" · ").next().unwrap_or(&feat.name).trim();
        let up = base_name.to_ascii_uppercase();
        if !up.is_empty() && up != feat.ident {
            format!(",\"display_name\":\"{}\"", escape_json(&up))
        } else {
            String::new()
        }
    } else {
        String::new()
    };
    out.push_str(&format!(
        "{{\"type\":\"Feature\",\"id\":{fid},\"properties\":{{"
    ));
    append_point_fields(out, feat);
    out.push_str(&format!(
        ",\"icon_id\":\"aero:{icon_id}\",\"tag_id\":\"{tag_spec}\",\"tag_label\":\"{label_esc}\"{display_name_field},\
         \"map_aligned\":{},\"rwy_hdg_deg\":{hdg:.1},\"has_mag_rose\":{},\"mag_var_deg\":{mag_var_deg:.1},\
         \"use_true_runway\":{}{north_lat_field},\"tier\":{},\"priority\":{},\
         \"airac_code\":\"{airac_esc}\",\"effective_date\":\"{eff_esc}\"}},\
         \"geometry\":{{\"type\":\"Point\",\"coordinates\":[{:.6},{:.6}]}}}}",
        feat.map_aligned,
        has_mag_rose,
        feat.use_true_runway_pattern,
        feat.tier,
        feat.priority,
        feat.lon_deg,
        feat.lat_deg
    ));
}

fn append_true_runways_geojson(
    out: &mut String,
    feat: &ClassifiedNavFeature,
    db: &AirportDatabase,
) {
    let Some(apt) = lookup_airport(db, &feat.ident) else {
        return;
    };
    let ident_esc = escape_json(&feat.ident);
    let towered = feat.towered;
    for rwy in &apt.runways {
        if rwy.surface.is_unpaved() {
            continue;
        }
        let [end_a, end_b] = &rwy.ends;
        let Some(g) = apt.landing_runway(
            end_a.designator.as_str(),
            CatalogVerticalDatum::EllipsoidWgs84,
        ) else {
            continue;
        };
        let (a_lat, a_lon) = (g.pavement_start.lat_deg(), g.pavement_start.lon_deg());
        let (b_lat, b_lon) = (g.far_end.lat_deg(), g.far_end.lon_deg());
        let cos_lat = a_lat.to_radians().cos().abs().max(0.15);
        let width_m = g.width_m.max(18.0);
        let width_scale = (width_m / 45.0).clamp(0.5, 1.6);
        let (fwd_sin, fwd_cos) = g.true_bearing_rad.sin_cos();
        let inset_m = if g.full_length_m > width_m * 2.5 {
            width_m * 0.5
        } else {
            0.0
        };
        let dlat_in = (fwd_cos * inset_m) / 110_540.0;
        let dlon_in = (fwd_sin * inset_m) / (111_320.0 * cos_lat);
        let line_fid = stable_feature_id(&format!(
            "iac_runway_line:{}:{}:{}",
            feat.ident,
            end_a.designator.as_str(),
            end_b.designator.as_str()
        ));
        out.push_str(&format!(
            ",{{\"type\":\"Feature\",\"id\":{line_fid},\"properties\":{{\"kind\":\"iac_runway_line\",\"ident\":\"{ident_esc}\",\"towered\":{towered},\"width_scale\":{width_scale:.2}}},\"geometry\":{{\"type\":\"LineString\",\"coordinates\":["
        ));
        append_subdivided_line_coords(
            out,
            (a_lon + dlon_in, a_lat + dlat_in),
            (b_lon - dlon_in, b_lat - dlat_in),
            16,
        );
        out.push_str("]}}");
        let dlat_tip = (fwd_cos * 42.0) / 110_540.0;
        let dlon_tip = (fwd_sin * 42.0) / (111_320.0 * cos_lat);
        append_runway_end_json(
            out,
            &ident_esc,
            towered,
            end_a.designator.as_str(),
            a_lon - dlon_tip,
            a_lat - dlat_tip,
        );
        append_runway_end_json(
            out,
            &ident_esc,
            towered,
            end_b.designator.as_str(),
            b_lon + dlon_tip,
            b_lat + dlat_tip,
        );
    }
}

fn append_subdivided_line_coords(
    out: &mut String,
    start_lon_lat: (f64, f64),
    end_lon_lat: (f64, f64),
    segments: u32,
) {
    let steps = segments.max(1);
    let denom = f64::from(steps);
    for i in 0..=steps {
        if i > 0 {
            out.push(',');
        }
        let t = f64::from(i) / denom;
        let lon = start_lon_lat.0 + (end_lon_lat.0 - start_lon_lat.0) * t;
        let lat = start_lon_lat.1 + (end_lon_lat.1 - start_lon_lat.1) * t;
        out.push_str(&format!("[{lon:.6},{lat:.6}]"));
    }
}

fn append_runway_end_json(
    out: &mut String,
    ident_esc: &str,
    towered: bool,
    desig: &str,
    lon_deg: f64,
    lat_deg: f64,
) {
    let trimmed = desig.trim();
    if trimmed.is_empty() {
        return;
    }
    let fid = stable_feature_id(&format!("iac_runway_end:{ident_esc}:{trimmed}"));
    let desig_esc = escape_json(trimmed);
    out.push_str(&format!(
        ",{{\"type\":\"Feature\",\"id\":{fid},\"properties\":{{\"kind\":\"iac_runway_end\",\"ident\":\"{ident_esc}\",\"desig\":\"{desig_esc}\",\"towered\":{towered}}},\"geometry\":{{\"type\":\"Point\",\"coordinates\":[{lon_deg:.6},{lat_deg:.6}]}}}}"
    ));
}

fn append_point_fields(out: &mut String, feat: &ClassifiedNavFeature) {
    let kind = feat.kind.as_str();
    let sym = escape_json(&feat.symbol_id);
    let key = feature_key(feat);
    let ident = escape_json(&feat.ident);
    let name = escape_json(&feat.name);
    let region = escape_json(&feat.region);
    let key_esc = escape_json(&key);

    out.push_str(&format!(
        "\"key\":\"{key_esc}\",\"ident\":\"{ident}\",\"kind\":\"{kind}\",\
         \"symbol_id\":\"{sym}\",\"name\":\"{name}\",\"region\":\"{region}\",\
         \"lat\":{:.6},\"lon\":{:.6},\"elev_ft\":{},\"towered\":{},\
         \"hard_surface\":{},\"has_fuel\":{},\"has_beacon\":{},\"has_beacon_part_time\":{},\"lighting\":\"{}\",\
         \"is_private\":{},\"is_military\":{},\"is_cnf\":{},\"longest_rwy_ft\":{},\"runways\":[",
        feat.lat_deg,
        feat.lon_deg,
        feat.elev_ft,
        feat.towered,
        feat.hard_surface,
        feat.has_fuel,
        feat.has_beacon,
        feat.beacon_part_time,
        escape_json(feat.lighting_code),
        feat.is_private,
        feat.is_military,
        feat.is_cnf,
        feat.longest_rwy_ft
    ));
    for (i, rwy) in feat.runways.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push('"');
        out.push_str(&escape_json(rwy));
        out.push('"');
    }
    out.push(']');
}

fn escape_json(raw: &str) -> String {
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
